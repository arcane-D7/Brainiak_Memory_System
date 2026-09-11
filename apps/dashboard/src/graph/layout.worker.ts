/**
 * Code Galaxy — 3D layout worker.
 *
 * Builds a DETERMINISTIC O(N+E) 3D layout — no iterative simulation:
 *   1. Files are grouped by their top-level directory (after the workspace
 *      root is stripped) and each group becomes a galaxy cluster.
 *   2. Clusters are placed on a golden-angle sphere (even coverage).
 *   3. Within a cluster, files take hashed sphere positions; symbols get a
 *      diffuse inner halo; memory nodes float at the core.
 *   4. Edge endpoints are transferred as flat typed arrays.
 *
 * The layout runs once per graph (~100ms for 50k nodes) inside this worker;
 * the main thread never computes positions and never runs physics.
 */

/// <reference lib="webworker" />

export interface LayoutRequest {
  type: "layout";
  /** node ids, index = array position */
  ids: string[];
  /** file/symbol/memory kind per node */
  kinds: string[];
  /** file path (backend) or label per node — used to group files by top folder */
  paths: string[];
  /** [sourceIdx, targetIdx] pairs */
  edgePairs: Array<[number, number]>;
}

export interface LayoutResponse {
  type: "layout-done";
  /** xyz triplets, 3 floats per node */
  positions: Float32Array;
  /** edge endpoint indices, 2 per edge */
  edges: Uint32Array;
  /** node index → cluster index (0xFFFFFFFF = not a file node) */
  nodeCluster: Uint32Array;
  /** wall-clock ms spent building the layout */
  simMs: number;
  /** all clusters (name + file count) for the filter UI */
  clusters: Array<{ name: string; count: number }>;
}

function hashCode(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) / 4294967295;
}

