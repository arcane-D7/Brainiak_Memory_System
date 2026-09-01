/**
 * Graph hierarchy — semantic aggregation of the workspace graph.
 *
 * Rendering 42k nodes is inherently laggy no matter the renderer. Instead,
 * like file explorers and Obsidian's folder filter, we aggregate:
 *
 *   Level 0: top-level folders (1 node per top dir) + memory types
 *   Level N: children of a single folder (subfolders + its files)
 *   File:    symbols of a single file
 *
 * Each level holds tens-to-hundreds of nodes — trivially smooth.
 *
 * PERFORMANCE CONTRACT: all lookups run against indexes built ONCE per raw
 * graph (O(N + E)), memoized with WeakMap. Every buildLevel call is then
 * O(level size) — never O(N×E) again. (The first version did nodes.find()
 * inside the edge loop, which froze the main thread for minutes at 42k.)
 */
import type { G3Edge, G3Node } from "./GraphWebGL";

/** A node in the aggregated (drill-down) graph. */
export interface HierarchyNode extends G3Node {
  /** Aggregate kind marker for rendering. */
  agg: "folder" | "file" | "symbol" | "memory" | "root";
  /** Number of descendants folded into this node. */
  childCount: number;
  /** Folder path this node expands into (folders/files only). */
  expandPath?: string;
}

export interface HierarchyLevel {
  nodes: HierarchyNode[];
  edges: Array<{ source: string; target: string; kind: string; weight: number }>;
  /** Breadcrumb segments, root first. */
  trail: Array<{ label: string; path: string | null }>;
}

interface WorkspaceMeta {
  id: string;
  label: string;
}

const MEMORY_KINDS = new Set(["episode", "event", "fact", "workspace"]);
const SYMBOL_KINDS = new Set([
  "function", "class", "struct", "impl", "trait", "enum", "type", "variable",
]);

/* ── Precomputed indexes (built once per raw graph, WeakMap-memoized) ── */

interface GraphIndex {
  byId: Map<string, G3Node>;
  /** node id → total edge count */
  degree: Map<string, number>;
  /** file id → its symbol/memory node ids */
  symbolsOfFile: Map<string, string[]>;
  /** file id → folder path */
  folderOf: Map<string, string>;
  /** folder path → direct files + subdirs */
  folders: Map<string, { files: string[]; subdirs: Set<string> }>;
  /** descendant count per folder (memoized) */
  descendants: Map<string, number>;
}

const indexCache = new WeakMap<object, GraphIndex>();

function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i > 0 ? path.slice(0, i) : "(root)";
}

function baseName(path: string): string {
  const i = path.lastIndexOf("/");
  return i >= 0 ? path.slice(i + 1) : path;
}

