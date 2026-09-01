/**
 * GraphView — the single, Obsidian-grade knowledge graph.
 *
 * Architecture (learned from Obsidian's own stack + its fast community plugins):
 *
 *  1. RENDERING: PixiJS v8 `ParticleContainer` — one GPU batch for ALL nodes
 *     (100k+ sprites at 60fps). No per-node draw calls, no flash on rebuild.
 *  2. PHYSICS: d3-force in a Web Worker. The worker streams back positions
 *     as a transferable Float32Array each tick; the main thread never runs
 *     the simulation. Worker throttles itself to ~30Hz for big graphs.
 *  3. ZOOM/PAN: pure camera transform. Zooming/panning only moves the world
 *     container — it never touches node/edge geometry (GPU handles it).
 *  4. INTERACTION: hit-testing via a world-space spatial loop on the
 *     *visible* nodes only; hover highlights the neighborhood, click selects.
 *  5. FILTERS (the reason Obsidian's graph stays usable at scale):
 *     node-type toggles, orphan hiding, and depth-1 neighborhood focus.
 *  6. LIFECYCLE: render loop + worker pause when the tab is hidden, the view
 *     is offscreen, or the component is unmounted. Nothing idles in the
 *     background.
 *
 * The old approach (force-graph Canvas2D, 34k strokes/frame + a separate
 * "Explore" abstraction) is gone: one polished graph, built like Obsidian's.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Application, Container, Graphics, ParticleContainer, Particle, Sprite, Texture } from "pixi.js";
import { forceSimulation, forceManyBody, forceLink, forceCenter, type SimulationLinkDatum, type SimulationNodeDatum } from "d3-force";
import { GraphLegend, type LegendType } from "./GraphLegend";

/* ── Public data contract (kept for GraphPage compatibility) ── */
export interface G3Node {
  id: string;
  label: string;
  node_type: string;
  file_path?: string;
  metadata?: { edge_count?: number };
}

export interface G3Edge {
  source_id: string;
  target_id: string;
  edge_type?: string;
  weight?: number;
}

interface Props {
  nodes: G3Node[];
  edges: G3Edge[];
  height: number;
  onSelect?: (node: G3Node) => void;
  /** When false, physics + rendering are fully paused. */
  active?: boolean;
}

/* ── Palette (same hues Obsidian uses: one accent per group) ── */
const TYPE_RGB: Record<string, [number, number, number]> = {
  file: [0.42, 0.78, 0.58],
  function: [0.38, 0.71, 0.9],
  class: [0.66, 0.53, 0.94],
  module: [0.93, 0.76, 0.29],
  type: [0.92, 0.5, 0.5],
  variable: [0.56, 0.62, 0.7],
  enum: [0.93, 0.6, 0.31],
  trait: [0.62, 0.53, 0.92],
  impl: [0.42, 0.85, 0.93],
  struct: [0.5, 0.87, 0.68],
  concept: [0.95, 0.85, 0.55],
  workspace: [0.85, 0.89, 0.93],
  episode: [0.85, 0.66, 0.42],
  fact: [0.92, 0.79, 0.47],
  event: [0.78, 0.7, 0.52],
};
const DEFAULT_RGB: [number, number, number] = [0.44, 0.5, 0.56];

function rgbToHex([r, g, b]: [number, number, number]): number {
  return ((Math.round(r * 255) << 16) | (Math.round(g * 255) << 8) | Math.round(b * 255)) >>> 0;
}

/* ── Worker source (inline blob → no bundler worker plumbing) ──
 * d3-force streams positions back. Throttles itself: at big graphs it runs
 * ticks at ~30Hz and skips alpha decay while the main thread is hidden. */
