/**
 * Deterministic orb layout with INDEPENDENT orbital motion (O91-001 v2).
 *
 * Each node gets its own orbital parameters derived from a stable hash of
 * its id: orbit radius, inclination, phase, angular speed, and vertical
 * bob. Nodes therefore move on their own tilted orbits — not as a rigid
 * body — so neighbors change over time and every node visibly has a
 * "life of its own" (the HorizonX working-orb feel).
 *
 * Pure functions only; the engine calls `projectOrb` every rendered frame
 * with an advancing `time`, and every node's phase advances by its own
 * speed. Determinism contract: same node id + same time → same position.
 * Layout is stable across reloads and mode switches (no teleports).
 */

export type Band = 0 | 1 | 2;

/** FNV-1a 32-bit → [0,1) stable string hash. */
export function hash01(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) / 4294967296;
}

/** Base point size (px at 100px radius) per band. */
const BAND_SIZE: readonly [number, number, number] = [1.6, 1.3, 2.0];

export interface OrbitalParams {
  /** orbit radius on the unit sphere (0.74..1.06) — inner to outer shells */
  r: number;
  /** inclination of the node's own orbit, rad */
  inc: number;
  /** phase angle, rad [0, 2π) — advances with the node's own speed */
  phase: number;
  /** angular speed, rad/s (individual; spread keeps neighbors from locking) */
  speed: number;
  /** vertical bob — small sinusoidal drift, rad */
  bobAmp: number;
  bobFreq: number;
  /** base size (px at 100px radius) */
  size: number;
  band: Band;
}

export interface OrbLayout {
  /** total nodes in the mode (before LOD) */
  count: number;
  /** rendered node count (after deterministic sampling) */
  sampled: number;
  /** 1 when no LOD sampling happened */
  stride: number;
  /** node ids, index-aligned with the params below (sample order) */
  ids: string[];
  /** orbital params per node */
  pos: OrbitalParams[];
}

/**
 * Build the layout. `nodes` is the active-mode list (already one kind only).
 * When `cap > 0` and nodes exceed it, a deterministic uniformly-spread
 * sample is rendered and the true count is kept on `count`.
 */
export function buildOrbLayout(nodes: readonly { id: string }[], cap: number): OrbLayout {
  const total = nodes.length;
  const stride = cap > 0 && total > cap ? total / cap : 1;

  const sampledCount =
    stride <= 1 ? total : Math.floor(total / stride) + (total % stride >= stride / 2 ? 1 : 0);

  const pos: OrbitalParams[] = new Array(sampledCount);
  const ids: string[] = new Array(sampledCount);

  let vi = 0;
  for (let i = 0; i < total; i += stride <= 1 ? 1 : stride | 0) {
    const node = nodes[i];
    if (!node) break;
    const id = node.id;

    // stable band assignment from the id hash
    const b = (hash01(id + ":band") * BAND_SIZE.length) | 0;

    // individual orbit radius: spread across shells
    const r = 0.74 + hash01(id + ":r") * 0.32;
    // inclination: broad spread so orbits cross and overlap
    const inc = (hash01(id + ":inc") * Math.PI - Math.PI / 2) * 0.55;
    const phase = hash01(id + ":phase") * Math.PI * 2;
    // angular speed: mean ~0.16 rad/s with wide individual spread so
    // nodes visibly overtake each other (no rigid-body lockstep)
    const speed = 0.05 + hash01(id + ":speed") * 0.3;
    const bobAmp = 0.02 + hash01(id + ":bobAmp") * 0.06;
    const bobFreq = 0.4 + hash01(id + ":bobFreq") * 1.2;

    const jitter = 0.7 + 0.6 * hash01(id + ":sz");
    const size = (BAND_SIZE[Math.min(b, BAND_SIZE.length - 1)] ?? BAND_SIZE[0]) * jitter;

    pos[vi] = { r, inc, phase, speed, bobAmp, bobFreq, size, band: b as Band };
    ids[vi++] = id;
  }

  if (vi < sampledCount) {
    ids.length = vi;
    pos.length = vi;
  }

  return { count: total, sampled: vi, stride, ids, pos };
}

export interface ProjectParams {
  /** radius of the orb in px */
  radius: number;
  cx: number;
  cy: number;
  /** elapsed time in seconds — advances every node's phase by its own speed */
  rotation: number;
  /** fixed camera tilt, rad (default ~0.32 ≈ 18°) */
  tilt?: number;
  /** depth-based zoom out in px (distant points shrink slightly) */
  depthScale?: number;
}

export interface ProjectedPoint {
  x: number;
  y: number;
  size: number;
  depth: number; // 0 (near)..1 (far) — drives dimming
  band: Band;
}

/**
 * Project the layout to 2D for the current frame using INDEPENDENT
 * orbital motion: every node's phase advances by its OWN speed, and each
 * node's inclination/radius define its own tilted orbit. Returns a
 * reusable Float32Array of [x, y, size, depth] per node. Allocates on
 * first call for the given sample count; pass `out` to reuse.
 */
export function projectOrb(
  layout: OrbLayout,
  p: ProjectParams,
  out?: Float32Array,
): Float32Array {
  const n = layout.sampled;
  const arr = out && out.length >= n * 4 ? out : new Float32Array(n * 4);
  const tilt = p.tilt ?? 0.32;
  const cosT = Math.cos(tilt);
  const sinT = Math.sin(tilt);
  const scale = p.radius;
  const depthScale = p.depthScale ?? 0.14;
  const t = p.rotation;

  for (let i = 0; i < n; i++) {
    const o = layout.pos[i];

    // individual orbital motion: own phase advances by own speed
    const phase = o.phase + t * o.speed;
    const bob = Math.sin(t * o.bobFreq + o.phase * 3) * o.bobAmp;

    // position on the node's own tilted orbit (y = up)
    const x0 = o.r * Math.cos(phase);
    const y0 = o.r * Math.sin(phase) * Math.sin(o.inc) + bob;
    const z0 = o.r * Math.sin(phase) * Math.cos(o.inc);

    // camera tilt around X (look down slightly)
    const yp = y0 * cosT - z0 * sinT;
    const xp = x0;
    const zp = y0 * sinT + z0 * cosT;

    // depth in screen space: 0.42..1.1 gives a nice lazy perspective
    const depth = 0.42 + (zp + 1) * 0.32;
    const sz = o.size * (p.radius / 100) / (1 + depth * depthScale);

    arr[i * 4] = p.cx + xp * scale;
    arr[i * 4 + 1] = p.cy - yp * scale;
    arr[i * 4 + 2] = sz;
    arr[i * 4 + 3] = depth;
  }
  return arr;
}

/** Radius of the hit-test pickup for a projected point. */
export function pickRadius(size: number): number {
  return Math.max(4, size + 5);
}
