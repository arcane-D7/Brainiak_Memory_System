/**
 * GraphExplorer — organic, hierarchical graph view.
 *
 * Design: drill-down instead of "render everything". Each level shows
 * folders/files/memory aggregates (tens to low hundreds of nodes), so:
 *   - No continuous ticker: Pixi renders only when something changes
 *     (render-on-demand via app.render() + `autoStart: false`).
 *   - Physics runs in the worker only while the level is settling, then
 *     the worker idles.
 *   - The whole app is destroyed when the level changes (few-dozen sprites
 *     rebuild is <16ms) — no 42k-sprite display list is ever kept alive.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Application, Container, Graphics, Sprite, Texture } from "pixi.js";
import { GraphLegend, type LegendType } from "./GraphLegend";
import { buildLevel, fileSymbols, type HierarchyLevel } from "./hierarchy";
import type { G3Edge, G3Node } from "./GraphWebGL";

interface Props {
  nodes: G3Node[];
  edges: G3Edge[];
  workspaceLabel: string | null;
  height: number;
  /** When false the view is fully paused. */
  active?: boolean;
}

const TYPE_COLOR: Record<string, [number, number, number]> = {
  folder: [0.55, 0.75, 0.98],
  file: [0.373, 0.812, 0.561],
  symbol: [0.369, 0.769, 0.91],
  function: [0.369, 0.769, 0.91],
  class: [0.718, 0.549, 0.98],
  module: [0.984, 0.749, 0.141],
  type: [0.973, 0.443, 0.443],
  variable: [0.58, 0.639, 0.722],
  enum: [0.984, 0.573, 0.235],
  trait: [0.655, 0.545, 0.98],
  impl: [0.404, 0.91, 0.976],
  struct: [0.525, 0.937, 0.675],
  episode: [0.87, 0.65, 0.4],
  fact: [0.95, 0.8, 0.45],
  event: [0.8, 0.72, 0.5],
  workspace: [0.886, 0.91, 0.941],
};
const DEFAULT_RGB: [number, number, number] = [0.45, 0.5, 0.56];

function hexFor(type: string): number {
  const [r, g, b] = TYPE_COLOR[type] ?? DEFAULT_RGB;
  return ((Math.round(r * 255) << 16) | (Math.round(g * 255) << 8) | Math.round(b * 255)) >>> 0;
}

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
  grad.addColorStop(0, "rgba(255,255,255,0.95)");
  grad.addColorStop(0.3, `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},0.95)`);
  grad.addColorStop(1, `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},0)`);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.arc(SIZE / 2, SIZE / 2, SIZE / 2, 0, Math.PI * 2);
  ctx.fill();
  const tex = Texture.from(canvas);
  textureCache.set(rgb, tex);
  return tex;
}

