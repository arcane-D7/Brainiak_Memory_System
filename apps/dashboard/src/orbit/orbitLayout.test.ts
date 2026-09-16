/**
 * orbitLayout tests (O91-001) — determinism, bounds, LOD sampling.
 */
import { describe, expect, it } from "vitest";
import { buildOrbLayout, hash01, pickRadius, projectOrb } from "./orbitLayout";

function nodes(n: number): Array<{ id: string }> {
  return Array.from({ length: n }, (_, i) => ({ id: `node-${i}` }));
}

describe("hash01", () => {
  it("is stable and in [0,1)", () => {
    const a = hash01("alpha");
    const b = hash01("alpha");
    expect(a).toBe(b);
    expect(a).toBeGreaterThanOrEqual(0);
    expect(a).toBeLessThan(1);
  });
  it("differs for different inputs", () => {
    const vals = new Set(["a", "b", "c", "d", "e"].map((s) => hash01(s)));
    expect(vals.size).toBe(5);
  });
});

describe("buildOrbLayout", () => {
  it("keeps everything under cap", () => {
    const l = buildOrbLayout(nodes(10), 0);
    expect(l.sampled).toBe(10);
    expect(l.count).toBe(10);
    expect(l.stride).toBe(1);
  });

  it("samples deterministically over cap with stable ids", () => {
    const l1 = buildOrbLayout(nodes(5000), 1000);
    const l2 = buildOrbLayout(nodes(5000), 1000);
    expect(l1.sampled).toBeLessThanOrEqual(1000);
    expect(l1.sampled).toBeGreaterThan(0);
    expect(l1.ids).toEqual(l2.ids);
    expect(l1.count).toBe(5000);
  });

  it("keeps positions on the unit sphere (bounds)", () => {
    const l = buildOrbLayout(nodes(200), 0);
    for (let i = 0; i < l.sampled; i++) {
      const mag = Math.hypot(l.xs[i], l.ys[i], l.zs[i]);
      expect(mag).toBeGreaterThan(0.5);
      expect(mag).toBeLessThanOrEqual(1.05);
    }
  });

  it("assigns finite band indices", () => {
    const l = buildOrbLayout(nodes(50), 0);
    for (let i = 0; i < l.sampled; i++) {
      expect(l.band[i]).toBeLessThan(3);
    }
  });
});

describe("projectOrb", () => {
  it("produces finite 2D positions inside the orb", () => {
    const l = buildOrbLayout(nodes(120), 0);
    const out = projectOrb(l, { radius: 200, cx: 500, cy: 400, rotation: 1.1 });
    for (let i = 0; i < l.sampled; i++) {
      const x = out[i * 4];
      const y = out[i * 4 + 1];
      expect(Number.isFinite(x)).toBe(true);
      expect(Number.isFinite(y)).toBe(true);
      expect(Math.hypot(x - 500, y - 400)).toBeLessThanOrEqual(260);
    }
  });

  it("reuses the output buffer when provided", () => {
    const l = buildOrbLayout(nodes(30), 0);
    const buf = new Float32Array(30 * 4);
    const out = projectOrb(l, { radius: 120, cx: 0, cy: 0, rotation: 0 }, buf);
    expect(out).toBe(buf);
  });

  it("rotates deterministically", () => {
    const l = buildOrbLayout(nodes(40), 0);
    const a = projectOrb(l, { radius: 100, cx: 0, cy: 0, rotation: 0.5 });
    const b = projectOrb(l, { radius: 100, cx: 0, cy: 0, rotation: 0.5 });
    expect(Array.from(a)).toEqual(Array.from(b));
  });
});

describe("pickRadius", () => {
  it("has a minimum actionable target", () => {
    // pickRadius(min) = max(4, min+5) = 6
    expect(pickRadius(1)).toBe(6);
    expect(pickRadius(12)).toBe(17);
  });
});
