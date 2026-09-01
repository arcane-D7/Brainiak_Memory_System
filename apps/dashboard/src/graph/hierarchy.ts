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
 * Each level holds tens-to-hundreds of nodes — trivially smooth. Drill down
 * happens on click; breadcrumb takes you back up.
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

function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i > 0 ? path.slice(0, i) : "(root)";
}

function baseName(path: string): string {
  const i = path.lastIndexOf("/");
  return i >= 0 ? path.slice(i + 1) : path;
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
  // Index: file id → path, and which node ids belong to which folder
  const fileById = new Map<string, G3Node>();
  const folderOf = new Map<string, string>(); // node id → folder path (files)
  for (const n of nodes) {
    if (n.node_type === "file" && n.file_path) {
      fileById.set(n.id, n);
      folderOf.set(n.id, dirOf(n.file_path));
    }
  }

  // Folder set with child counts
  const folderChildren = new Map<string, { files: Set<string>; subdirs: Set<string> }>();
  const ensureFolder = (p: string) => {
    if (!folderChildren.has(p)) folderChildren.set(p, { files: new Set(), subdirs: new Set() });
  };
  for (const n of fileById.values()) {
    const dir = folderOf.get(n.id)!;
    ensureFolder(dir);
    folderChildren.get(dir)!.files.add(n.id);
    // walk up registering subdirs
    let cur = dir;
    while (cur !== "(root)") {
      const parent = dirOf(cur);
      ensureFolder(parent);
      folderChildren.get(parent)!.subdirs.add(cur);
      cur = parent;
    }
  }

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
    const topFolders = folderChildren.get("(root)")?.subdirs ?? new Set<string>();
    const rootFiles = folderChildren.get("(root)")?.files ?? new Set<string>();

    if (workspace) {
      hNodes.push({
        id: "root:ws", label: workspace.label, node_type: "workspace", agg: "root",
        childCount: topFolders.size + rootFiles.size,
      });
    }
    for (const dir of topFolders) {
      const total = countDescendants(dir, folderChildren);
      hNodes.push({
        id: idOfFolder(dir),
        label: baseName(dir),
        node_type: "folder",
        file_path: dir,
        agg: "folder",
        childCount: total,
        expandPath: dir,
      });
      if (workspace) {
        hEdges.push({ source: "root:ws", target: idOfFolder(dir), kind: "contains", weight: 1 });
      }
    }
    // Root-level files: collapse into ONE aggregate node unless there are few
    // of them — dumping thousands of file nodes on screen is what made the
    // old view unusable.
    if (rootFiles.size > 12) {
      let symbolTotal = 0;
      for (const fid of rootFiles) symbolTotal += countFileSymbols(fid, nodes, edges);
      hNodes.push({
        id: "dir:(root-files)",
        label: `root files ×${rootFiles.size}`,
        node_type: "folder",
        file_path: "(root)",
        agg: "folder",
        childCount: rootFiles.size + symbolTotal,
        expandPath: "(root)",
      });
      if (workspace) {
        hEdges.push({ source: "root:ws", target: "dir:(root-files)", kind: "contains", weight: 1 });
      }
    } else {
      for (const fid of rootFiles) {
        const f = fileById.get(fid)!;
        hNodes.push({
          id: fid, label: f.label, node_type: "file", file_path: f.file_path,
          agg: "file", childCount: countFileSymbols(fid, nodes, edges),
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
        files: new Set(
          [...(folderChildren.get(bucketBase)?.files ?? [])].filter((fid) => {
            const label = fileById.get(fid)?.label ?? fid;
            const first = label[0]?.toLowerCase() ?? "#";
            const bucket = /[a-z]/.test(first) ? first : "#";
            return bucket === bucketLetter;
          }),
        ),
        subdirs: new Set<string>(),
      }
    : (folderChildren.get(rootPath) ?? { files: new Set<string>(), subdirs: new Set<string>() });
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
    childCount: isBucket ? sub.files.size : countDescendants(rootPath, folderChildren),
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
        childCount: countDescendants(dir, folderChildren),
        expandPath: dir,
      });
      hEdges.push({ source: parentId, target: idOfFolder(dir), kind: "contains", weight: 1 });
    }
  }

  const FILE_LIMIT = 80;
  const files = [...sub.files].sort((a, b) =>
    (fileById.get(a)?.label ?? "").localeCompare(fileById.get(b)?.label ?? ""),
  );
  if (files.length > FILE_LIMIT) {
    // alphabetical buckets a-z (+ others)
    const buckets = new Map<string, Set<string>>();
    for (const fid of files) {
      const label = fileById.get(fid)?.label ?? fid;
      const first = label[0]?.toLowerCase() ?? "#";
      const bucket = /[a-z]/.test(first) ? first : "#";
      if (!buckets.has(bucket)) buckets.set(bucket, new Set());
      buckets.get(bucket)!.add(fid);
    }
    for (const [letter, fids] of buckets) {
      let symbolTotal = 0;
      for (const fid of fids) symbolTotal += countFileSymbols(fid, nodes, edges);
      const bucketPath = rootPath === "(root)" ? `(root)#${letter}` : `${rootPath}#${letter}`;
      hNodes.push({
        id: idOfFolder(bucketPath),
        label: `${letter}… ×${fids.size}`,
        node_type: "folder",
        file_path: bucketPath,
        agg: "folder",
        childCount: fids.size + symbolTotal,
        expandPath: bucketPath,
      });
      hEdges.push({ source: parentId, target: idOfFolder(bucketPath), kind: "contains", weight: 1 });
    }
  } else {
    for (const fid of files) {
      const f = fileById.get(fid)!;
      hNodes.push({
        id: fid,
        label: f.label,
        node_type: "file",
        file_path: f.file_path,
        agg: "file",
        childCount: countFileSymbols(fid, nodes, edges),
      });
      hEdges.push({ source: parentId, target: fid, kind: "contains", weight: 1 });
    }
  }

  // Cross-folder connections (imports/tests between this folder and others)
  const fileIds = new Set(sub.files);
  const seenPairs = new Set<string>();
  for (const e of edges) {
    const sIn = fileIds.has(e.source_id);
    const tIn = fileIds.has(e.target_id);
    if (!sIn && !tIn) continue;
    const sDir = folderOf.get(e.source_id);
    const tDir = folderOf.get(e.target_id);
    if (sDir === rootPath && tDir === rootPath) continue;
    // external connection → aggregate to the other side's folder
    const externalDir = sIn ? tDir : sDir;
    if (!externalDir) continue;
    const from = sIn ? idOfFolder(rootPath) : idOfFolder(externalDir);
    const to = sIn ? idOfFolder(externalDir) : idOfFolder(rootPath);
    const key = `${from}->${to}`;
    if (seenPairs.has(key) || from === to) continue;
    seenPairs.add(key);
    hNodes.push({
      id: idOfFolder(externalDir),
      label: `📁 ${baseName(externalDir)}`,
      node_type: "folder",
      file_path: externalDir,
      agg: "folder",
      childCount: countDescendants(externalDir, folderChildren),
      expandPath: externalDir,
    });
    hEdges.push({ source: from, target: to, kind: "rel", weight: 1 });
  }

  return { nodes: hNodes, edges: hEdges, trail };
}

