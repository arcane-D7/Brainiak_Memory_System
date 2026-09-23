/**
 * S89-001 — English is bundled inline so `t()` works synchronously (no network
 * round-trip, no Suspense flash, and tests get real strings). Other languages
 * load lazily through the HTTP backend from `public/locales/<lng>/common.json`.
 *
 * Keep this in sync with `public/locales/en/common.json`.
 */
export const enCommon = {
	nav: {
		sections: {
			core: "Core",
			intelligence: "Intelligence",
			operations: "Operations",
		},
		chat: "Chat",
		overview: "Overview",
		workspaces: "Workspaces",
		providers: "Model Providers",
		models: "Model Management",
		subagents: "Subagents",
		memory: "Memory Browser",
		galaxy: "Code Galaxy",
		orbit: "Orbit",
		projects: "Projects",
		conversations: "Conversations",
		skills: "Skills",
		audit: "Audit",
		policy: "Policy",
		settings: "Settings",
	},
	shell: {
		brandSubtitle: "Memory System",
		primaryNav: "Primary navigation",
		workspace: "Workspace",
		selectWorkspace: "Select workspace",
		noWorkspaces: "— no workspaces —",
		commands: "Commands",
		openPalette: "Open command palette (Ctrl+K)",
		apiKeyActive: "API key active",
		noApiKey: "No API key",
		configureInSettings: "Configure in Settings",
		footer: "brainiak · local",
	},
	topbar: {
		openSearch: "Open search and commands (Ctrl+K)",
		gateway: "gateway",
		workspace: "workspace",
		auth: "auth",
		online: "online",
		offline: "offline",
		none: "none",
		configured: "configured",
		noKey: "no key",
	},
	palette: {
		title: "Command palette",
		placeholder: "Search pages, commands, symbols…",
		searchAria: "Search commands",
		noResults: "No results found.",
		groupSymbols: "Symbols & Files",
		groupPages: "Pages",
		groupActions: "Actions",
		toggleTheme: "Toggle theme",
		goSettings: "Go to Settings",
		goWorkspaces: "Go to Workspaces",
	},
	theme: {
		label: "Theme",
		dark: "Dark",
		light: "Light",
		system: "System",
		switch: "Switch theme (currently {{theme}})",
	},
	errorBoundary: {
		title: "Something went wrong",
		description:
			"The dashboard encountered an unexpected error. You can try again or check the technical details below.",
		retry: "Try Again",
		showTech: "Show technical details",
		hideTech: "Hide technical details",
	},
	notFound: {
		message:
			"This page does not exist. It may have moved during the UI consolidation.",
		goChat: "Go to Chat",
		status: "System Status",
	},
	settings: {
		language: "Language",
		languageHint: "The interface language. Stored locally on this device.",
	},
	searchModalTitle: "Search workspace",
	dark: "Dark",
	light: "Light",
	system: "System",
} as const;
