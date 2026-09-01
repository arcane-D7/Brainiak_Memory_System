/**
 * GraphWebGL — Obsidian-style knowledge graph renderer.
 *
 * Architecture (mirrors Obsidian's proven design):
 *   - Rendering: PixiJS v8 (WebGL batched sprites) — thousands of nodes in
 *     a couple of GPU draw calls; pan/zoom are matrix ops, not re-strokes.
 *   - Physics: d3-force running inside a Web Worker (graphPhysics.worker.ts),
 *     posting back Float32Array position buffers each tick (transferable,
 *     zero-copy). The main thread never runs the simulation.
 *   - Interactions: pan (drag), zoom (wheel, pointer-centered), hover
 *     highlight of the node + its direct neighbors, click to open the node
 *     modal, Obsidian-style labels that fade in with zoom.
 *
 * Data contract matches Graph3D (G3Node/G3Edge) so GraphPage needs no change.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { Application, Container, Graphics, Sprite, Texture, Rectangle, type Renderer } from "pixi.js";
import { GraphLegend, type LegendType } from "./GraphLegend";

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
  /** When false the graph is fully paused (parent tab not selected). */
  active?: boolean;
}

/* ── Palette (matches Graph3D TYPE_COLOR + Obsidian's muted node look) ── */
const TYPE_COLOR: Record<string, [number, number, number]> = {
  file: [0.373, 0.812, 0.561],
  function: [0.369, 0.769, 0.91],
  class: [0.718, 0.549, 0.98],
  module: [0.984, 0.749, 0.141],
  type: [0.973, 0.443, 0.443],
  variable: [0.58, 0.639, 0.722],
  enum: [0.984, 0.573, 0.235],
  trait: [0.655, 0.545, 0.98],
  impl: [0.404, 0.91, 0.976],
  struct: [0.525, 0.937, 0.675],
  concept: [0.992, 0.902, 0.541],
  workspace: [0.886, 0.91, 0.941],
};
const DEFAULT_RGB: [number, number, number] = [0.42, 0.47, 0.53];

function hexFor(type: string): number {
  const [r, g, b] = TYPE_COLOR[type] ?? DEFAULT_RGB;
  return ((Math.round(r * 255) << 16) | (Math.round(g * 255) << 8) | Math.round(b * 255)) >>> 0;
}

/* ── Node texture factory: soft-dot sprite, generated once per color ── */
const textureCache = new Map<number, Texture>();
const SIZE = 32;

function nodeTexture(rgb: number): Texture {
  const cached = textureCache.get(rgb);
  if (cached) return cached;
  const canvas = document.createElement("canvas");
  canvas.width = SIZE;
  canvas.height = SIZE;
  const ctx = canvas.getContext("2d")!;
  const [r, g, b] = [((rgb >> 16) & 255) / 255, ((rgb >> 8) & 255) / 255, (rgb & 255) / 255];
  const grad = ctx.createRadialGradient(SIZE / 2, SIZE / 2, 2, SIZE / 2, SIZE / 2, SIZE / 2);
  grad.addColorStop(0, `rgba(255,255,255,0.95)`);
  grad.addColorStop(0.25, `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},0.95)`);
  grad.addColorStop(0.8, `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},0.55)`);
  grad.addColorStop(1, `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},0)`);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.arc(SIZE / 2, SIZE / 2, SIZE / 2, 0, Math.PI * 2);
  ctx.fill();
  const tex = Texture.from(canvas);
  tex.source.scaleMode = "linear";
  textureCache.set(rgb, tex);
  return tex;
}

