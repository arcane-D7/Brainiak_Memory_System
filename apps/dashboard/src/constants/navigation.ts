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
	| "Backup"
	| "Audit"
	| "Security"
	| "Settings";

export const NAV_SECTIONS = [
	{
		heading: "Core",
		pages: [
			"Overview",
			"Workspaces",
			"Model Providers",
			"Subagents",
		] as NavPage[],
	},
	{
		heading: "Intelligence",
		pages: [
			"Context Pack",
			"Memory Browser",
			"Graph",
			"Projects",
			"Conversations",
			"Skills",
			"Event Memory",
			"Knowledge",
		] as NavPage[],
	},
	{
		heading: "Operations",
		pages: ["Backup", "Audit", "Security", "Settings"] as NavPage[],
	},
] as const;
