/**
 * useOrbitStore (O91-003) — sequential navigation state for the orb.
 *
 * Level 0: workspace → project orbs grid.
 * Level 1: a project orb in a single mode.
 * Level 2 (context): a focus node; "related"/"memories" pushes a new
 * {mode, rootNodeId} onto the stack and returns to it with back().
 *
 * The stack is the source of truth for the breadcrumb.
 */
import { create } from "zustand";

export type OrbLevel = "grid" | "project";

export interface OrbStackEntry {
  mode: "files" | "symbols" | "themes" | "memories" | "docs";
  /** when set, the orb is scoped to the related nodes of this root node */
  rootNodeId: string | null;
  rootLabel?: string;
}

interface OrbitState {
  level: OrbLevel;
  /** active project id (level: "project") */
  projectId: string | null;
  /** navigation stack — mirrors mode changes + related jumps */
  stack: OrbStackEntry[];
  /** selected node id (modal) */
  selectedNodeId: string | null;
  /** y offset of the scroll container (restored between levels) */
  scrollTop: number;

  enterProject: (projectId: string) => void;
  backToGrid: () => void;
  setMode: (mode: OrbStackEntry["mode"]) => void;
  /** push a mode scoped to a root node (related/memories jump) */
  pushContext: (entry: OrbStackEntry) => void;
  back: () => void;
  forward: () => void;
  selectNode: (id: string | null) => void;
  setScrollTop: (n: number) => void;
}

export const useOrbitStore = create<OrbitState>()((set, get) => ({
  level: "grid",
  projectId: null,
  stack: [{ mode: "files", rootNodeId: null }],
  selectedNodeId: null,
  scrollTop: 0,

  enterProject: (projectId) =>
    set({ level: "project", projectId, stack: [{ mode: "files", rootNodeId: null }] }),

  backToGrid: () =>
    set({ level: "grid", projectId: null, stack: [{ mode: "files", rootNodeId: null }] }),

  setMode: (mode) =>
    set((s) =>
      s.level !== "project"
        ? s
        : { stack: [...s.stack, { mode, rootNodeId: null }] },
    ),

  pushContext: (entry) =>
    set((s) =>
      s.level !== "project"
        ? s
        : { stack: [...s.stack, entry] },
    ),

  back: () =>
    set((s) => ({
      stack: s.stack.length > 1 ? s.stack.slice(0, -1) : s.stack,
    })),

  forward: () => set((s) => s), // no redo; kept for symmetry

  selectNode: (id) => set({ selectedNodeId: id }),

  setScrollTop: (n) => set({ scrollTop: n }),
}));

export const selectStackEntry = (state: { stack: OrbStackEntry[] }) =>
  state.stack[state.stack.length - 1];