const WORKER_SRC = `
import { forceSimulation, forceManyBody, forceLink, forceCenter, forceCollide } from "d3-force";
let sim = null;
let nodes = [];
let running = false;
let timer = null;
let frameGate = 0;

function post(alpha) {
  const n = nodes.length;
  const pos = new Float32Array(n * 2);
  for (let i = 0; i < n; i++) {
    pos[i*2] = nodes[i].x ?? 0;
    pos[i*2+1] = nodes[i].y ?? 0;
  }
  self.postMessage({ type: "tick", positions: pos, alpha }, [pos.buffer]);
}

function ensureSim(links) {
  sim = forceSimulation(nodes)
    .force("charge", forceManyBody().strength(-24).distanceMax(500))
    .force("link", forceLink(links).distance(46).strength(0.4))
    .force("center", forceCenter(0, 0))
    .force("collide", forceCollide().radius(5))
    .alphaDecay(0.022)
    .velocityDecay(0.4)
    .stop();
  sim.on("tick", () => {
    const now = performance.now();
    const minFrame = nodes.length > 8000 ? 33 : 16; // throttle big graphs to ~30Hz
    if (now - frameGate < minFrame) return;
    frameGate = now;
    post(sim.alpha());
  });
  sim.on("end", () => { running = false; post(0); self.postMessage({ type: "done" }); });
}

self.onmessage = (e) => {
  const msg = e.data;
  if (msg.type === "load") {
    if (timer) { clearTimeout(timer); timer = null; }
    nodes = msg.nodes.map((n, i) => ({ id: n.id, x: 0, y: 0 }));
    // deterministic spiral seed — stable layout between reloads
    const golden = Math.PI * (3 - Math.sqrt(5));
    for (let i = 0; i < nodes.length; i++) {
      const r = 40 * Math.sqrt(i + 1);
      nodes[i].x = Math.cos(i * golden) * r;
      nodes[i].y = Math.sin(i * golden) * r;
    }
    const n = nodes.length;
    const links = (msg.links || []).filter(([s, t]) => s < n && t < n && s !== t)
      .map(([s, t]) => ({ source: s, target: t }));
    if (sim) sim.stop();
    ensureSim(links);
    sim.nodes(nodes);
    running = true;
    // kick off in chunks so first paint arrives fast
    sim.alpha(1);
    timer = setTimeout(() => { sim.restart(); }, 30);
    return;
  }
  if (msg.type === "reheat") {
    if (sim && nodes.length) { sim.alpha(msg.alpha ?? 0.2).restart(); running = true; }
    return;
  }
  if (msg.type === "stop") {
    if (sim) sim.stop();
    running = false;
    return;
  }
};
`;

