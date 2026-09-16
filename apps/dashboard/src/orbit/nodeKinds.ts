/**
 * Node kind catalog for the Interactive Orb (O91-001).
 *
 * One kind is rendered at a time, never mixed. Each mode defines:
 *   - its source (graph nodes or knowledge facts)
 *   - a single accent color in OKLCH (matches the dashboard tokens)
 *   - a LOD cap (deterministic sampling above it)
 *   - the keyboard-list label (a11y)
 */
import type { GraphNode } from "../types";

export type OrbModeId =
  | "files"
  | "symbols"
  | "themes"
  | "memories"
  | "docs";

/** Local shape consumed by the engine — a node of the active kind. */
export interface OrbNode {
  id: string;
  label: string;
  kind: string;
  /** filesystem path or fact text; used for tooltip + open-document */
  path?: string;
  /** degree/edge count when the graph provides it */
  edgeCount?: number;
  /** fact text when the source is knowledge */
  summary?: string;
  /** project id when the node belongs to a confirmed project */
  projectId?: string;
}

export interface OrbMode {
  id: OrbModeId;
  label: string;
  /** mono uppercase tag shown in the orb header */
  tag: string;
  /** single accent, OKLCH, matches --amber/--cyan/--violet/--accent */
  color: string;
  /** which graph/knowledge kinds map to this mode */
  graphKinds: string[];
  /** knowledge categories (only used when source === "knowledge") */
  knowledgeCategories?: string[];
  /** deterministic sample cap — above this we render a LOD sample */
  lodCap: number;
  /** a11y list label */
  listLabel: string;
  /** true when this mode can open a document (file) */
  canOpenDoc: boolean;
}

export const ORB_MODES: Record<OrbModeId, OrbMode> = {
  files: {
    id: "files",
    label: "Files",
    tag: "FILES",
    color: "var(--cyan)",
    graphKinds: ["file"],
    lodCap: 3000,
    listLabel: "Files",
    canOpenDoc: true,
  },
  symbols: {
    id: "symbols",
    label: "Symbols",
    tag: "SYMBOLS",
    color: "var(--violet)",
    graphKinds: ["symbol"],
    lodCap: 2500,
    listLabel: "Symbols",
    canOpenDoc: false,
  },
  themes: {
    id: "themes",
    label: "Themes",
    tag: "THEMES",
    color: "var(--gold)",
    graphKinds: ["theme"],
    lodCap: 800,
    listLabel: "Themes",
    canOpenDoc: false,
  },
  memories: {
    id: "memories",
    label: "Memories",
    tag: "MEMORIES",
    color: "var(--amber)",
    graphKinds: ["episode", "fact"],
    lodCap: 2500,
    listLabel: "Memories",
    canOpenDoc: false,
  },
  docs: {
    id: "docs",
    label: "Docs",
    tag: "DOCS",
    color: "var(--accent)",
    graphKinds: ["extern_doc", "documentation"],
    knowledgeCategories: ["documentation", "howto"],
    lodCap: 1500,
    listLabel: "Docs",
    canOpenDoc: true,
  },
};

export const ORB_MODE_IDS = Object.keys(ORB_MODES) as OrbModeId[];

/** Group graph nodes by the kinds a mode accepts. */
export function nodesOfMode(mode: OrbMode, all: GraphNode[]): OrbNode[] {
  const kinds = new Set(mode.graphKinds);
  const out: OrbNode[] = [];
  for (const n of all) {
    if (kinds.has(n.kind) || kinds.has(n.node_type)) {
      out.push({
        id: n.id,
        label: n.label,
        kind: n.kind ?? n.node_type,
        path: n.path ?? n.file_path,
        edgeCount: n.edge_count,
        summary: n.summary,
        projectId: n.project_id,
      });
    }
  }
  return out;
}

/** Map knowledge facts into OrbNodes so the orb can render them too. */
export function factsOfMode(
  mode: OrbMode,
  facts: Array<{
    id: string;
    fact: string;
    category: string;
    project_id?: string | null;
    themes?: string[];
  }>,
): OrbNode[] {
  if (mode.id !== "docs" && mode.id !== "memories") return [];
  const docCats = new Set(ORB_MODES.docs.knowledgeCategories ?? []);
  const out: OrbNode[] = [];
  for (const f of facts) {
    // docs accept documentation/howto; memories accept everything else
    if (mode.id === "docs" && !docCats.has(f.category)) continue;
    if (mode.id === "memories" && docCats.has(f.category)) continue;
    out.push({
      id: `fact:${f.id}`,
      label: f.fact,
      kind: f.category,
      summary: f.fact,
      projectId: f.project_id ?? undefined,
    });
  }
  return out;
}

/** Human-readable count with the LOD sample note. */
export function countLabel(count: number, sampled: number, cap: number): string {
  if (count <= cap) return count.toLocaleString();
  const shown = sampled.toLocaleString();
  return `${count.toLocaleString()} shown ${shown}`;
}

/** True when a mode can open a document (file content). */
export function modeCanOpenDoc(modeId: OrbModeId): boolean {
  return ORB_MODES[modeId].canOpenDoc;
}
