import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import type { Project, Workspace } from "../types";

export type NavPage =
	| "Chat"
	| "Overview"
	| "Workspaces"
	| "Model Providers"
	| "Model Management"
	| "Subagents"
	| "Context Pack"
	| "Memory Browser"
	| "Code Galaxy"
	| "Orbit"
	| "Projects"
	| "Conversations"
	| "Skills"
	| "Marketplace"
	| "Event Memory"
	| "Knowledge"
	| "Tech Stack"
	| "Backup"
	| "Audit"
	| "Security"
	| "Approval Queue"
	| "Policy"
	| "Gateway Metrics"
	| "Settings";

interface DashboardState {
	// Navigation
	page: NavPage;
	setPage: (page: NavPage) => void;

	// Workspace
	workspaces: Workspace[];
	setWorkspaces: (workspaces: Workspace[]) => void;
	currentWorkspace: string;
	setCurrentWorkspace: (id: string) => void;

	// Projects
	projects: Project[];
	setProjects: (projects: Project[]) => void;

	// Single source of context (audit P4): workspace/project/model shared by
	// every surface instead of per-page duplicated selectors.
	projectId: string | null;
	setProjectId: (id: string | null) => void;
	modelId: string | null;
	setModelId: (id: string | null) => void;
	providerId: string | null;
	setProviderId: (id: string | null) => void;

	// API key
	hasKey: boolean;
	setHasKey: (has: boolean) => void;

	// Data invalidation
	dataRevision: number;
	markDataChanged: () => void;

	// Terminal logs
	logs: string[];
	pushLog: (line: string) => void;
	clearLogs: () => void;
}

export const useDashboardStore = create<DashboardState>()(
	persist(
		(set, get) => ({
			page: "Chat",
			setPage: (page) => set({ page }),

			workspaces: [],
			setWorkspaces: (workspaces) =>
				set({
					workspaces: workspaces.filter((workspace) => workspace.id.trim()),
				}),
			currentWorkspace: "",
			setCurrentWorkspace: (id) => set({ currentWorkspace: id }),

			projects: [],
			setProjects: (projects) => set({ projects }),

			projectId: null,
			setProjectId: (projectId) => set({ projectId }),
			modelId: null,
			setModelId: (modelId) => set({ modelId }),
			providerId: null,
			setProviderId: (providerId) => set({ providerId }),

			hasKey: false,
			setHasKey: (hasKey) => set({ hasKey }),

			dataRevision: 0,
			markDataChanged: () =>
				set((state) => ({ dataRevision: state.dataRevision + 1 })),

			logs: [],
			pushLog: (line) => {
				const prev = get().logs;
				set({ logs: [...prev.slice(-499), line] });
			},
			clearLogs: () => set({ logs: [] }),
		}),
		{
			name: "brainiak:dashboard",
			// Storage can be unavailable (restricted contexts, Node 26 test env) —
			// persist middleware must degrade to in-memory instead of crashing
			// when it touches localStorage.
			storage: createJSONStorage(() =>
				typeof globalThis.localStorage !== "undefined"
					? globalThis.localStorage
					: {
							getItem: () => null,
							setItem: () => {},
							removeItem: () => {},
						},
			),
			partialize: (state) => ({
				page: state.page,
				currentWorkspace: state.currentWorkspace,
				projectId: state.projectId,
				modelId: state.modelId,
				providerId: state.providerId,
			}),
		},
	),
);