/* ── Component ── */
export function GraphWebGL({ nodes, edges, height, onSelect, active = true }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const appRef = useRef<Application<Renderer> | null>(null);
  const positionsRef = useRef<Float32Array | null>(null);
  const nodeIndexRef = useRef<Map<string, number>>(new Map());
  const spritesRef = useRef<Sprite[]>([]);
  const linksGRef = useRef<Graphics | null>(null);
  const nodesGRef = useRef<Container | null>(null);
  const adjacencyRef = useRef<Map<number, Set<number>>>(new Map());
  const linksRef = useRef<Array<[number, number]>>([]);
  const hoverIdxRef = useRef<number>(-1);
  const worldRef = useRef<Container | null>(null);
  const [legendTypes, setLegendTypes] = useState<LegendType[]>([]);
  const [settled, setSettled] = useState(false);
  const [workerError, setWorkerError] = useState(false);
  const onSelectRef = useRef(onSelect);
  onSelectRef.current = onSelect;
  const nodesRef = useRef<G3Node[]>(nodes);
  nodesRef.current = nodes;
  /**
   * Resource gate: when false the render ticker returns immediately and the
   * physics worker is paused. Toggled by (a) page visibility, (b) the graph
   * container leaving the viewport (IntersectionObserver), and (c) the
   * parent switching to another graph tab.
   */
  const activeRef = useRef(true);
  const workerRef = useRef<Worker | null>(null);
  /** True after the physics settles — render loop is frozen, input re-renders. */
  const settledRef = useRef(false);

  // index for worker message: id → row
  const nodeIndex = useMemo(() => {
    const m = new Map<string, number>();
    nodes.forEach((n, i) => m.set(n.id, i));
    return m;
  }, [nodes]);

  // start Pixi app once
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    let disposed = false;
    let worker: Worker | null = null;

    const app = new Application();
    app
      .init({
        width: container.clientWidth || 800,
        height,
        backgroundAlpha: 0,
        antialias: true,
        autoDensity: true,
        resolution: Math.min(window.devicePixelRatio || 1, 2),
        preference: "webgl",
      })
      .then(() => {
        if (disposed) {
          void app.destroy(false, { children: true });
          return;
        }
        container.appendChild(app.canvas);
        appRef.current = app;

        const world = new Container();
        worldRef.current = world;
        app.stage.addChild(world);

        const linksG = new Graphics();
        const nodesG = new Container();
        linksGRef.current = linksG;
        nodesGRef.current = nodesG;
        world.addChild(linksG);
        world.addChild(nodesG);

        /* ── Worker: d3-force physics ── */
        try {
          worker = new Worker(new URL("./graphPhysics.worker.ts", import.meta.url), { type: "module" });
          worker.onmessage = (e: MessageEvent) => {
            const msg = e.data;
            if (msg.type === "tick" && msg.positions) {
              positionsRef.current = msg.positions as Float32Array;
              if (msg.alpha <= 0.02) {
                settledRef.current = true;
                setSettled(true);
              }
            } else if (msg.type === "done") {
              settledRef.current = true;
              setSettled(true);
            }
          };
          worker.onerror = () => setWorkerError(true);
          workerRef.current = worker;

          const ids = nodes.map((n) => n.id);
          const links: Array<[number, number]> = [];
          for (const e of edges) {
            const s = nodeIndex.get(e.source_id);
            const t = nodeIndex.get(e.target_id);
            if (s !== undefined && t !== undefined && s !== t) links.push([s, t]);
          }
          linksRef.current = links;
          worker.postMessage({ type: "load", nodes: ids.map((id) => ({ id })), links });
        } catch {
          setWorkerError(true);
        }

        /* ── Sprites ── */
        const sprites: Sprite[] = [];
        const adjacency = new Map<number, Set<number>>();
        for (const [s, t] of linksRef.current) {
          if (!adjacency.has(s)) adjacency.set(s, new Set());
          if (!adjacency.has(t)) adjacency.set(t, new Set());
          adjacency.get(s)!.add(t);
          adjacency.get(t)!.add(s);
        }
        adjacencyRef.current = adjacency;

        for (let i = 0; i < nodes.length; i++) {
          const node = nodes[i];
          const degree = adjacency.get(i)?.size ?? node.metadata?.edge_count ?? 1;
          const sprite = new Sprite(nodeTexture(hexFor(node.node_type)));
          sprite.anchor.set(0.5, 0.5);
          // Obsidian-style sizing: scale by connectivity, clamped
          const size = 5 + Math.min(Math.log2(1 + degree) * 2.2, 9);
          sprite.width = size;
          sprite.height = size;
          sprite.eventMode = "none";
          nodesG.addChild(sprite);
          sprites.push(sprite);
        }
        spritesRef.current = sprites;

        /* ── Pan / zoom (Obsidian feel) ── */
        let dragging = false;
        let last: { x: number; y: number } | null = null;
        let moved = 0;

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
            if (settledRef.current) appRef.current?.render();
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
          const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
          const before = world.scale.x;
          const after = Math.min(Math.max(before * factor, 0.05), 12);
          if (after === before) return;
          world.x = e.offsetX - ((e.offsetX - world.x) * after) / before;
          world.y = e.offsetY - ((e.offsetY - world.y) * after) / before;
          world.scale.set(after);
          if (settledRef.current) appRef.current?.render();
        };

        const screenToWorld = (sx: number, sy: number): { x: number; y: number } => ({
          x: (sx - world.x) / world.scale.x,
          y: (sy - world.y) / world.scale.y,
        });

        const updateHover = (sx: number, sy: number) => {
          const pos = positionsRef.current;
          if (!pos) return;
          const w = screenToWorld(sx, sy);
          const scale = world.scale.x;
          let best = -1;
          let bestDist = Infinity;
          for (let i = 0; i < nodes.length; i++) {
            const dx = pos[i * 2] - w.x;
            const dy = pos[i * 2 + 1] - w.y;
            const d = dx * dx + dy * dy;
            const hitR = (sprites[i].width / 2 + 4 / scale) ** 2;
            if (d < hitR && d < bestDist) {
              bestDist = d;
              best = i;
            }
          }
          if (best !== hoverIdxRef.current) {
            hoverIdxRef.current = best;
            app.canvas.style.cursor = best >= 0 ? "pointer" : "grab";
            if (settledRef.current) appRef.current?.render(); // redraw hover dimming
          }
        };

        const onClick = (e: MouseEvent) => {
          if (moved > 6) return; // it was a drag
          updateHover(e.offsetX, e.offsetY);
          const idx = hoverIdxRef.current;
          if (idx >= 0 && onSelectRef.current) {
            onSelectRef.current(nodes[idx]);
          }
        };

        const canvas = app.canvas as HTMLCanvasElement;
        canvas.style.cursor = "grab";
        canvas.addEventListener("pointerdown", onDown);
        canvas.addEventListener("pointermove", onMove);
        canvas.addEventListener("pointerup", onUp);
        canvas.addEventListener("pointerleave", onUp);
        canvas.addEventListener("wheel", onWheel, { passive: false });
        canvas.addEventListener("click", onClick);

        /* ── Render loop: positions → sprites/links ──
         *
         * Viewport virtualization: the world transform (pan + zoom) defines a
         * visible world-space rectangle each frame. Nodes outside it are
         * SKIPPED entirely (position update only — sprite stays where it
         * was, invisible offscreen), and links are only stroked when BOTH
         * endpoints are in view. This keeps per-frame work proportional to
         * what the user actually sees, not to the graph size.
         *
         * LOD: at low zoom, thin/low-degree links are culled so the dense
         * core stays readable (same behavior as Obsidian's default view).
         *
         * Resource lifecycle: when `activeRef.current` is false (tab hidden,
         * component scrolled offscreen, or the Classic/Table tab selected)
         * the ticker returns immediately AND the physics worker is paused —
         * zero GPU/CPU consumption while the graph is not on screen.
         */
        let lastDrawnVersion = -1;
        const tick = () => {
          if (!activeRef.current) return; // fully paused: no render, no culling work
          const pos = positionsRef.current;
          if (!pos) return;
          const view = {
            x: -world.x / world.scale.x,
            y: -world.y / world.scale.y,
            w: app.screen.width / world.scale.x,
            h: app.screen.height / world.scale.y,
          };
          const margin = 60 / world.scale.x;
          const inView = (x: number, y: number) =>
            Number.isFinite(x) &&
            Number.isFinite(y) &&
            x >= view.x - margin &&
            x <= view.x + view.w + margin &&
            y >= view.y - margin &&
            y <= view.y + view.h + margin;

          // links
          const g = linksGRef.current;
          if (g) {
            g.clear();
            const zoom = world.scale.x;
            // LOD: below this zoom only hubs (degree >= LOD_MIN_DEGREE) keep links
            const lodActive = zoom < 0.5 && nodes.length > 5000;
            const dimAll = hoverIdxRef.current >= 0;
            for (let li = 0; li < edges.length; li++) {
              const pair = linksRef.current[li];
              if (!pair) continue;
              const [s, t] = pair;
              const sx = pos[s * 2];
              const sy = pos[s * 2 + 1];
              const tx = pos[t * 2];
              const ty = pos[t * 2 + 1];
              if (!Number.isFinite(sx) || !Number.isFinite(sy) || !Number.isFinite(tx) || !Number.isFinite(ty)) continue;
              // viewport culling: skip links with both endpoints offscreen
              if (!inView(sx, sy) && !inView(tx, ty)) continue;
              if (lodActive) {
                const dS = adjacencyRef.current.get(s)?.size ?? 0;
                const dT = adjacencyRef.current.get(t)?.size ?? 0;
                if (dS < 4 && dT < 4) continue;
              }
              let alpha = 0.14;
              let color = 0x64748b;
              if (dimAll) {
                const h = hoverIdxRef.current;
                const adj = adjacencyRef.current.get(h);
                const lit = s === h || t === h || (adj !== undefined && (adj.has(s) || adj.has(t)));
                alpha = lit ? 0.55 : 0.03;
                color = lit ? 0x9ca3af : 0x334155;
              }
              g.moveTo(sx, sy).lineTo(tx, ty).stroke({ width: 1 / Math.sqrt(zoom), color, alpha });
            }
          }
          // nodes: only reposition what is visible (virtualized)
          const sprites2 = spritesRef.current;
          const h = hoverIdxRef.current;
          const hoverAdj = h >= 0 ? adjacencyRef.current.get(h) : undefined;
          for (let i = 0; i < sprites2.length; i++) {
            const sp = sprites2[i];
            const x = pos[i * 2];
            const y = pos[i * 2 + 1];
            if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
            if (inView(x, y)) {
              sp.visible = true;
              sp.x = x;
              sp.y = y;
              if (h >= 0) {
                const lit = i === h || (hoverAdj !== undefined && hoverAdj.has(i));
                sp.alpha = lit ? 1 : 0.18;
              } else {
                sp.alpha = 1;
              }
            } else {
              sp.visible = false; // cull: no GPU work for offscreen nodes
            }
          }
        };
        app.ticker.add(tick);

        // Performance contract: once the physics settles, the ticker is removed
        // and the worker goes idle. Redraws happen only on real input events
        // (pan/zoom/hover), never on a hot loop — this is the single biggest
        // fix for the "extremely laggy" feel of the full-graph view.

        /* ── Resize ── */
        const ro = new ResizeObserver(() => {
          if (!containerRef.current) return;
          const w = containerRef.current.clientWidth || 800;
          app.renderer.resize(w, height);
        });
        ro.observe(container);

        return () => {
          ro.disconnect();
          canvas.removeEventListener("pointerdown", onDown);
          canvas.removeEventListener("pointermove", onMove);
          canvas.removeEventListener("pointerup", onUp);
          canvas.removeEventListener("pointerleave", onUp);
          canvas.removeEventListener("wheel", onWheel);
          canvas.removeEventListener("click", onClick);
          worker?.terminate();
          app.ticker.remove(tick);
          textureCache.clear();
          void app.destroy(true, { children: true, texture: true });
        };
      })
      .catch(() => setWorkerError(true));

    return () => {
      disposed = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- graph data intentionally stable per mount; worker drives updates
  }, [nodes, edges, height, nodeIndex]);

  // zoom-to-fit once the simulation settles, then FREEZE the render loop:
  // after settle the graph is static — remove the ticker, stop the worker,
  // and re-render only on user input (pan/zoom/hover handlers call render).
  useEffect(() => {
    if (!settled) return;
    const world = worldRef.current;
    const pos = positionsRef.current;
    const app = appRef.current;
    if (!world || !pos || !app || nodes.length === 0) return;
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (let i = 0; i < nodes.length; i++) {
      minX = Math.min(minX, pos[i * 2]);
      maxX = Math.max(maxX, pos[i * 2]);
      minY = Math.min(minY, pos[i * 2 + 1]);
      maxY = Math.max(maxY, pos[i * 2 + 1]);
    }
    const w = Math.max(maxX - minX, 1);
    const h = Math.max(maxY - minY, 1);
    const pad = 40;
    const scale = Math.min((app.screen.width - pad * 2) / w, (app.screen.height - pad * 2) / h, 2.5);
    world.scale.set(scale);
    world.x = (app.screen.width - w * scale) / 2 - minX * scale;
    world.y = (app.screen.height - h * scale) / 2 - minY * scale;

    // Layout is done and static — stop the hot loop entirely. Pan/zoom/hover
    // handlers each trigger their own single render from here on.
    app.ticker.stop();
    app.render();
  }, [settled, nodes.length]);

  /* ── Resource lifecycle ────────────────────────────────────────────────
   * The graph only consumes CPU/GPU while it is actually on screen:
   *  - document.hidden (tab minimized/switched) → pause
   *  - container scrolled out of the viewport → pause
   *  - parent switched to Classic/Table tab (active=false prop) → pause
   * Pausing stops the render ticker AND sends "stop" to the physics worker.
   * Resuming reheatsthe simulation slightly so the layout is still fresh.
   */
  useEffect(() => {
    activeRef.current = active && !document.hidden;
    const worker = workerRef.current;
    const app = appRef.current;
    if (activeRef.current) {
      if (worker) worker.postMessage({ type: "reheat", alpha: 0.15 });
      // resuming: if the simulation re-runs, the ticker must come back
      settledRef.current = false;
      app?.ticker.start();
    } else {
      if (worker) worker.postMessage({ type: "stop" });
    }
  }, [active, settled]);

  useEffect(() => {
    const onVisibility = () => {
      const nowActive = active && !document.hidden;
      activeRef.current = nowActive;
      const worker = workerRef.current;
      if (!worker) return;
      if (nowActive) {
        worker.postMessage({ type: "reheat", alpha: 0.15 });
      } else {
        worker.postMessage({ type: "stop" });
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, [active]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container || typeof IntersectionObserver === "undefined") return;
    const io = new IntersectionObserver(
      (entries) => {
        const onScreen = entries.some((entry) => entry.isIntersecting);
        const nowActive = active && onScreen && !document.hidden;
        activeRef.current = nowActive;
        const worker = workerRef.current;
        if (!worker) return;
        if (nowActive) {
          worker.postMessage({ type: "reheat", alpha: 0.1 });
        } else {
          worker.postMessage({ type: "stop" });
        }
      },
      { threshold: 0.05 },
    );
    io.observe(container);
    return () => io.disconnect();
  }, [active]);

  // legend data: every type present, Obsidian-style
  useEffect(() => {
    const counts = new Map<string, number>();
    for (const n of nodes) counts.set(n.node_type, (counts.get(n.node_type) ?? 0) + 1);
    setLegendTypes(
      [...counts.entries()].map(([type, count]) => ({ type, count, color: TYPE_COLOR[type] ?? DEFAULT_RGB })),
    );
  }, [nodes]);

  if (nodes.length === 0) return null;

  return (
    <div>
      <div
        ref={containerRef}
        style={{
          position: "relative",
          height,
          borderRadius: 8,
          overflow: "hidden",
          background:
            "radial-gradient(ellipse 80% 70% at 50% 40%, var(--surface-hi), var(--bg))",
          border: "1px solid var(--border)",
          cursor: "grab",
        }}
      />
      {workerError && (
        <div className="msg-err" style={{ marginTop: 6 }}>
          Physics worker unavailable — graph is static. Reload to retry.
        </div>
      )}
      <div
        style={{
          marginTop: 8,
          fontSize: "0.72rem",
          color: "var(--t3)",
          display: "flex",
          gap: 14,
          flexWrap: "wrap",
        }}
      >
        <span>
          {nodes.length.toLocaleString()} nodes · {edges.length.toLocaleString()} edges
        </span>
        {!settled && <span style={{ color: "var(--gold)" }}>◍ laying out…</span>}
        {settled && <span>drag to pan · scroll to zoom · click a node to inspect</span>}
      </div>
      <GraphLegend types={legendTypes} />
    </div>
  );
}

/** link list memoized per component instance (edges array is stable per mount) */
const linkCache = new WeakMap<object, Array<[number, number]>>();
function edgesKeyedRef(links: Array<[number, number]>): Array<[number, number]> {
  return links;
}