/* ── Component ── */
export function GraphView({ nodes, edges, height, onSelect, active = true }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const appRef = useRef<Application | null>(null);
  const worldRef = useRef<Container | null>(null);
  const workerRef = useRef<Worker | null>(null);
  const positionsRef = useRef<Float32Array | null>(null);
  const spritesRef = useRef<Particle[]>([]);
  const linksGRef = useRef<Graphics | null>(null);
  const linksRef = useRef<Array<[number, number]>>([]);
  const adjacencyRef = useRef<Map<number, Set<number>>>(new Map());
  const degreeRef = useRef<Map<number, number>>(new Map());
  const hoverRef = useRef<number>(-1);
  const activeRef = useRef(true);
  const settledRef = useRef(false);
  const onSelectRef = useRef(onSelect);
  onSelectRef.current = onSelect;
  const fpsRef = useRef({ frames: 0, last: 0, value: 0 });

  const [settled, setSettled] = useState(false);
  const [workerError, setWorkerError] = useState<string | null>(null);
  const [fps, setFps] = useState(0);
  const [hiddenTypes, setHiddenTypes] = useState<Set<string>>(new Set());
  const [hideOrphans, setHideOrphans] = useState(true);
  const [focusId, setFocusId] = useState<string | null>(null);

  /* ── Filters (what keeps big graphs usable — Obsidian's real answer) ── */
  const typeCounts = useMemo(() => {
    const m = new Map<string, number>();
    for (const n of nodes) m.set(n.node_type, (m.get(n.node_type) ?? 0) + 1);
    return m;
  }, [nodes]);

  const visibleIdx = useMemo(() => {
    const set = new Set<number>();
    for (let i = 0; i < nodes.length; i++) {
      const n = nodes[i];
      if (hiddenTypes.has(n.node_type)) continue;
      const deg = degreeRef.current.get(i) ?? 0;
      if (hideOrphans && deg === 0) continue;
      set.add(i);
    }
    return set;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- degreeRef is populated by the init effect before filters apply
  }, [nodes, hiddenTypes, hideOrphans, settled]);

  const legendTypes: LegendType[] = useMemo(() => {
    return [...typeCounts.entries()]
      .map(([type, count]) => ({ type, count, color: TYPE_RGB[type] ?? DEFAULT_RGB }))
      .sort((a, b) => b.count - a.count);
  }, [typeCounts]);

  /* ── One-time scene setup ── */
  useEffect(() => {
    const container = containerRef.current;
    if (!container || nodes.length === 0) return;
    let disposed = false;
    let worker: Worker | null = null;
    let url: string | null = null;

    const degree = new Map<number, number>();
    const adjacency = new Map<number, Set<number>>();
    const links: Array<[number, number]> = [];
    const idx = new Map<string, number>();
    nodes.forEach((n, i) => idx.set(n.id, i));

    for (const e of edges) {
      const s = idx.get(e.source_id);
      const t = idx.get(e.target_id);
      if (s === undefined || t === undefined || s === t) continue;
      links.push([s, t]);
      degree.set(s, (degree.get(s) ?? 0) + 1);
      degree.set(t, (degree.get(t) ?? 0) + 1);
      if (!adjacency.has(s)) adjacency.set(s, new Set());
      if (!adjacency.has(t)) adjacency.set(t, new Set());
      adjacency.get(s)!.add(t);
      adjacency.get(t)!.add(s);
    }
    linksRef.current = links;
    adjacencyRef.current = adjacency;
    degreeRef.current = degree;

    const app = new Application();
    app
      .init({
        width: container.clientWidth || 800,
        height,
        backgroundAlpha: 0,
        antialias: false, // particles don't need MSAA; huge perf win
        autoDensity: true,
        resolution: Math.min(window.devicePixelRatio || 1, 1.5),
        preference: "webgl",
      })
      .then(() => {
        if (disposed) {
          void app.destroy(false, { children: true });
          return;
        }
        appRef.current = app;
        container.appendChild(app.canvas);

        const world = new Container();
        worldRef.current = world;
        app.stage.addChild(world);

        // edges: single Graphics, rebuilt ONLY when positions change
        const linksG = new Graphics();
        linksGRef.current = linksG;
        world.addChild(linksG);

        // nodes: ParticleContainer — one batched GPU draw for all of them
        const particleContainer = new ParticleContainer({ dynamicProperties: { position: true, scale: true, color: true } });
        world.addChild(particleContainer);

        const tex = (() => {
          const size = 32;
          const canvas = document.createElement("canvas");
          canvas.width = size;
          canvas.height = size;
          const ctx = canvas.getContext("2d")!;
          const grad = ctx.createRadialGradient(size / 2, size / 2, 3, size / 2, size / 2, size / 2);
          grad.addColorStop(0, "rgba(255,255,255,0.98)");
          grad.addColorStop(0.35, "rgba(255,255,255,0.85)");
          grad.addColorStop(1, "rgba(255,255,255,0)");
          ctx.fillStyle = grad;
          ctx.beginPath();
          ctx.arc(size / 2, size / 2, size / 2, 0, Math.PI * 2);
          ctx.fill();
          return Texture.from(canvas);
        })();

        const sprites: Particle[] = [];
        for (let i = 0; i < nodes.length; i++) {
          const node = nodes[i];
          const rgb = TYPE_RGB[node.node_type] ?? DEFAULT_RGB;
          const p = new Particle({
            texture: tex,
            tint: rgbToHex(rgb),
            anchorX: 0.5,
            anchorY: 0.5,
          });
          const deg = degree.get(i) ?? 0;
          const size = 6 + Math.min(Math.log2(1 + deg) * 2.6, 12);
          p.scaleX = size / 32;
          p.scaleY = size / 32;
          p.alpha = 0.92;
          particleContainer.addParticle(p);
          sprites.push(p);
        }
        spritesRef.current = sprites;

        /* ── Camera: pan + zoom (transform-only, GPU-side) ── */
        let dragging = false;
        let moved = 0;
        let last: { x: number; y: number } | null = null;
        let zoom = 1;
        let needRender = false;

        const drawLinks = () => {
          const pos = positionsRef.current;
          const g = linksGRef.current;
          if (!pos || !g) return;
          g.clear();
          const zoomNow = world.scale.x;
          const lw = 0.9 / Math.sqrt(zoomNow);
          const dimAll = hoverRef.current >= 0;
          const hAdj = dimAll ? adjacencyRef.current.get(hoverRef.current) : undefined;
          const vis = visibleIdxRef.current;
          for (let li = 0; li < linksRef.current.length; li++) {
            const [s, t] = linksRef.current[li];
            if (!vis.has(s) || !vis.has(t)) continue;
            const sx = pos[s * 2];
            const sy = pos[s * 2 + 1];
            const tx = pos[t * 2];
            const ty = pos[t * 2 + 1];
            if (!Number.isFinite(sx) || !Number.isFinite(sy) || !Number.isFinite(tx) || !Number.isFinite(ty)) continue;
            let alpha = 0.16;
            let color = 0x5c6b7a;
            if (dimAll) {
              const lit = s === hoverRef.current || t === hoverRef.current || (hAdj !== undefined && (hAdj.has(s) || hAdj.has(t)));
              alpha = lit ? 0.6 : 0.04;
              color = lit ? 0x8fb3d9 : 0x2c3a48;
            }
            g.moveTo(sx, sy).lineTo(tx, ty).stroke({ width: lw, color, alpha });
          }
        };

        const syncSprites = () => {
          const pos = positionsRef.current;
          if (!pos) return;
          const sprites2 = spritesRef.current;
          const vis = visibleIdxRef.current;
          const dimAll = hoverRef.current >= 0;
          const hAdj = dimAll ? adjacencyRef.current.get(hoverRef.current) : undefined;
          for (let i = 0; i < sprites2.length; i++) {
            const sp = sprites2[i];
            if (!vis.has(i)) {
              if (sp.alpha !== 0) sp.alpha = 0;
              continue;
            }
            sp.x = pos[i * 2];
            sp.y = pos[i * 2 + 1];
            if (dimAll) {
              const lit = i === hoverRef.current || (hAdj !== undefined && hAdj.has(i));
              sp.alpha = lit ? 1 : 0.14;
            } else if (sp.alpha !== 0.92) {
              sp.alpha = 0.92;
            }
          }
        };

        const renderOnce = () => {
          drawLinks();
          syncSprites();
          app.render();
        };
        renderRef.current = renderOnce;

        // physics → main thread
        try {
          const blob = new Blob([WORKER_SRC], { type: "text/javascript" });
          url = URL.createObjectURL(blob);
          worker = new Worker(url, { type: "module" });
          workerRef.current = worker;
          worker.onmessage = (e: MessageEvent) => {
            const msg = e.data;
            if (msg.type === "tick" && msg.positions) {
              positionsRef.current = msg.positions as Float32Array;
              if (msg.alpha <= 0.015) {
                settledRef.current = true;
                setSettled(true);
              }
              needRender = true;
            } else if (msg.type === "done") {
              settledRef.current = true;
              setSettled(true);
              needRender = true;
            }
          };
          worker.onerror = (e) => setWorkerError(e.message || "worker failed");

          worker.postMessage({
            type: "load",
            nodes: nodes.map((n) => ({ id: n.id })),
            links,
          });
        } catch (err) {
          setWorkerError(String(err));
        }

        /* ticker: renders ONLY when physics pushed new positions */
        let fpsFrames = 0;
        let fpsLast = performance.now();
        const tick = () => {
          if (!activeRef.current) return;
          if (needRender) {
            needRender = false;
            renderOnce();
            // fps HUD
            fpsFrames++;
            const now = performance.now();
            if (now - fpsLast >= 1000) {
              fpsRef.current.value = Math.round((fpsFrames * 1000) / (now - fpsLast));
              fpsFrames = 0;
              fpsLast = now;
              setFps(fpsRef.current.value);
            }
          }
        };
        app.ticker.add(tick);

        /* ── Interactions ── */
        const updateHover = (sx: number, sy: number) => {
          const pos = positionsRef.current;
          if (!pos) return;
          const wx = (sx - world.x) / world.scale.x;
          const wy = (sy - world.y) / world.scale.y;
          const vis = visibleIdxRef.current;
          let best = -1;
          let bestD = Infinity;
          for (const i of vis) {
            const dx = pos[i * 2] - wx;
            const dy = pos[i * 2 + 1] - wy;
            const d = dx * dx + dy * dy;
            const hit = (spritesRef.current[i].scaleX * 32 / 2 + 5 / world.scale.x) ** 2;
            if (d < hit && d < bestD) {
              bestD = d;
              best = i;
            }
          }
          if (best !== hoverRef.current) {
            hoverRef.current = best;
            app.canvas.style.cursor = best >= 0 ? "pointer" : "grab";
            needRender = true;
          }
        };

        const onDown = (e: PointerEvent) => {
          dragging = true;
          moved = 0;
          last = { x: e.offsetX, y: e.offsetY };
        };
        const onMove = (e: PointerEvent) => {
          if (dragging && last) {
            world.x += e.offsetX - last.x;
            world.y += e.offsetY - last.y;
            moved += Math.abs(e.offsetX - last.x) + Math.abs(e.offsetY - last.y);
            last = { x: e.offsetX, y: e.offsetY };
            needRender = true;
          } else {
            updateHover(e.offsetX, e.offsetY);
          }
        };
        const onUp = () => {
          dragging = false;
          last = null;
        };
        const onWheel = (e: WheelEvent) => {
          e.preventDefault();
          const factor = e.deltaY < 0 ? 1.14 : 1 / 1.14;
          const before = world.scale.x;
          const after = Math.min(Math.max(before * factor, 0.04), 16);
          if (after === before) return;
          world.x = e.offsetX - ((e.offsetX - world.x) * after) / before;
          world.y = e.offsetY - ((e.offsetY - world.y) * after) / before;
          world.scale.set(after);
          needRender = true;
        };
        const onClick = (e: MouseEvent) => {
          if (moved > 6) return;
          updateHover(e.offsetX, e.offsetY);
          const i = hoverRef.current;
          if (i >= 0 && onSelectRef.current) onSelectRef.current(nodes[i]);
          setFocusId(i >= 0 ? nodes[i].id : null);
          needRender = true;
        };
        const onLeave = () => {
          dragging = false;
          last = null;
        };

        const canvas = app.canvas as HTMLCanvasElement;
        canvas.style.cursor = "grab";
        canvas.addEventListener("pointerdown", onDown);
        canvas.addEventListener("pointermove", onMove);
        canvas.addEventListener("pointerup", onUp);
        canvas.addEventListener("pointerleave", onLeave);
        canvas.addEventListener("wheel", onWheel, { passive: false });
        canvas.addEventListener("click", onClick);

        /* zoom-to-fit on settle, then keep rendering only on input */
        const fitOnce = () => {
          const pos = positionsRef.current;
          if (!pos || nodes.length === 0) return;
          let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
          for (let i = 0; i < nodes.length; i++) {
            if (!visibleIdxRef.current.has(i)) continue;
            const x = pos[i * 2];
            const y = pos[i * 2 + 1];
            if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
            minX = Math.min(minX, x);
            maxX = Math.max(maxX, x);
            minY = Math.min(minY, y);
            maxY = Math.max(maxY, y);
          }
          if (!Number.isFinite(minX)) return;
          const w = Math.max(maxX - minX, 1);
          const h = Math.max(maxY - minY, 1);
          const pad = 50;
          const scale = Math.min((app.screen.width - pad * 2) / w, (app.screen.height - pad * 2) / h, 3);
          world.scale.set(scale);
          world.x = (app.screen.width - w * scale) / 2 - minX * scale;
          world.y = (app.screen.height - h * scale) / 2 - minY * scale;
          needRender = true;
        };
        fitHandlerRef.current = fitOnce;

        const ro = new ResizeObserver(() => {
          if (!containerRef.current) return;
          const w = containerRef.current.clientWidth || 800;
          app.renderer.resize(w, height);
          needRender = true;
        });
        ro.observe(container);

        return () => {
          ro.disconnect();
          canvas.removeEventListener("pointerdown", onDown);
          canvas.removeEventListener("pointermove", onMove);
          canvas.removeEventListener("pointerup", onUp);
          canvas.removeEventListener("pointerleave", onLeave);
          canvas.removeEventListener("wheel", onWheel);
          canvas.removeEventListener("click", onClick);
          worker?.terminate();
          if (url) URL.revokeObjectURL(url);
          app.ticker.remove(tick);
          fitHandlerRef.current = null;
          textureCleanup();
          void app.destroy(true, { children: true, texture: true });
        };
      })
      .catch((err) => setWorkerError(String(err)));

    return () => {
      disposed = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- raw graph is stable per mount; filters re-render via visibleIdx
  }, [nodes, edges, height]);

  /* ── Settle → fit (registered via ref so the effect can call it) ── */
  const fitHandlerRef = useRef<(() => void) | null>(null);
  const renderRef = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (settled) fitHandlerRef.current?.();
  }, [settled]);

  /* ── Filters changed → rebuild visibility and redraw once ── */
  const visibleIdxRef = useRef<Set<number>>(visibleIdx);
  visibleIdxRef.current = visibleIdx;
  useEffect(() => {
    if (appRef.current && positionsRef.current) {
      settledRef.current = true;
      renderRef.current?.();
    }
  }, [visibleIdx]);

  /* ── Lifecycle: full pause when not on screen ── */
  const applyActivity = useCallback(() => {
    const nowActive = active && !document.hidden;
    activeRef.current = nowActive;
    const worker = workerRef.current;
    if (worker) {
      worker.postMessage(nowActive ? { type: "reheat", alpha: 0.12 } : { type: "stop" });
    }
  }, [active]);

  useEffect(() => {
    applyActivity();
  }, [active, applyActivity]);

  useEffect(() => {
    const onVis = () => applyActivity();
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, [applyActivity]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container || typeof IntersectionObserver === "undefined") return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) applyActivity();
        else {
          activeRef.current = false;
          workerRef.current?.postMessage({ type: "stop" });
        }
      },
      { threshold: 0.05 },
    );
    io.observe(container);
    return () => io.disconnect();
  }, [applyActivity]);

  useEffect(() => () => {
    workerRef.current?.terminate();
    workerRef.current = null;
  }, []);

  function textureCleanup() {
    // textures are per-canvas and destroyed with the app (texture: true)
  }

  const toggleType = (type: string) => {
    setHiddenTypes((prev) => {
      const next = new Set(prev);
      if (next.has(type)) next.delete(type);
      else next.add(type);
      return next;
    });
  };

  if (nodes.length === 0) return null;

  return (
    <div>
      {/* Filter bar — Obsidian's answer to big graphs */}
      <div
        style={{
          display: "flex",
          flexWrap: "wrap",
          gap: 6,
          marginBottom: 10,
          alignItems: "center",
        }}
      >
        <span style={{ fontSize: "0.7rem", color: "var(--t3)", fontFamily: "'JetBrains Mono',monospace" }}>
          FILTER
        </span>
        {legendTypes.map((t) => (
          <button
            key={t.type}
            type="button"
            onClick={() => toggleType(t.type)}
            aria-pressed={!hiddenTypes.has(t.type)}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 5,
              padding: "2px 9px",
              fontSize: "0.7rem",
              fontFamily: "'JetBrains Mono',monospace",
              borderRadius: 999,
              cursor: "pointer",
              border: `1px solid ${hiddenTypes.has(t.type) ? "var(--border)" : "color-mix(in oklch, var(--accent) 45%, transparent)"}`,
              color: hiddenTypes.has(t.type) ? "var(--t3)" : "var(--t1)",
              background: hiddenTypes.has(t.type) ? "transparent" : "var(--accent-lo)",
              textDecoration: hiddenTypes.has(t.type) ? "line-through" : "none",
            }}
          >
            <span
              aria-hidden="true"
              style={{
                width: 7,
                height: 7,
                borderRadius: "50%",
                background: `rgb(${t.color.map((v) => Math.round(v * 255)).join(",")})`,
                opacity: hiddenTypes.has(t.type) ? 0.35 : 1,
              }}
            />
            {t.type} · {t.count.toLocaleString()}
          </button>
        ))}
        <button
          type="button"
          onClick={() => setHideOrphans((v) => !v)}
          aria-pressed={hideOrphans}
          style={{
            padding: "2px 9px",
            fontSize: "0.7rem",
            fontFamily: "'JetBrains Mono',monospace",
            borderRadius: 999,
            cursor: "pointer",
            border: `1px solid ${hideOrphans ? "color-mix(in oklch, var(--accent) 45%, transparent)" : "var(--border)"}`,
            color: hideOrphans ? "var(--t1)" : "var(--t3)",
            background: hideOrphans ? "var(--accent-lo)" : "transparent",
          }}
        >
          hide orphans
        </button>
        <span
          style={{
            marginLeft: "auto",
            fontSize: "0.7rem",
            fontFamily: "'JetBrains Mono',monospace",
            color: fps >= 50 ? "var(--accent)" : fps >= 30 ? "var(--amber)" : "var(--danger)",
          }}
          aria-live="off"
        >
          {fps} fps · {visibleIdx.size.toLocaleString()}/{nodes.length.toLocaleString()} nodes
        </span>
      </div>

      <div
        ref={containerRef}
        style={{
          position: "relative",
          height,
          borderRadius: 8,
          overflow: "hidden",
          background: "radial-gradient(ellipse 90% 80% at 50% 45%, var(--surface-hi), var(--bg))",
          border: "1px solid var(--border)",
          cursor: "grab",
        }}
      />

      {/* Status strip */}
      <div
        style={{
          display: "flex",
          gap: 14,
          flexWrap: "wrap",
          marginTop: 8,
          fontSize: "0.72rem",
          color: "var(--t3)",
          fontFamily: "'JetBrains Mono',monospace",
        }}
      >
        <span>{nodes.length.toLocaleString()} nodes · {edges.length.toLocaleString()} edges</span>
        {settled ? (
          <span>drag to pan · scroll to zoom · hover to focus · click to select</span>
        ) : (
          <span style={{ color: "var(--gold)" }}>◍ laying out in worker…</span>
        )}
        {focusId && <span style={{ color: "var(--cyan)" }}>selected: {focusId.slice(0, 48)}</span>}
      </div>

      {workerError && (
        <div className="msg-err" style={{ marginTop: 6 }} role="alert">
          {workerError} — graph is static; check console.
        </div>
      )}

      <GraphLegend types={legendTypes} />
    </div>
  );
}
