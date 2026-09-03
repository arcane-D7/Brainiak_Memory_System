/**
 * Code Map — hierarchical aggregation of the workspace graph.
 *
 * Powers two lightweight visualizations (zero physics, zero animation loops):
 *   A. Squarified treemap — rectangles sized by symbol count, click to drill.
 *   B. Folder tree — virtualized rows with connectivity sparklines.
 *
 * Everything derives from indexes built ONCE per raw graph via O(N+E) passes
 * (WeakMap-memoized on the edges array). Every subsequent query is a Map
 * lookup — no O(N×E) anywhere.
 */
import type { G3Edge, G3Node } from "./GraphTypes";

/* ── Indexes ── */

export interface CodeIndex {
  byId: Map<string, G3Node>;
  /** file id → symbol node ids attached to it */
  symbolsOfFile: Map<string, string[]>;
  /** file id → folder path */
  folderOf: Map<string, string>;
  /** folder path → direct files + direct subdirs */
  folders: Map<string, { files: string[]; subdirs: Set<string> }>;
  /** folder path → total descendants (files + dirs, memoized) */
  descendants: Map<string, number>;
  /** top folder path → count of external file↔file links touching it */
  extLinks: Map<string, number>;
  /** top folder path → symbol count (for sparklines) */
  symbolsByFolder: Map<string, number>;
  memoryByKind: Map<string, number>;
  nodeCount: number;
  edgeCount: number;
}

const indexCache = new WeakMap<object, CodeIndex>();

function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i > 0 ? path.slice(0, i) : "(root)";
}

function baseName(path: string): string {
  const i = path.lastIndexOf("/");
  return i >= 0 ? path.slice(i + 1) : path;
}

function topFolder(path: string): string {
  const parts = path.split("/");
  return parts.length > 1 ? parts[0] : "(root)";
}

/** Build (or fetch cached) O(N+E) indexes for the raw graph. */
export function getCodeIndex(nodes: G3Node[], edges: G3Edge[]): CodeIndex {
  const cached = indexCache.get(edges);
  if (cached) return cached;

  const byId = new Map<string, G3Node>();
  for (const n of nodes) byId.set(n.id, n);

  const symbolsOfFile = new Map<string, string[]>();
  const folderOf = new Map<string, string>();
  const folders = new Map<string, { files: string[]; subdirs: Set<string> }>();
  const extLinks = new Map<string, number>();
  const symbolsByFolder = new Map<string, number>();
  const memoryByKind = new Map<string, number>();
  const ensureFolder = (p: string) => {
    if (!folders.has(p)) folders.set(p, { files: [], subdirs: new Set() });
  };

  for (const n of nodes) {
    if (MEMORY_KINDS.has(n.node_type)) {
      memoryByKind.set(n.node_type, (memoryByKind.get(n.node_type) ?? 0) + 1);
      continue;
    }
    if (n.node_type === "file" && n.file_path) {
      const dir = dirOf(n.file_path);
      folderOf.set(n.id, dir);
      ensureFolder(dir);
      folders.get(dir)!.files.push(n.id);
    }
  }

  for (const e of edges) {
    const sFile = folderOf.has(e.source_id);
    const tFile = folderOf.has(e.target_id);
    // file → symbol/memory association
    if (sFile && !tFile) {
      if (!symbolsOfFile.has(e.source_id)) symbolsOfFile.set(e.source_id, []);
      symbolsOfFile.get(e.source_id)!.push(e.target_id);
    } else if (tFile && !sFile) {
      if (!symbolsOfFile.has(e.target_id)) symbolsOfFile.set(e.target_id, []);
      symbolsOfFile.get(e.target_id)!.push(e.source_id);
    }
    // file ↔ file across folders → external-link sparkline count
    if (sFile && tFile) {
      const sd = folderOf.get(e.source_id)!;
      const td = folderOf.get(e.target_id)!;
      if (sd !== td) {
        extLinks.set(sd, (extLinks.get(sd) ?? 0) + 1);
        extLinks.set(td, (extLinks.get(td) ?? 0) + 1);
      }
    }
  }

  // register subdirs up the tree + per-folder symbol totals
  for (const [dir, entry] of folders) {
    let cur = dir;
    while (cur !== "(root)") {
      const parent = dirOf(cur);
      ensureFolder(parent);
      folders.get(parent)!.subdirs.add(cur);
      cur = parent;
    }
    const top = topFolder(dir);
    symbolsByFolder.set(top, (symbolsByFolder.get(top) ?? 0) + entry.files.length);
  }

  const index: CodeIndex = {
    byId,
    symbolsOfFile,
    folderOf,
    folders,
    extLinks,
    symbolsByFolder,
    memoryByKind,
    descendants: new Map(),
    nodeCount: nodes.length,
    edgeCount: edges.length,
  };
  indexCache.set(edges, index);
  return index;
}

