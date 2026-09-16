/**
 * useOrbitData — aggregates graph + project data for the orb levels.
 *
 * Level 0 (grid): one "orb" per project, with per-mode counts.
 * Level 1 (project): the project's nodes for the active mode, scoped to a
 * root node when the stack entry carries a rootNodeId (related/memories
 * jumps).
 */
import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { GraphData, GraphNode, Project } from "../types";
import { ORB_MODES, nodesOfMode, factsOfMode } from "./nodeKinds";
import type { OrbModeId, OrbNode } from "./nodeKinds";

export interface ProjectOrbSummary {
  project: Project;
  /** per-mode counts (files, symbols, themes, memories, docs) */
  counts: Partial<Record<OrbModeId, number>>;
  /** total across modes for the size weight */
  total: number;
  /** small deterministic sample of file-mode nodes for the mini-orb */
  sample: OrbNode[];
}

interface OrbitDataState {
  loading: boolean;
  error: string;
  /** full graph for the workspace (cached once) */
  graph: GraphData | null;
  /** graph nodes grouped by project root path prefix */
  byProject: Map<string, GraphNode[]>;
  /** nodes not under any project root */
  unmatched: GraphNode[];
  projectOrbs: ProjectOrbSummary[];
}

function normalizePath(p: string): string {
  return p.replace(/\\/g, "/").replace(/\/+$/, "");
}

/** Prefix match on root_path (normalized); longest root wins. */
function projectForPath(path: string, roots: Array<{ project: Project; norm: string }>): number {
  const norm = normalizePath(path);
  let best = -1;
  let bestLen = 0;
  for (let i = 0; i < roots.length; i++) {
    const r = roots[i].norm;
    if (norm === r || norm.startsWith(r + "/")) {
      if (r.length > bestLen) {
        bestLen = r.length;
        best = i;
      }
    }
  }
  return best;
}

export function useOrbitData(workspaceId: string, projects: Project[]) {
  const [state, setState] = useState<OrbitDataState>({
    loading: true,
    error: "",
    graph: null,
    byProject: new Map(),
    unmatched: [],
    projectOrbs: [],
  });

  useEffect(() => {
    let cancelled = false;
    if (!workspaceId) {
      setState((s) => ({ ...s, loading: false }));
      return;
    }
    setState((s) => ({ ...s, loading: true, error: "" }));
    api.graph
      .get(workspaceId)
      .then((graph) => {
        if (cancelled) return;
        const roots = projects.map((p) => ({ project: p, norm: normalizePath(p.root_path) }));
        const byProject = new Map<string, GraphNode[]>();
        const unmatched: GraphNode[] = [];
        for (const n of graph.nodes ?? []) {
          const path = n.path ?? n.file_path ?? n.label ?? "";
          const idx = path ? projectForPath(path, roots) : -1;
          if (idx >= 0) {
            const pid = projects[idx].id;
            const arr = byProject.get(pid);
            if (arr) arr.push(n);
            else byProject.set(pid, [n]);
          } else {
            unmatched.push(n);
          }
        }
        const projectOrbs: ProjectOrbSummary[] = projects
          .map((project) => {
            const nodes = byProject.get(project.id) ?? [];
            const counts: Partial<Record<OrbModeId, number>> = {};
            let total = 0;
            for (const mode of Object.values(ORB_MODES)) {
              const n = nodesOfMode(mode, nodes).length;
              counts[mode.id] = n;
              total += n;
            }
            const fileNodes = nodesOfMode(ORB_MODES.files, nodes);
            // deterministic small sample for the mini orb (stride pick)
            const sample = fileNodes.filter((_, i) => i % Math.max(1, Math.floor(fileNodes.length / 90)) === 0).slice(0, 90);
            return { project, counts, total, sample };
          })
          .filter((p) => p.total > 0 || projects.length <= 1);
        setState({ loading: false, error: "", graph, byProject, unmatched, projectOrbs });
      })
      .catch((e) => {
        if (!cancelled) setState((s) => ({ ...s, loading: false, error: String(e) }));
      });
    return () => {
      cancelled = true;
    };
  }, [workspaceId, projects]);

  /** Nodes of a project + mode, optionally scoped to a root node's related. */
  const nodesFor = useMemo(
    () =>
      (
        projectId: string,
        modeId: OrbModeId,
        rootNodeId: string | null,
      ): { nodes: OrbNode[]; all: OrbNode[] } => {
        const mode = ORB_MODES[modeId];
        const projectNodes = state.byProject.get(projectId) ?? [];
        const all: OrbNode[] = nodesOfMode(mode, projectNodes);
        if (!rootNodeId || !state.graph) {
          return { nodes: all, all };
        }
        // related scope: the root node's neighbors (by edge) of the mode's kind
        const root = projectNodes.find((n) => n.id === rootNodeId);
        const neighbors = new Set<string>();
        if (root) {
          for (const e of state.graph.edges ?? []) {
            if (e.from === rootNodeId && (e.to === e.from || e.source_id === rootNodeId || e.target_id === rootNodeId)) {
              neighbors.add(e.to ?? e.target_id ?? "");
            }
            if (e.source_id === rootNodeId) neighbors.add(e.target_id);
            if (e.target_id === rootNodeId) neighbors.add(e.source_id);
          }
        }
        const related = all.filter((n) => neighbors.has(n.id));
        // if nothing is directly related, fall back to the whole mode
        return { nodes: related.length > 0 ? related : all, all };
      },
    [state.byProject, state.graph],
  );

  return { ...state, nodesFor };
}

export function useOrbitGridData(workspaceId: string) {
  const projects = useDashboardStore((s) => s.projects);
  return useOrbitData(workspaceId, projects);
}
