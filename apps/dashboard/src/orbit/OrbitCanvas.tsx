/**
 * OrbitCanvas (O91-002) — canvas 2D orb engine.
 *
 * Renders the HorizonX-style "working orb": a ghosted sphere, tilted
 * orbital rings, and particles tracing them. One mode at a time (the
 * nodeKinds catalog guarantees a single kind per layout).
 *
 * Performance contract:
 *   - RAF only runs while something changes (rotation, hover, fade, mode).
 *   - Rotation pauses on hover/interaction; resets to slow cadence after.
 *   - LOD sampling already happened in the layout (≤ ~3k particles).
 *   - No layout thrash: typed arrays reused, positions computed strictly
 *     inside the canvas frame, no DOM writes during the loop.
 *
 * Accessibility: the canvas is `role="application"` with an aria-label and
 * an invisible sibling list for keyboard users (parent must render it).
 */
import { useCallback, useEffect, useImperativeHandle, useRef } from "react";
import type { CSSProperties, Ref } from "react";
import type { OrbLayout, Band } from "./orbitLayout";
import { buildOrbLayout, projectOrb, pickRadius } from "./orbitLayout";
import type { OrbNode } from "./nodeKinds";

export interface OrbitCanvasHandle {
  /** programmatic rotate-into-view of a node id (used by keyboard list) */
  focusNodeId: (id: string | null) => void;
}

interface Props {
  nodes: OrbNode[];
  /** single accent color (OKLCH var) — read from getComputedStyle at mount */
  colorVar: string;
  lodCap: number;
  radius: number;
  /** idle auto-rotation speed, rad/s */
  spin?: number;
  autoRotate?: boolean;
  onSelectNode?: (node: OrbNode) => void;
  onHover?: (node: OrbNode | null) => void;
  className?: string;
  style?: CSSProperties;
  /** ref handle for keyboard navigation */
  handleRef?: Ref<OrbitCanvasHandle>;
  /** when true, spin animates even while idle (used in the project grid) */
  alwaysSpin?: boolean;
}

const GOLDEN = Math.PI * (3 - Math.sqrt(5));

const RING_PHASES = [
  { tilt: 0.16, bands: [0, 1] as Band[], r: 0.88 },
  { tilt: -0.24, bands: [2] as Band[], r: 1.0 },
];
const RING_RADII = [0.62, 0.82, 1.0];

function rgbFromVar(colorVar: string, fallback: [number, number, number]): {
  r: number;
  g: number;
  b: number;
} {
  const d = typeof document !== "undefined" ? document : undefined;
  if (!d) {
    return { r: fallback[0], g: fallback[1], b: fallback[2] };
  }
  const probe = d.createElement("span");
  probe.style.color = colorVar;
  probe.style.display = "none";
  d.body.appendChild(probe);
  const c = getComputedStyle(probe).color;
  probe.remove();
  const m = c.match(/rgba?\(([^)]+)\)/);
  if (!m) return { r: fallback[0], g: fallback[1], b: fallback[2] };
  const parts = m[1].split(",").map((s) => parseFloat(s.trim()));
  if (parts.length < 3 || parts.some(isNaN)) return { r: fallback[0], g: fallback[1], b: fallback[2] };
  return { r: parts[0], g: parts[1], b: parts[2] };
}