/** Build (or fetch cached) O(N+E) indexes for the raw graph. */
export function getGraphIndex(nodes: G3Node[], edges: G3Edge[]): GraphIndex {
  const cached = indexCache.get(edges);
  if (cached) return cached;

  const byId = new Map<string, G3Node>();
  for (const n of nodes) byId.set(n.id, n);

  const degree = new Map<string, number>();
  const symbolsOfFile = new Map<string, string[]>();
  const folderOf = new Map<string, string>();
  const folders = new Map<string, { files: string[]; subdirs: Set<string> }>();
  const ensureFolder = (p: string) => {
    if (!folders.has(p)) folders.set(p, { files: [], subdirs: new Set() });
  };

  for (const n of nodes) {
    if (n.node_type === "file" && n.file_path) {
      const dir = dirOf(n.file_path);
      folderOf.set(n.id, dir);
      ensureFolder(dir);
      folders.get(dir)!.files.push(n.id);
    }
  }

  for (const e of edges) {
    degree.set(e.source_id, (degree.get(e.source_id) ?? 0) + 1);
    degree.set(e.target_id, (degree.get(e.target_id) ?? 0) + 1);
    // file↔symbol/memory association (either direction)
    const sIsFile = folderOf.has(e.source_id);
    const tIsFile = folderOf.has(e.target_id);
    if (sIsFile && !tIsFile) {
      const other = byId.get(e.target_id);
      if (other && (SYMBOL_KINDS.has(other.node_type) || MEMORY_KINDS.has(other.node_type))) {
        if (!symbolsOfFile.has(e.source_id)) symbolsOfFile.set(e.source_id, []);
        symbolsOfFile.get(e.source_id)!.push(e.target_id);
      }
    } else if (tIsFile && !sIsFile) {
      const other = byId.get(e.source_id);
      if (other && (SYMBOL_KINDS.has(other.node_type) || MEMORY_KINDS.has(other.node_type))) {
        if (!symbolsOfFile.has(e.target_id)) symbolsOfFile.set(e.target_id, []);
        symbolsOfFile.get(e.target_id)!.push(e.source_id);
      }
    }
  }

  // register subdirs up the tree
  for (const dir of folders.keys()) {
    let cur = dir;
    while (cur !== "(root)") {
      const parent = dirOf(cur);
      ensureFolder(parent);
      folders.get(parent)!.subdirs.add(cur);
      cur = parent;
    }
  }

  const index: GraphIndex = { byId, degree, symbolsOfFile, folderOf, folders, descendants: new Map() };
  indexCache.set(edges, index);
  return index;
}

