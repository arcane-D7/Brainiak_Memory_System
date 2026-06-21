import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { Project, Workspace } from "../types";

export type NavPage =
	| "Overview"
	| "Workspaces"
	| "Model Providers"
	| "Subagents"
	| "Context Pack"
	| "Memory Browser"
	| "Graph"
	| "Projects"
	| "Conversations"
	| "Skills"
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

	// API key
	hasKey: boolean;
	setHasKey: (has: boolean) => void;

	// Terminal logs
	logs: string[];
	pushLog: (line: string) => void;
	clearLogs: () => void;
}

export const useDashboardStore = create<DashboardState>()(
	persist(
		(set, get) => ({
			page: "Overview",
			setPage: (page) => set({ page }),

			workspaces: [],
			setWorkspaces: (workspaces) => set({ workspaces }),
			currentWorkspace: "",
			setCurrentWorkspace: (id) => set({ currentWorkspace: id }),

			projects: [],
			setProjects: (projects) => set({ projects }),

			hasKey: false,
			setHasKey: (hasKey) => set({ hasKey }),

			logs: [],
			pushLog: (line) => {
				const prev = get().logs;
				set({ logs: [...prev.slice(-499), line] });
			},
			clearLogs: () => set({ logs: [] }),
		}),
		{
			name: "brainiak:dashboard",
			partialize: (state) => ({
				page: state.page,
				currentWorkspace: state.currentWorkspace,
			}),
		},
	),
);