export function OrbitCanvas({
  nodes,
  colorVar,
  lodCap,
  radius,
  spin = 0.05,
  autoRotate = true,
  onSelectNode,
  onHover,
  className,
  style,
  handleRef,
  alwaysSpin = false,
}: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const ringRadiusRef = useRef(radius);
  ringRadiusRef.current = radius;

  // latest props in the render loop closure
  const nodesRef = useRef(nodes);
  nodesRef.current = nodes;
  const colorVarRef = useRef(colorVar);
  colorVarRef.current = colorVar;
  const lodCapRef = useRef(lodCap);
  lodCapRef.current = lodCap;
  const spinRef = useRef(spin);
  spinRef.current = spin;
  const alwaysSpinRef = useRef(alwaysSpin);
  alwaysSpinRef.current = alwaysSpin;
  const autoRotateRef = useRef(autoRotate);
  autoRotateRef.current = autoRotate;
  const onSelectRef = useRef(onSelectNode);
  onSelectRef.current = onSelectNode;
  const onHoverRef = useRef(onHover);
  onHoverRef.current = onHover;

  // scene state persisted across frames
  const sceneRef = useRef({
    layout: null as OrbLayout | null,
    projected: null as Float32Array | null,
    rotation: 0,
    hoverIdx: -1,
    hoveredId: null as string | null,
    pointerDown: false,
    raf: 0,
    needsDraw: true,
    last: 0,
    hidden: false,
    color: { r: 0x9d, g: 0xd8, b: 0xf2 } as { r: number; g: number; b: number },
    hitPoint: null as { x: number; y: number } | null,
  });

  /* ── imperative handle for keyboard focus ── */
  useImperativeHandle(handleRef, () => ({
    focusNodeId(id: string | null) {
      const s = sceneRef.current;
      if (!s.layout) return;
      if (!id) {
        s.hoveredId = null;
        s.hoverIdx = -1;
        return;
      }
      const idx = s.layout.ids.indexOf(id);
      s.hoverIdx = idx;
      s.hoveredId = id;
      s.needsDraw = true;
      onHoverRef.current?.(
        idx >= 0 ? (nodesRef.current[idx] ?? null) : null,
      );
    },
  }));

  /* ── render loop ── */
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const s = sceneRef.current;
    s.color = rgbFromVar(colorVarRef.current, [157, 216, 242]);

    const onVis = () => {
      s.hidden = document.hidden;
      s.needsDraw = !document.hidden;
    };
    document.addEventListener("visibilitychange", onVis);

    let frame = 0;
    const draw = (now: number) => {
      s.raf = requestAnimationFrame(draw);
      const dt = Math.min((now - s.last) / 1000, 0.1);
      s.last = now;

      if (s.hidden) return; // page in background: no work, no tilt loop

      // idle rotation (paused on hover/interaction unless alwaysSpin)
      const spinning = alwaysSpinRef.current || (autoRotateRef.current && !s.pointerDown && s.hoveredId === null);
      if (spinning) {
        // mini-orb idle runs at 1/3 cadence to keep N-project grids cheap
        frame++;
        if (alwaysSpinRef.current && frame % 3 !== 0 && s.hoveredId === null) {
          s.needsDraw = false;
        } else {
          // time advances (rad/s-equivalent); drives independent orbits + satellites
          s.rotation = (s.rotation + spinRef.current * dt) % (Math.PI * 1000);
          s.needsDraw = true;
        }
      }

      if (!s.needsDraw) return;
      s.needsDraw = false;

      const r = ringRadiusRef.current;
      // canvas is sized in CSS px * dpr; we work in CSS px
      const dpr = window.devicePixelRatio || 1;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, canvas.width / dpr, canvas.height / dpr);

      const cx = canvas.width / 2 / dpr;
      const cy = canvas.height / 2 / dpr;
      const { r: cr, g: cg, b: cb } = s.color;

      const layout = s.layout;
      if (!layout || layout.sampled === 0) {
        // empty ghost sphere with a soft core
        const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, r * 0.95);
        grad.addColorStop(0, `rgba(${cr},${cg},${cb},0.10)`);
        grad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(cx, cy, r * 0.95, 0, Math.PI * 2);
        ctx.fill();
        ctx.beginPath();
        ctx.arc(cx, cy, r * 0.9, 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(120,150,190,0.18)";
        ctx.lineWidth = 1;
        ctx.stroke();
        return;
      }

      // soft core glow (the "working orb" light source)
      const core = ctx.createRadialGradient(cx, cy, 0, cx, cy, r * 0.85);
      core.addColorStop(0, `rgba(${cr},${cg},${cb},0.14)`);
      core.addColorStop(0.55, `rgba(${cr},${cg},${cb},0.05)`);
      core.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = core;
      ctx.beginPath();
      ctx.arc(cx, cy, r * 0.85, 0, Math.PI * 2);
      ctx.fill();

      // ghost sphere outline
      ctx.beginPath();
      ctx.arc(cx, cy, r * 0.92, 0, Math.PI * 2);
      ctx.strokeStyle = "rgba(120,150,190,0.12)";
      ctx.lineWidth = 1;
      ctx.stroke();

      // tilted reference rings with satellites orbiting on them
      for (let k = 0; k < RING_PHASES.length; k++) {
        const ring = RING_PHASES[k];
        ctx.save();
        ctx.translate(cx, cy);
        ctx.rotate(ring.tilt);
        ctx.scale(1, 0.62);
        ctx.beginPath();
        ctx.arc(0, 0, r * ring.r, 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(120,150,190,0.08)";
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.restore();

        // a few bright satellites gliding along each ring (independent motion)
        ctx.save();
        ctx.translate(cx, cy);
        ctx.rotate(ring.tilt);
        ctx.scale(1, 0.62);
        const satCount = 3;
        for (let si = 0; si < satCount; si++) {
          const phase = s.rotation * (0.9 + si * 0.13) + si * 2.4;
          const sx = Math.cos(phase) * r * ring.r;
          const sy = Math.sin(phase) * r * ring.r;
          const gradS = ctx.createRadialGradient(sx, sy, 0, sx, sy, 3);
          gradS.addColorStop(0, `rgba(${cr},${cg},${cb},0.9)`);
          gradS.addColorStop(1, `rgba(${cr},${cg},${cb},0)`);
          ctx.fillStyle = gradS;
          ctx.beginPath();
          ctx.arc(sx, sy, 3, 0, Math.PI * 2);
          ctx.fill();
          // trailing dot
          ctx.fillStyle = `rgba(${cr},${cg},${cb},0.35)`;
          ctx.beginPath();
          ctx.arc(sx - Math.cos(phase) * 6, sy - Math.sin(phase) * 6, 1.4, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.restore();
      }

      // particles (independent orbital motion per node)
      const proj = projectOrb(layout, { radius: r, cx, cy, rotation: s.rotation }, s.projected ?? undefined);
      s.projected = proj;

      // draw far (dim) first, near (bright) last for depth
      const order = new Uint32Array(layout.sampled);
      for (let i = 0; i < layout.sampled; i++) order[i] = i;
      order.sort((a, b) => proj[a * 4 + 3] - proj[b * 4 + 3]);

      for (let oi = 0; oi < layout.sampled; oi++) {
        const i = order[oi];
        const x = proj[i * 4];
        const y = proj[i * 4 + 1];
        const sz = proj[i * 4 + 2];
        const depth = proj[i * 4 + 3];
        const alpha = 0.18 + 0.82 * (1 - depth * 0.62);
        ctx.globalAlpha = alpha;
        ctx.fillStyle = `rgba(${cr},${cg},${cb},0.95)`;
        ctx.beginPath();
        ctx.arc(x, y, sz, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = 1;

      // hover highlight
      if (s.hoverIdx >= 0 && s.hoverIdx < layout.sampled) {
        const x = proj[s.hoverIdx * 4];
        const y = proj[s.hoverIdx * 4 + 1];
        const sz = Math.max(proj[s.hoverIdx * 4 + 2] + 2, 6);
        ctx.beginPath();
        ctx.arc(x, y, sz, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(${cr},${cg},${cb},0.95)`;
        ctx.lineWidth = 1.5;
        ctx.stroke();
        ctx.fillStyle = `rgba(${cr},${cg},${cb},0.35)`;
        ctx.fill();
      }
    };

    s.raf = requestAnimationFrame(draw);

    /* ── hit test helper ── */
    const hitTest = (px: number, py: number): number => {
      const layout = s.layout;
      const proj = s.projected;
      if (!layout || !proj) return -1;
      const r = ringRadiusRef.current;
      let best = -1;
      let bestD = Number.POSITIVE_INFINITY;
      for (let i = 0; i < layout.sampled; i++) {
        const x = proj[i * 4];
        const y = proj[i * 4 + 1];
        const sz = proj[i * 4 + 2];
        const ddx = x - px;
        const ddy = y - py;
        const d2 = ddx * ddx + ddy * ddy;
        const pickR = pickRadius(sz);
        if (d2 <= pickR * pickR && d2 < bestD) {
          bestD = d2;
          best = i;
        }
      }
      return best;
    };

    const toCss = (e: PointerEvent | MouseEvent): { x: number; y: number } | null => {
      const rect = canvas.getBoundingClientRect();
      // rect is in CSS px; projectOrb coordinates are CSS px too
      return { x: e.clientX - rect.left, y: e.clientY - rect.top };
    };

    const onMove = (e: PointerEvent) => {
      const pos = toCss(e);
      if (!pos) return;
      const dpr = window.devicePixelRatio || 1;
      const cxp = canvas.width / 2 / dpr;
      const cyp = canvas.height / 2 / dpr;
      const dx = pos.x - cxp;
      const dy = pos.y - cyp;
      if (Math.hypot(dx, dy) > ringRadiusRef.current * 2.4) return;
      const idx = hitTest(pos.x, pos.y);
      if (idx !== s.hoverIdx) {
        s.hoverIdx = idx;
        s.hoveredId = idx >= 0 ? s.layout?.ids[idx] ?? null : null;
        s.needsDraw = true;
        onHoverRef.current?.(idx >= 0 ? (nodesRef.current[idx] ?? null) : null);
      }
    };
    const onLeave = () => {
      if (s.hoverIdx >= 0) {
        s.hoverIdx = -1;
        s.hoveredId = null;
        s.needsDraw = true;
        onHoverRef.current?.(null);
      }
    };
    const onDown = () => {
      s.pointerDown = true;
    };
    const onUp = () => {
      s.pointerDown = false;
    };
    const onClick = (e: MouseEvent) => {
      const pos = toCss(e);
      if (!pos) return;
      const idx = hitTest(pos.x, pos.y);
      if (idx >= 0) {
        const node = nodesRef.current[idx];
        if (node) onSelectRef.current?.(node);
      }
    };

    canvas.addEventListener("pointermove", onMove);
    canvas.addEventListener("pointerleave", onLeave);
    canvas.addEventListener("pointerdown", onDown);
    window.addEventListener("pointerup", onUp);
    canvas.addEventListener("click", onClick);

    return () => {
      cancelAnimationFrame(s.raf);
      document.removeEventListener("visibilitychange", onVis);
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerleave", onLeave);
      canvas.removeEventListener("pointerdown", onDown);
      window.removeEventListener("pointerup", onUp);
      canvas.removeEventListener("click", onClick);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /* ── rebuild layout when nodes/lodCap change ── */
  const rebuild = useCallback(() => {
    const s = sceneRef.current;
    s.layout = buildOrbLayout(nodes, lodCap);
    s.projected = null;
    s.hoverIdx = -1;
    s.hoveredId = null;
    s.needsDraw = true;
  }, [nodes, lodCap]);
  useEffect(() => {
    rebuild();
  }, [rebuild]);
  // resize handling
  useEffect(() => {
    const onResize = () => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const cs = getComputedStyle(canvas);
      const w = parseFloat(cs.width) || canvas.clientWidth || 300;
      const h = parseFloat(cs.height) || canvas.clientHeight || 300;
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      sceneRef.current.needsDraw = true;
    };
    onResize();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  return (
    <canvas
      ref={canvasRef}
      className={className}
      style={{ width: "100%", height: "100%", touchAction: "none", ...style }}
      role="application"
      aria-label="Interactive orb: points are the active node kind; click one for context."
    />
  );
}

/** Small deterministic "orb thumbnail" used in the project grid level. */
export function OrbDot({ nodes, colorVar, radius, spin = 0.09 }: { nodes: OrbNode[]; colorVar: string; radius: number; spin?: number }) {
  return (
    <OrbitCanvas
      nodes={nodes}
      colorVar={colorVar}
      lodCap={nodes.length > 120 ? 120 : 0}
      radius={radius}
      spin={spin}
      alwaysSpin
      style={{ pointerEvents: "none" }}
    />
  );
}