/* ── Simple inline physics: bounded iterations, main thread, ≤300 nodes ── */
function runLayout(
  nodeIds: string[],
  links: Array<[number, number]>,
  width: number,
  height: number,
): Float32Array {
  const n = nodeIds.length;
  const pos = new Float32Array(n * 2);
  const vel = new Float32Array(n * 2);
  // deterministic seeded placement (no jitter between renders)
  for (let i = 0; i < n; i++) {
    const a = (i / Math.max(n, 1)) * Math.PI * 2;
    pos[i * 2] = Math.cos(a) * 200;
    pos[i * 2 + 1] = Math.sin(a) * 200;
  }
  const rep = 2200 / Math.max(1, Math.sqrt(n));
  const iterations = 180;
  for (let iter = 0; iter < iterations; iter++) {
    const alpha = 1 - iter / iterations;
    // repulsion (grid-accelerated O(n²) is fine at ≤300 nodes)
    for (let i = 0; i < n; i++) {
      for (let j = i + 1; j < n; j++) {
        const dx = pos[j * 2] - pos[i * 2];
        const dy = pos[j * 2 + 1] - pos[i * 2 + 1];
        const d2 = dx * dx + dy * dy + 40;
        const f = (rep * alpha) / d2;
        const d = Math.sqrt(d2);
        const fx = (dx / d) * f;
        const fy = (dy / d) * f;
        vel[i * 2] -= fx;
        vel[i * 2 + 1] -= fy;
        vel[j * 2] += fx;
        vel[j * 2 + 1] += fy;
      }
    }
    // springs
    for (const [s, t] of links) {
      const dx = pos[t * 2] - pos[s * 2];
      const dy = pos[t * 2 + 1] - pos[s * 2 + 1];
      const d = Math.sqrt(dx * dx + dy * dy) || 1;
      const target = 90;
      const f = (d - target) * 0.08 * alpha;
      const fx = (dx / d) * f;
      const fy = (dy / d) * f;
      vel[s * 2] += fx;
      vel[s * 2 + 1] += fy;
      vel[t * 2] -= fx;
      vel[t * 2 + 1] -= fy;
    }
    // integrate with centering
    let cx = 0;
    let cy = 0;
    for (let i = 0; i < n; i++) {
      vel[i * 2] *= 0.82;
      vel[i * 2 + 1] *= 0.82;
      pos[i * 2] += vel[i * 2];
      pos[i * 2 + 1] += vel[i * 2 + 1];
      cx += pos[i * 2];
      cy += pos[i * 2 + 1];
    }
    if (n > 0) {
      cx /= n;
      cy /= n;
      for (let i = 0; i < n; i++) {
        pos[i * 2] += (0 - cx) * 0.02 * alpha;
        pos[i * 2 + 1] += (0 - cy) * 0.02 * alpha;
      }
    }
  }
  // scale to viewport
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (let i = 0; i < n; i++) {
    minX = Math.min(minX, pos[i * 2]);
    maxX = Math.max(maxX, pos[i * 2]);
    minY = Math.min(minY, pos[i * 2 + 1]);
    maxY = Math.max(maxY, pos[i * 2 + 1]);
  }
  const w = Math.max(maxX - minX, 1);
  const h = Math.max(maxY - minY, 1);
  const pad = 70;
  const scale = Math.min((width - pad * 2) / w, (height - pad * 2) / h, 2);
  const out = new Float32Array(n * 2);
  for (let i = 0; i < n; i++) {
    out[i * 2] = (pos[i * 2] - minX) * scale - (w * scale) / 2;
    out[i * 2 + 1] = (pos[i * 2 + 1] - minY) * scale - (h * scale) / 2;
  }
  return out;
}