/** Symbols of one file (drill-down to file level). */
export function fileSymbols(fileId: string, nodes: G3Node[], edges: G3Edge[]): HierarchyLevel {
  const file = nodes.find((n) => n.id === fileId);
  const symbols: HierarchyNode[] = [];
  for (const e of edges) {
    if (e.target_id === fileId || e.source_id === fileId) {
      const otherId = e.target_id === fileId ? e.source_id : e.target_id;
      const other = nodes.find((n) => n.id === otherId);
      if (other && (other.node_type === "function" || other.node_type === "class" || other.node_type === "struct" || other.node_type === "impl" || other.node_type === "trait" || other.node_type === "enum" || other.node_type === "type" || other.node_type === "variable")) {
        symbols.push({
          id: other.id, label: other.label, node_type: other.node_type,
          file_path: other.file_path, agg: "symbol", childCount: 0,
        });
      }
    }
  }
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

function countDescendants(dir: string, folderChildren: Map<string, { files: Set<string>; subdirs: Set<string> }>): number {
  const sub = folderChildren.get(dir);
  if (!sub) return 0;
  let total = sub.files.size;
  for (const d of sub.subdirs) total += countDescendants(d, folderChildren);
  return total;
}

function countFileSymbols(fileId: string, nodes: G3Node[], edges: G3Edge[]): number {
  let count = 0;
  for (const e of edges) {
    if (e.target_id === fileId || e.source_id === fileId) {
      const otherId = e.target_id === fileId ? e.source_id : e.target_id;
      const other = nodes.find((n) => n.id === otherId);
      if (other && other.node_type !== "file" && !MEMORY_KINDS.has(other.node_type)) count++;
    }
  }
  return count;
}
