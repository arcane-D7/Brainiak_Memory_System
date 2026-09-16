/**
 * Deterministic orb layout (O91-001).
 *
 * Same node id → same position, every time, across reloads and mode
 * switches: nodes never "teleport". Pure functions only; the engine calls
 * `projectOrb` once per rendered frame.
 *
 * Geometry: nodes live on a unit sphere split into 3 tilted latitude bands
 * (the HorizonX "tilted orbital rings" feel). A global azimuth rotation
 * plus a fixed camera tilt turns the bands into visible ellipses.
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

/** Latitude (rad) per band; jitter keeps points from stacking on a line. */
const BAND_LAT: readonly [number, number][] = [
  [-0.3, 0.05],
  [0.05, 0.04],
  [0.36, 0.06],
];

/** Sphere radius scale per band (outer, middle, inner-ish depth). */
const BAND_R: readonly [number, number, number] = [0.92, 0.8, 1.0];

/** Base point size (px at 100px radius) per band. */
const BAND_SIZE: readonly [number, number, number] = [1.6, 1.3, 2.0];

export interface OrbLayout {
  /** total nodes in the mode (before LOD) */
  count: number;
  /** rendered node count (after deterministic sampling) */
  sampled: number;
  /** 1 when no LOD sampling happened */
  stride: number;
  /** node ids, index-aligned with the typed arrays below (sample order) */
  ids: string[];
  /** 3D unit-sphere position per node */
  xs: Float32Array;
  ys: Float32Array;
  zs: Float32Array;
  /** pixel size at radius `1` — already weighted by band + hash jitter */
  sizes: Float32Array;
  /** band index per node (for the ring legend + dimming) */
  band: Uint8Array;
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

  const xs = new Float32Array(sampledCount);
  const ys = new Float32Array(sampledCount);
  const zs = new Float32Array(sampledCount);
  const sizes = new Float32Array(sampledCount);
  const band = new Uint8Array(sampledCount);
  const ids: string[] = new Array(sampledCount);

  let vi = 0;
  for (let i = 0; i < total; i += stride <= 1 ? 1 : stride | 0) {
    const node = nodes[i];
    if (!node) break;
    const id = node.id;

    // stable band assignment from the id hash
    const b = (hash01(id + ":band") * BAND_LAT.length) | 0;
    const latRange = BAND_LAT[Math.min(b, BAND_LAT.length - 1)] ?? BAND_LAT[0];
    const lat = latRange[0] + (hash01(id + ":lat") * 2 - 1) * latRange[1];
    const lon = hash01(id + ":lon") * Math.PI * 2;

    const r = BAND_R[Math.min(b, BAND_R.length - 1)] ?? BAND_R[0];
    // spherical → cartesian (y = up)
    const cr = Math.cos(lat);
    xs[vi] = r * cr * Math.cos(lon);
    ys[vi] = r * Math.sin(lat);
    zs[vi] = r * cr * Math.sin(lon);

    const jitter = 0.7 + 0.6 * hash01(id + ":sz");
    sizes[vi] = (BAND_SIZE[Math.min(b, BAND_SIZE.length - 1)] ?? BAND_SIZE[0]) * jitter;
    band[vi] = b;
    ids[vi++] = id;
  }

  if (vi < sampledCount) {
    // shrink arrays if the stride math overshot
    xs.set(xs.subarray(0, vi));
    ys.set(ys.subarray(0, vi));
    zs.set(zs.subarray(0, vi));
    sizes.set(sizes.subarray(0, vi));
    band.set(band.subarray(0, vi));
    ids.length = vi;
  }

  return { count: total, sampled: vi, stride, ids, xs, ys, zs, sizes, band };
}

export interface ProjectParams {
  /** radius of the orb in px */
  radius: number;
  cx: number;
  cy: number;
  /** global azimuth rotation, rad */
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
 * Project the layout to 2D for the current frame. Returns a reusable
 * Float32Array of [x, y, size, depth] per node. Allocates on first call
 * for the given sample count; pass `out` to reuse.
 */
export function projectOrb(
  layout: OrbLayout,
  p: ProjectParams,
  out?: Float32Array,
): Float32Array {
  const n = layout.sampled;
  const arr = out && out.length >= n * 4 ? out : new Float32Array(n * 4);
  const tilt = p.tilt ?? 0.32;
  const cosA = Math.cos(p.rotation);
  const sinA = Math.sin(p.rotation);
  const cosT = Math.cos(tilt);
  const sinT = Math.sin(tilt);
  const scale = p.radius;
  const depthScale = p.depthScale ?? 0.14;

  for (let i = 0; i < n; i++) {
    const x0 = layout.xs[i];
    const y0 = layout.ys[i];
    const z0 = layout.zs[i];

    // azimuth rotation around Y
    const xw = x0 * cosA + z0 * sinA;
    const zw = -x0 * sinA + z0 * cosA;
    const yw = y0;

    // camera tilt around X (look down slightly)
    const yp = yw * cosT - zw * sinT;
    const xp = xw;
    const zp = yw * sinT + zw * cosT;

    // depth in screen space: 0.42..1.1 gives a nice lazy perspective
    const depth = 0.42 + (zp + 1) * 0.32;
    const sz = layout.sizes[i] * (p.radius / 100) / (1 + depth * depthScale);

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