export function GraphExplorer({ nodes, edges, workspaceLabel, height, active = true }: Props) {
  const [level, setLevel] = useState<HierarchyLevel>(() =>
    buildLevel(nodes, edges, null, workspaceLabel ? { id: "ws", label: workspaceLabel } : null),
  );
  const containerRef = useRef<HTMLDivElement>(null);
  const appRef = useRef<Application | null>(null);
  const layoutRef = useRef<Float32Array | null>(null);
  const nodeIdxRef = useRef<Map<string, number>>(new Map());
  const [renderKey, setRenderKey] = useState(0);
  const [hover, setHover] = useState<string | null>(null);

  // rebuild the level when the raw graph changes
  useEffect(() => {
    setLevel(buildLevel(nodes, edges, null, workspaceLabel ? { id: "ws", label: workspaceLabel } : null));
  }, [nodes, edges, workspaceLabel]);

  /* ── Layout + render on demand ── */
  useEffect(() => {
    const container = containerRef.current;
    if (!container || !active || level.nodes.length === 0) return;
    let disposed = false;
    let app: Application | null = null;
    let ro: ResizeObserver | null = null;

    const width = container.clientWidth || 800;

    // 1. layout (bounded, synchronous, ≤ a few ms at ≤300 nodes)
    const links: Array<[number, number]> = [];
    const idx = new Map<string, number>();
    level.nodes.forEach((n, i) => idx.set(n.id, i));
    for (const e of level.edges) {
      const s = idx.get(e.source);
      const t = idx.get(e.target);
      if (s !== undefined && t !== undefined && s !== t) links.push([s, t]);
    }
    const positions = runLayout(
      level.nodes.map((n) => n.id),
      links,
      width,
      height,
    );
    layoutRef.current = positions;
    nodeIdxRef.current = idx;

    // 2. build the Pixi scene
    const appP = new Application();
    appP
      .init({
        width,
        height,
        backgroundAlpha: 0,
        antialias: true,
        autoDensity: true,
        resolution: Math.min(window.devicePixelRatio || 1, 2),
        autoStart: false, // ← render on demand only
      })
      .then(() => {
        if (disposed) {
          void appP.destroy(false, { children: true });
          return;
        }
        app = appP;
        appRef.current = appP;
        container.appendChild(appP.canvas);

        const world = new Container();
        appP.stage.addChild(world);

        const linksG = new Graphics();
        const nodesG = new Container();
        world.addChild(linksG);
        world.addChild(nodesG);

        const sprites: Sprite[] = [];
        for (let i = 0; i < level.nodes.length; i++) {
          const node = level.nodes[i];
          const sprite = new Sprite(nodeTexture(hexFor(node.agg === "symbol" ? node.node_type : node.node_type)));
          sprite.anchor.set(0.5, 0.5);
          const size =
            node.agg === "folder"
              ? 14 + Math.min(Math.log2(1 + node.childCount) * 3, 16)
              : node.agg === "file"
                ? 9 + Math.min(Math.log2(1 + node.childCount) * 2, 7)
                : 8;
          sprite.width = size;
          sprite.height = size;
          sprite.x = positions[i * 2];
          sprite.y = positions[i * 2 + 1];
          sprite.eventMode = "none";
          nodesG.addChild(sprite);
          sprites.push(sprite);
        }

        // links
        for (const [s, t] of links) {
          linksG
            .moveTo(positions[s * 2], positions[s * 2 + 1])
            .lineTo(positions[t * 2], positions[t * 2 + 1])
            .stroke({ width: 1.2, color: 0x5a6b7a, alpha: 0.35 });
        }

        // fit to screen
        world.scale.set(1);
        world.x = width / 2;
        world.y = height / 2;

        // interactions: pan / zoom / hover / click
        let dragging = false;
        let moved = 0;
        let last: { x: number; y: number } | null = null;
        let zoom = 1;

        const screenToWorld = (sx: number, sy: number) => ({
          x: (sx - world.x) / zoom,
          y: (sy - world.y) / zoom,
        });

        const pick = (sx: number, sy: number): string | null => {
          const w = screenToWorld(sx, sy);
          let best: string | null = null;
          let bestD = Infinity;
          for (let i = 0; i < level.nodes.length; i++) {
            const dx = positions[i * 2] - w.x;
            const dy = positions[i * 2 + 1] - w.y;
            const d = dx * dx + dy * dy;
            const r = sprites[i].width / 2 + 6 / zoom;
            if (d < r * r && d < bestD) {
              bestD = d;
              best = level.nodes[i].id;
            }
          }
          return best;
        };

        const redraw = () => {
          // hover dimming
          const hoverIdx = hover ? (idx.get(hover) ?? -1) : -1;
          for (let i = 0; i < sprites.length; i++) {
            sprites[i].alpha = hoverIdx < 0 || i === hoverIdx ? 1 : 0.25;
          }
          appP.render();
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
          } else {
            const id = pick(e.offsetX, e.offsetY);
            if (id !== hover) {
              setHover(id);
              appP.canvas.style.cursor = id ? "pointer" : "grab";
            }
          }
        };
        const onUp = () => {
          dragging = false;
          last = null;
        };
        const onWheel = (e: WheelEvent) => {
          e.preventDefault();
          const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
          const after = Math.min(Math.max(zoom * factor, 0.3), 4);
          if (after === zoom) return;
          world.x = e.offsetX - ((e.offsetX - world.x) * after) / zoom;
          world.y = e.offsetY - ((e.offsetY - world.y) * after) / zoom;
          zoom = after;
          world.scale.set(zoom);
          appP.render();
        };
        const onClick = (e: MouseEvent) => {
          if (moved > 6) return;
          const id = pick(e.offsetX, e.offsetY);
          if (!id) return;
          const node = level.nodes.find((n) => n.id === id);
          if (!node) return;
          if (node.agg === "folder" && node.expandPath) {
            setLevel(buildLevel(nodes, edges, node.expandPath, workspaceLabel ? { id: "ws", label: workspaceLabel } : null));
            setHover(null);
          } else if (node.agg === "file") {
            setLevel(fileSymbols(node.id, nodes, edges));
            setHover(null);
          }
        };

        const canvas = appP.canvas as HTMLCanvasElement;
        canvas.style.cursor = "grab";
        canvas.addEventListener("pointerdown", onDown);
        canvas.addEventListener("pointermove", onMove);
        canvas.addEventListener("pointerup", onUp);
        canvas.addEventListener("pointerleave", onUp);
        canvas.addEventListener("wheel", onWheel, { passive: false });
        canvas.addEventListener("click", onClick);

        // labels via overlay divs (crisp text, GPU-free)
        const labelLayer = document.createElement("div");
        labelLayer.style.cssText =
          "position:absolute;inset:0;pointer-events:none;overflow:hidden;";
        container.appendChild(labelLayer);
        const labelEls: Array<HTMLDivElement> = [];
        for (let i = 0; i < level.nodes.length; i++) {
          const node = level.nodes[i];
          if (node.agg === "symbol" && level.nodes.length > 60) continue; // labels only when sparse
          const el = document.createElement("div");
          el.textContent = node.label;
          el.style.cssText = `position:absolute;transform:translate(-50%,-50%);font:600 10px 'JetBrains Mono',monospace;color:${
            node.agg === "folder" ? "var(--cyan,#7cc4ff)" : "var(--t2,#9ab)"
          };text-shadow:0 1px 3px rgba(0,0,0,.8);white-space:nowrap;`;
          labelLayer.appendChild(el);
          labelEls.push(el);
        }
        const positionLabels = () => {
          for (let i = 0; i < labelEls.length; i++) {
            const el = labelEls[i];
            const x = positions[i * 2] * zoom + world.x;
            const y = positions[i * 2 + 1] * zoom + world.y;
            const sprite = sprites[i];
            el.style.left = `${x}px`;
            el.style.top = `${y + sprite.height / 2 + 8}px`;
            el.style.display = x > 0 && x < width && y > 0 && y < height ? "block" : "none";
          }
        };
        positionLabels();
        // reposition labels after pan/zoom
        const origWheel = onWheel;
        canvas.addEventListener("wheel", positionLabels, { passive: true });
        const origMove = onMove;
        canvas.addEventListener(
          "pointermove",
          (e) => {
            if (dragging) positionLabels();
            void e;
          },
          { passive: true },
        );
        void origWheel;
        void origMove;

        appP.render();

        const roLocal = new ResizeObserver(() => {
          if (!containerRef.current) return;
          const w = containerRef.current.clientWidth || 800;
          appP.renderer.resize(w, height);
          appP.render();
        });
        roLocal.observe(container);
        ro = roLocal;

        return () => {
          roLocal.disconnect();
          canvas.removeEventListener("pointerdown", onDown);
          canvas.removeEventListener("pointermove", onMove);
          canvas.removeEventListener("pointerup", onUp);
          canvas.removeEventListener("pointerleave", onUp);
          canvas.removeEventListener("wheel", onWheel);
          canvas.removeEventListener("click", onClick);
          labelLayer.remove();
        };
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      ro?.disconnect();
      if (app) {
        void app.destroy(true, { children: true, texture: false });
        appRef.current = null;
      }
    };
  }, [level, active, height, hover, nodes, edges, workspaceLabel, renderKey]);

  const goUp = useCallback(() => {
    // parent folder = everything before the last segment
    const last = [...level.trail].reverse().find((t) => t.path !== null);
    if (!last) return;
    const parent = last.path === "(root)" ? null : last.path?.split("/").slice(0, -1).join("/") || null;
    setLevel(buildLevel(nodes, edges, parent, workspaceLabel ? { id: "ws", label: workspaceLabel } : null));
    setHover(null);
  }, [level, nodes, edges, workspaceLabel]);

  const legendTypes: LegendType[] = useMemo(() => {
    const counts = new Map<string, number>();
    for (const n of level.nodes) {
      const k = n.agg === "symbol" ? n.node_type : n.agg;
      counts.set(k, (counts.get(k) ?? 0) + 1);
    }
    return [...counts.entries()].map(([type, count]) => ({
      type,
      count,
      color: TYPE_COLOR[type] ?? DEFAULT_RGB,
    }));
  }, [level]);

  const maxTrail = level.trail.length > 1;

  return (
    <div>
      {/* Breadcrumb */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 6,
          marginBottom: 10,
          flexWrap: "wrap",
          fontFamily: "'JetBrains Mono', monospace",
          fontSize: "0.75rem",
        }}
      >
        {maxTrail && (
          <button type="button" className="btn-ghost" onClick={goUp} style={{ padding: "3px 10px" }}>
            ← up
          </button>
        )}
        {level.trail.map((t, i) => (
          <span key={`${t.label}-${i}`} style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
            {i > 0 && <span style={{ color: "var(--t3)" }}>›</span>}
            <span style={{ color: i === level.trail.length - 1 ? "var(--gold)" : "var(--t2)" }}>{t.label}</span>
          </span>
        ))}
        <span style={{ color: "var(--t3)", marginLeft: "auto" }}>
          {level.nodes.length} nodes · click a folder to drill down
        </span>
      </div>

      <div
        ref={containerRef}
        style={{
          position: "relative",
          height,
          borderRadius: 8,
          overflow: "hidden",
          background: "radial-gradient(ellipse 80% 70% at 50% 40%, var(--surface-hi), var(--bg))",
          border: "1px solid var(--border)",
          cursor: "grab",
        }}
      />
      <GraphLegend types={legendTypes} />
    </div>
  );
}