const MEMORY_KINDS = new Set(["episode", "event", "fact", "workspace"]);

function countDescendants(dir: string, index: CodeIndex, stack: Set<string> = new Set()): number {
  const memo = index.descendants.get(dir);
  if (memo !== undefined) return memo;
  const sub = index.folders.get(dir);
  if (!sub) return 0;
  stack.add(dir);
  let total = sub.files.length;
  for (const d of sub.subdirs) {
    if (!stack.has(d)) total += countDescendants(d, index, stack);
  }
  stack.delete(dir);
  index.descendants.set(dir, total);
  return total;
}

/* ── Folder children query (used by treemap + tree) ── */

export interface FolderEntry {
  kind: "folder" | "file";
  id: string;
  label: string;
  path: string;
  /** folders: descendant files+dirs; files: attached symbols */
  weight: number;
  /** direct children only (for tree depth display) */
  childCount: number;
}

/**
 * Direct children of a folder (or of "(root)"). Files beyond FILE_LIMIT are
 * collapsed into alphabetical letter buckets, keeping every view light.
 */
export function folderChildren(
  folderPath: string,
  index: CodeIndex,
): FolderEntry[] {
  const isRoot = folderPath === "(root)";
  const sub = index.folders.get(folderPath) ?? { files: [], subdirs: new Set<string>() };
  const out: FolderEntry[] = [];

  if (!isRoot) {
    // parent traversal is handled by the breadcrumb, not a node
  }

  for (const dir of sub.subdirs) {
    out.push({
      kind: "folder",
      id: `dir:${dir}`,
      label: baseName(dir),
      path: dir,
      weight: countDescendants(dir, index),
      childCount: (index.folders.get(dir)?.files.length ?? 0) + (index.folders.get(dir)?.subdirs.size ?? 0),
    });
  }

  const FILE_LIMIT = 60;
  const files = [...sub.files].sort((a, b) =>
    (index.byId.get(a)?.label ?? "").localeCompare(index.byId.get(b)?.label ?? ""),
  );
  if (files.length > FILE_LIMIT) {
    const buckets = new Map<string, string[]>();
    for (const fid of files) {
      const label = index.byId.get(fid)?.label ?? fid;
      const first = label[0]?.toLowerCase() ?? "#";
      const bucket = /[a-z0-9]/.test(first) ? first : "#";
      if (!buckets.has(bucket)) buckets.set(bucket, []);
      buckets.get(bucket)!.push(fid);
    }
    for (const [letter, fids] of buckets) {
      let symbolTotal = 0;
      for (const fid of fids) symbolTotal += index.symbolsOfFile.get(fid)?.length ?? 0;
      const bucketPath = isRoot ? `(root)#${letter}` : `${folderPath}#${letter}`;
      out.push({
        kind: "folder",
        id: `dir:${bucketPath}`,
        label: `${letter}… ×${fids.length}`,
        path: bucketPath,
        weight: fids.length + symbolTotal,
        childCount: fids.length,
      });
    }
  } else {
    for (const fid of files) {
      const f = index.byId.get(fid)!;
      out.push({
        kind: "file",
        id: fid,
        label: f.label,
        path: f.file_path ?? fid,
        weight: index.symbolsOfFile.get(fid)?.length ?? 0,
        childCount: index.symbolsOfFile.get(fid)?.length ?? 0,
      });
    }
  }
  return out;
}

/** Is this bucket path a letter slice (e.g. "(root)#c")? */
export function isBucketPath(p: string): boolean {
  return p.includes("#");
}

/** Files inside a letter bucket. */
export function bucketFiles(bucketPath: string, index: CodeIndex): FolderEntry[] {
  const [base, letter] = bucketPath.split("#");
  const files = (index.folders.get(base)?.files ?? []).filter((fid) => {
    const label = index.byId.get(fid)?.label ?? fid;
    const first = label[0]?.toLowerCase() ?? "#";
    return (/[a-z0-9]/.test(first) ? first : "#") === letter;
  });
  return files
    .sort((a, b) => (index.byId.get(a)?.label ?? "").localeCompare(index.byId.get(b)?.label ?? ""))
    .map((fid) => {
      const f = index.byId.get(fid)!;
      return {
        kind: "file" as const,
        id: fid,
        label: f.label,
        path: f.file_path ?? fid,
        weight: index.symbolsOfFile.get(fid)?.length ?? 0,
        childCount: index.symbolsOfFile.get(fid)?.length ?? 0,
      };
    });
}

/* ── A. Squarified treemap layout ── */

export interface TreemapRect {
  id: string;
  label: string;
  kind: "folder" | "file";
  path: string;
  x: number;
  y: number;
  w: number;
  h: number;
  weight: number;
}