function countDescendants(dir: string, index: GraphIndex, stack: Set<string> = new Set()): number {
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

function countFileSymbols(fileId: string, index: GraphIndex): number {
  return index.symbolsOfFile.get(fileId)?.length ?? 0;
}

/**
 * Build the aggregated graph for one hierarchy level.
 *
 * @param rootPath folder being expanded; `null` = workspace root level
 */
export function buildLevel(
  nodes: G3Node[],
  edges: G3Edge[],
  rootPath: string | null,
  workspace: WorkspaceMeta | null,
): HierarchyLevel {
  const index = getGraphIndex(nodes, edges);

  const trail: Array<{ label: string; path: string | null }> = [
    { label: workspace?.label ?? "workspace", path: null },
  ];
  if (rootPath) {
    const parts = rootPath === "(root)" ? [] : rootPath.split("/");
    let acc = "";
    for (const part of parts) {
      acc = acc ? `${acc}/${part}` : part;
      trail.push({ label: part, path: acc });
    }
    if (rootPath === "(root)") trail.push({ label: "(root)", path: "(root)" });
  }

  const hNodes: HierarchyNode[] = [];
  const hEdges: HierarchyLevel["edges"] = [];
  const idOfFolder = (p: string) => `dir:${p}`;
  const idOfMemory = (k: string) => `mem:${k}`;

  if (rootPath === null) {
    /* ── ROOT LEVEL: top folders + memory types + workspace hub ── */
    const topFolders = index.folders.get("(root)")?.subdirs ?? new Set<string>();
    const rootFiles = index.folders.get("(root)")?.files ?? [];

    if (workspace) {
      hNodes.push({
        id: "root:ws", label: workspace.label, node_type: "workspace", agg: "root",
        childCount: topFolders.size + rootFiles.length,
      });
    }
    for (const dir of topFolders) {
      hNodes.push({
        id: idOfFolder(dir),
        label: baseName(dir),
        node_type: "folder",
        file_path: dir,
        agg: "folder",
        childCount: countDescendants(dir, index),
        expandPath: dir,
      });
      if (workspace) {
        hEdges.push({ source: "root:ws", target: idOfFolder(dir), kind: "contains", weight: 1 });
      }
    }
    // Root-level files: collapse into ONE aggregate node unless there are few
    // of them — dumping thousands of file nodes on screen is what made the
    // old view unusable.
    if (rootFiles.length > 12) {
      let symbolTotal = 0;
      for (const fid of rootFiles) symbolTotal += countFileSymbols(fid, index);
      hNodes.push({
        id: "dir:(root-files)",
        label: `root files ×${rootFiles.length}`,
        node_type: "folder",
        file_path: "(root)",
        agg: "folder",
        childCount: rootFiles.length + symbolTotal,
        expandPath: "(root)",
      });
      if (workspace) {
        hEdges.push({ source: "root:ws", target: "dir:(root-files)", kind: "contains", weight: 1 });
      }
    } else {
      for (const fid of rootFiles) {
        const f = index.byId.get(fid)!;
        hNodes.push({
          id: fid, label: f.label, node_type: "file", file_path: f.file_path,
          agg: "file", childCount: countFileSymbols(fid, index),
        });
        if (workspace) {
          hEdges.push({ source: "root:ws", target: fid, kind: "contains", weight: 1 });
        }
      }
    }
    // memory types aggregated
    const memCounts = new Map<string, number>();
    for (const n of nodes) {
      if (MEMORY_KINDS.has(n.node_type)) {
        memCounts.set(n.node_type, (memCounts.get(n.node_type) ?? 0) + 1);
      }
    }
    for (const [kind, count] of memCounts) {
      hNodes.push({
        id: idOfMemory(kind), label: `${kind} ×${count}`, node_type: kind,
        agg: "memory", childCount: count,
      });
      if (workspace) {
        hEdges.push({ source: "root:ws", target: idOfMemory(kind), kind: "contains", weight: 1 });
      }
    }
    return { nodes: hNodes, edges: hEdges, trail };
  }

  /* ── FOLDER LEVEL: subfolders + files of this folder ──
   * Files are bucketed alphabetically when there are too many: a folder with
   * 15k loose files shows 1 hub + 26 letter-buckets, not 15k nodes. Clicking
   * a bucket drills into that letter's slice. This keeps every level in the
   * low hundreds of nodes — the whole point of the organic view. */
  const isBucket = rootPath.includes("#");
  const [bucketBase, bucketLetter] = isBucket
    ? [rootPath.split("#")[0], rootPath.split("#")[1]]
    : [rootPath, null];

  const sub = isBucket
    ? {
        files: (index.folders.get(bucketBase)?.files ?? []).filter((fid) => {
          const label = index.byId.get(fid)?.label ?? fid;
          const first = label[0]?.toLowerCase() ?? "#";
          const bucket = /[a-z]/.test(first) ? first : "#";
          return bucket === bucketLetter;
        }),
        subdirs: new Set<string>(),
      }
    : (index.folders.get(rootPath) ?? { files: [], subdirs: new Set<string>() });
  const parentId = idOfFolder(rootPath);

  hNodes.push({
    id: parentId,
    label: isBucket
      ? `${bucketBase === "(root)" ? "root" : baseName(bucketBase)} — "${bucketLetter}" files`
      : rootPath === "(root)"
        ? "(root)"
        : baseName(rootPath),
    node_type: "folder",
    file_path: rootPath,
    agg: "folder",
    childCount: isBucket ? sub.files.length : countDescendants(rootPath, index),
    expandPath: rootPath,
  });

  if (!isBucket) {
    for (const dir of sub.subdirs) {
      hNodes.push({
        id: idOfFolder(dir),
        label: baseName(dir),
        node_type: "folder",
        file_path: dir,
        agg: "folder",
        childCount: countDescendants(dir, index),
        expandPath: dir,
      });
      hEdges.push({ source: parentId, target: idOfFolder(dir), kind: "contains", weight: 1 });
    }
  }

  const FILE_LIMIT = 80;
  const files = [...sub.files].sort((a, b) =>
    (index.byId.get(a)?.label ?? "").localeCompare(index.byId.get(b)?.label ?? ""),
  );
  if (!isBucket && files.length > FILE_LIMIT) {
    // alphabetical buckets a-z (+ others)
    const buckets = new Map<string, string[]>();
    for (const fid of files) {
      const label = index.byId.get(fid)?.label ?? fid;
      const first = label[0]?.toLowerCase() ?? "#";
      const bucket = /[a-z]/.test(first) ? first : "#";
      if (!buckets.has(bucket)) buckets.set(bucket, []);
      buckets.get(bucket)!.push(fid);
    }
    for (const [letter, fids] of buckets) {
      let symbolTotal = 0;
      for (const fid of fids) symbolTotal += countFileSymbols(fid, index);
      const bucketPath = rootPath === "(root)" ? `(root)#${letter}` : `${rootPath}#${letter}`;
      hNodes.push({
        id: idOfFolder(bucketPath),
        label: `${letter}… ×${fids.length}`,
        node_type: "folder",
        file_path: bucketPath,
        agg: "folder",
        childCount: fids.length + symbolTotal,
        expandPath: bucketPath,
      });
      hEdges.push({ source: parentId, target: idOfFolder(bucketPath), kind: "contains", weight: 1 });
    }
  } else {
    for (const fid of files) {
      const f = index.byId.get(fid)!;
      hNodes.push({
        id: fid,
        label: f.label,
        node_type: "file",
        file_path: f.file_path,
        agg: "file",
        childCount: countFileSymbols(fid, index),
      });
      hEdges.push({ source: parentId, target: fid, kind: "contains", weight: 1 });
    }
  }

  // Cross-folder connections (imports/tests between this folder and others)
  if (!isBucket) {
    const fileIds = new Set(sub.files);
    const seenPairs = new Set<string>();
    for (const e of edges) {
      const sIn = fileIds.has(e.source_id);
      const tIn = fileIds.has(e.target_id);
      if (!sIn && !tIn) continue;
      const sDir: string | undefined = index.folderOf.get(e.source_id);
      const tDir: string | undefined = index.folderOf.get(e.target_id);
      if (sDir === rootPath && tDir === rootPath) continue;
      const externalDir: string | undefined = sIn ? tDir : sDir;
      if (!externalDir || externalDir === rootPath) continue;
      const from = sIn ? idOfFolder(rootPath) : idOfFolder(externalDir);
      const to = sIn ? idOfFolder(externalDir) : idOfFolder(rootPath);
      const key = `${from}->${to}`;
      if (seenPairs.has(key)) continue;
      seenPairs.add(key);
      hNodes.push({
        id: idOfFolder(externalDir),
        label: `📁 ${baseName(externalDir)}`,
        node_type: "folder",
        file_path: externalDir,
        agg: "folder",
        childCount: countDescendants(externalDir, index),
        expandPath: externalDir,
      });
      hEdges.push({ source: from, target: to, kind: "rel", weight: 1 });
    }
  }

  return { nodes: hNodes, edges: hEdges, trail };
}

/** Symbols of one file (drill-down to file level). O(deg(file)). */
export function fileSymbols(fileId: string, nodes: G3Node[], edges: G3Edge[]): HierarchyLevel {
  const index = getGraphIndex(nodes, edges);
  const file = index.byId.get(fileId);
  const symbolIds = index.symbolsOfFile.get(fileId) ?? [];
  const symbols: HierarchyNode[] = symbolIds
    .map((id) => index.byId.get(id))
    .filter((n): n is G3Node => !!n && SYMBOL_KINDS.has(n.node_type))
    .map((n) => ({
      id: n.id, label: n.label, node_type: n.node_type,
      file_path: n.file_path, agg: "symbol", childCount: 0,
    }));
  const trail: Array<{ label: string; path: string | null }> = [];
  if (file?.file_path) {
    const parts = file.file_path.split("/");
    let acc = "";
    for (const part of parts) {
      acc = acc ? `${acc}/${part}` : part;
      trail.push({ label: part, path: acc });
    }
  }
  return {
    nodes: [
      { id: fileId, label: file?.label ?? fileId, node_type: "file", file_path: file?.file_path, agg: "file", childCount: symbols.length },
      ...symbols,
    ],
    edges: symbols.map((s) => ({ source: fileId, target: s.id, kind: "exports", weight: 1 })),
    trail,
  };
}