self.onmessage = (ev: MessageEvent<LayoutRequest>) => {
  const msg = ev.data;
  if (msg.type !== "layout") return;

  const { ids, kinds, paths, edgePairs } = msg;
  const n = ids.length;
  const t0 = performance.now();

  if (n === 0) {
    const done: LayoutResponse = {
      type: "layout-done",
      positions: new Float32Array(0),
      edges: new Uint32Array(0),
      nodeCluster: new Uint32Array(0),
      simMs: 0,
      clusters: [],
    };
    self.postMessage(done);
    return;
  }

  // ── 1. group files by top-level folder (strip common root first) ──
  const filePaths = paths.map((p, i) => (kinds[i] === "file" ? p.replace(/\\/g, "/") : ""));
  let prefixLen = Number.POSITIVE_INFINITY;
  let first: string | null = null;
  for (const p of filePaths) {
    if (!p) continue;
    if (first === null) {
      first = p;
      continue;
    }
    let i = 0;
    while (i < first.length && i < p.length && first[i] === p[i]) i++;
    const cut = first.lastIndexOf("/", i) + 1;
    if (cut < prefixLen) prefixLen = cut;
  }
  if (!Number.isFinite(prefixLen)) prefixLen = 0;

  const valid = edgePairs.filter(([s, t]) => s < n && t < n);

  const topOf = (p: string): string => {
    const rel = p.slice(prefixLen).replace(/^\/+/, "");
    const i = rel.indexOf("/");
    return i > 0 ? rel.slice(0, i) : rel || "(loose)";
  };

  const clusters = new Map<string, number[]>();
  const memNodes: number[] = [];
  const symNodes: number[] = [];
  for (let i = 0; i < n; i++) {
    if (kinds[i] === "file" && filePaths[i]) {
      const top = topOf(filePaths[i]);
      const arr = clusters.get(top);
      if (arr) arr.push(i);
      else clusters.set(top, [i]);
    } else if (kinds[i] === "symbol") {
      symNodes.push(i);
    } else {
      memNodes.push(i);
    }
  }

  // ── 2. clusters on a golden-angle sphere ──
  const clusterNames = [...clusters.keys()].sort(
    (a, b) => clusters.get(b)!.length - clusters.get(a)!.length,
  );
  const GOLDEN = Math.PI * (3 - Math.sqrt(5));
  const R_CLUSTER = 430;
  const positions = new Float32Array(n * 3);
  const clusterSummary: Array<{ name: string; count: number }> = [];
  // node → cluster index; 0xFFFFFFFF marks non-file nodes
  const nodeCluster = new Uint32Array(n).fill(0xffffffff);

  clusterNames.forEach((name, ci) => {
    const members = clusters.get(name)!;
    const y = 1 - (2 * (ci + 0.5)) / clusterNames.length;
    const rad = Math.sqrt(Math.max(1 - y * y, 0));
    const theta = GOLDEN * ci;
    const cx = Math.cos(theta) * rad * R_CLUSTER;
    const cy = y * R_CLUSTER;
    const cz = Math.sin(theta) * rad * R_CLUSTER;

    // cluster radius grows with cbrt of member count (volume-ish)
    const cr = 55 + Math.cbrt(members.length) * 42;

    members.forEach((nodeIdx) => {
      nodeCluster[nodeIdx] = ci;
      const a = hashCode(ids[nodeIdx]) * Math.PI * 2;
      const b = Math.acos(2 * hashCode(ids[nodeIdx] + ":b") - 1);
      const rr = cr * Math.cbrt(hashCode(ids[nodeIdx] + ":r"));
      positions[nodeIdx * 3] = cx + rr * Math.sin(b) * Math.cos(a);
      positions[nodeIdx * 3 + 1] = cy + rr * Math.sin(b) * Math.sin(a);
      positions[nodeIdx * 3 + 2] = cz + rr * Math.cos(b);
    });
    clusterSummary.push({ name, count: members.length });
  });

  // ── 3. symbols orbit their file (via symbol→file edges); memory → core ──
  // build file index → cluster position lookup
  const fileOwner = new Map<number, number>(); // symbolIdx → fileIdx
  for (const [s, t] of valid) {
    if (kinds[s] === "symbol" && kinds[t] === "file" && !fileOwner.has(s)) fileOwner.set(s, t);
    else if (kinds[t] === "symbol" && kinds[s] === "file" && !fileOwner.has(t)) fileOwner.set(t, s);
  }
  const placed = new Float32Array(positions); // copy for reference lookups
  let orphans = 0;
  for (const sym of symNodes) {
    const file = fileOwner.get(sym);
    if (file !== undefined) {
      // tight orbit around the file: 6-18 units
      const a = hashCode(ids[sym]) * Math.PI * 2;
      const b = Math.acos(2 * hashCode(ids[sym] + ":b") - 1);
      const rr = 6 + 14 * hashCode(ids[sym] + ":r");
      positions[sym * 3] = placed[file * 3] + rr * Math.sin(b) * Math.cos(a);
      positions[sym * 3 + 1] = placed[file * 3 + 1] + rr * Math.sin(b) * Math.sin(a);
      positions[sym * 3 + 2] = placed[file * 3 + 2] + rr * Math.cos(b);
    } else {
      // orphan symbol: diffuse halo OUTSIDE the cluster sphere
      orphans++;
      const a = hashCode(ids[sym]) * Math.PI * 2;
      const b = Math.acos(2 * hashCode(ids[sym] + ":b") - 1);
      const rr = 520 + 380 * hashCode(ids[sym] + ":r");
      positions[sym * 3] = rr * Math.sin(b) * Math.cos(a);
      positions[sym * 3 + 1] = rr * Math.sin(b) * Math.sin(a);
      positions[sym * 3 + 2] = rr * Math.cos(b);
    }
  }
  memNodes.forEach((nodeIdx) => {
    const a = hashCode(ids[nodeIdx]) * Math.PI * 2;
    const rr = 40 + 60 * hashCode(ids[nodeIdx] + ":r");
    positions[nodeIdx * 3] = rr * Math.cos(a);
    positions[nodeIdx * 3 + 1] = rr * Math.sin(a);
    positions[nodeIdx * 3 + 2] = (hashCode(ids[nodeIdx] + ":z") - 0.5) * 120;
  });

  // ── 4. edges ──
  const edges = new Uint32Array(valid.length * 2);
  for (let i = 0; i < valid.length; i++) {
    edges[i * 2] = valid[i][0];
    edges[i * 2 + 1] = valid[i][1];
  }

  const done: LayoutResponse = {
    type: "layout-done",
    positions,
    edges,
    nodeCluster,
    simMs: Math.round(performance.now() - t0),
    clusters: clusterSummary,
  };
  self.postMessage(done, { transfer: [positions.buffer, edges.buffer, nodeCluster.buffer] });
};