/**
 * Squarified treemap (Bruls, Huizing & van Wijk). Iterative row packing
 * that keeps aspect ratios near 1 — the standard for readable treemaps.
 * Pure arithmetic: O(children × log children). No physics.
 */
export function squarify(
  entries: FolderEntry[],
  x: number,
  y: number,
  w: number,
  h: number,
): TreemapRect[] {
  const rects: TreemapRect[] = [];
  const items = entries
    .filter((e) => e.weight > 0)
    .sort((a, b) => b.weight - a.weight);
  const total = items.reduce((sum, e) => sum + e.weight, 0);
  if (total === 0 || items.length === 0) return rects;

  let idx = 0;
  let rx = x;
  let ry = y;
  let rw = w;
  let rh = h;
  let remaining = total;

  while (idx < items.length) {
    const side = Math.min(rw, rh);
    // pack a row while the row's aspect ratio improves
    const row: FolderEntry[] = [];
    let rowWeight = 0;
    let bestRatio = Infinity;
    while (idx < items.length) {
      const item = items[idx];
      const newRowWeight = rowWeight + item.weight;
      const rowArea = (newRowWeight / remaining) * rw * rh;
      const thickness = rowArea / side;
      const worst = Math.max(
        ...[...row, item].map((r) => {
          const area = (r.weight / newRowWeight) * rowArea;
          const len = area / thickness;
          return Math.max(len / thickness, thickness / len);
        }),
      );
      if (row.length === 0 || worst <= bestRatio) {
        bestRatio = worst;
        row.push(item);
        rowWeight = newRowWeight;
        idx++;
      } else {
        break;
      }
    }

    const rowArea = (rowWeight / remaining) * rw * rh;
    const thickness = rowArea / side;
    let offset = 0;
    for (const item of row) {
      const area = (item.weight / rowWeight) * rowArea;
      const len = area / thickness;
      if (rw >= rh) {
        rects.push({ id: item.id, label: item.label, kind: item.kind, path: item.path, weight: item.weight, x: rx, y: ry + offset, w: thickness, h: len });
      } else {
        rects.push({ id: item.id, label: item.label, kind: item.kind, path: item.path, weight: item.weight, x: rx + offset, y: ry, w: len, h: thickness });
      }
      offset += len;
    }
    // consume the packed row
    remaining -= rowWeight;
    if (rw >= rh) {
      rx += thickness;
      rw -= thickness;
    } else {
      ry += thickness;
      rh -= thickness;
    }
  }
  return rects;
}

/* ── B. Folder tree (with sparkline data per row) ── */

export interface TreeRow {
  id: string;
  depth: number;
  label: string;
  path: string;
  kind: "folder" | "file";
  files: number;
  symbols: number;
  extLinks: number;
  hasChildren: boolean;
}

/** Flatten the folder tree for a virtualized list. */
export function flattenTree(index: CodeIndex, rootPath = "(root)"): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (dir: string, depth: number): number => {
    const sub = index.folders.get(dir);
    if (!sub) return 0;
    let symbolTotal = 0;
    const dirs = [...sub.subdirs].sort();
    const files = [...sub.files].sort((a, b) =>
      (index.byId.get(a)?.label ?? "").localeCompare(index.byId.get(b)?.label ?? ""),
    );
    for (const d of dirs) symbolTotal += walk(d, depth + 1);
    for (const fid of files) symbolTotal += index.symbolsOfFile.get(fid)?.length ?? 0;

    rows.push({
      id: `dir:${dir}`,
      depth,
      label: dir === "(root)" ? "(root)" : baseName(dir),
      path: dir,
      kind: "folder",
      files: sub.files.length,
      symbols: symbolTotal,
      extLinks: index.extLinks.get(dir) ?? 0,
      hasChildren: dirs.length > 0 || files.length > 0,
    });
    return symbolTotal;
  };
  walk(rootPath, 0);
  return rows;
}

/* ── Memory summary (for the treemap side panel) ── */

export function memorySummary(index: CodeIndex): Array<{ kind: string; count: number }> {
  return [...index.memoryByKind.entries()]
    .map(([kind, count]) => ({ kind, count }))
    .sort((a, b) => b.count - a.count);
}

/** Breadcrumb segments for a folder path, root first. */
export function buildTrail(path: string, workspaceId: string): Array<{ label: string; path: string | null }> {
  const trail: Array<{ label: string; path: string | null }> = [
    { label: workspaceId || "workspace", path: null },
  ];
  const parts = path === "(root)" ? [] : path.split("/");
  let acc = "";
  for (const part of parts) {
    acc = acc ? `${acc}/${part}` : part;
    trail.push({ label: part, path: acc });
  }
  if (path === "(root)") trail.push({ label: "(root)", path: "(root)" });
  return trail;
}