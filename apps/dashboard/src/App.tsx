import React, { lazy, memo, Suspense } from "react";
import { _apiKey, _keyInit } from "./api";
import type { NavPage } from "./constants/navigation";
import { usePersistedState } from "./hooks/usePersistedState";
import { useWorkspaceSync } from "./hooks/useWorkspaceSync";
import { AuthWarningBanner } from "./molecules/AuthWarningBanner";
import { GlobalSearch } from "./molecules/GlobalSearch";
import { ThemeToggle } from "./components/ThemeToggle";
import { Sidebar } from "./organisms/Sidebar";
import { TerminalPanel } from "./organisms/TerminalPanel";
import { useDashboardStore } from "./stores/useDashboardStore";
import { layoutStyles as s } from "./styles/layoutStyles";

// Lazy-loaded pages for code splitting
const OverviewPage = lazy(() => import("./pages/OverviewPage"));
const WorkspacesPage = lazy(() => import("./pages/WorkspacesPage"));
const ProvidersPage = lazy(() => import("./pages/ProvidersPage"));
const SubagentsPage = lazy(() => import("./pages/SubagentsPage"));
const ContextPackPage = lazy(() => import("./pages/ContextPackPage"));
const MemoryBrowserPage = lazy(() => import("./pages/MemoryBrowserPage"));
const GraphPage = lazy(() => import("./pages/GraphPage"));
const ProjectsPage = lazy(() => import("./pages/ProjectsPage"));
const ConversationsPage = lazy(() => import("./pages/ConversationsPage"));
const SkillsPage = lazy(() => import("./pages/SkillsPage"));
const EventMemoryPage = lazy(() => import("./pages/EventMemoryPage"));
const KnowledgePage = lazy(() => import("./pages/KnowledgePage"));
const TechStackPage = lazy(() => import("./pages/TechStackPage"));
const ApprovalQueuePage = lazy(() => import("./pages/ApprovalQueue"));
const BackupPage = lazy(() => import("./pages/BackupPage"));
const AuditPage = lazy(() => import("./pages/AuditPage"));
const SecurityPage = lazy(() => import("./pages/SecurityPage"));
const PolicyPage = lazy(() => import("./pages/PolicyPage"));
const SettingsPage = lazy(() => import("./pages/SettingsPage"));
const GatewayMetricsPage = lazy(() => import("./pages/GatewayMetricsPage"));

const PageFallback = memo(function PageFallback() {
	return (
		<div style={{ padding: 40, textAlign: "center", color: "var(--t3)" }}>
			<span style={{ fontSize: "0.85rem" }}>Loading…</span>
		</div>
	);
});

function PageContent({ page }: { page: NavPage }) {
	switch (page) {
		case "Overview":
			return <OverviewPage />;
		case "Workspaces":
			return <WorkspacesPage />;
		case "Model Providers":
			return <ProvidersPage />;
		case "Subagents":
			return <SubagentsPage />;
		case "Context Pack":
			return <ContextPackPage />;
		case "Memory Browser":
			return <MemoryBrowserPage />;
		case "Graph":
			return <GraphPage />;
		case "Projects":
			return <ProjectsPage />;
		case "Conversations":
			return <ConversationsPage />;
		case "Skills":
			return <SkillsPage />;
		case "Event Memory":
			return <EventMemoryPage />;
		case "Knowledge":
			return <KnowledgePage />;
		case "Tech Stack":
			return <TechStackPage />;
		case "Approval Queue":
			return <ApprovalQueuePage />;
		case "Backup":
			return <BackupPage />;
		case "Audit":
			return <AuditPage />;
		case "Security":
			return <SecurityPage />;
		case "Policy":
			return <PolicyPage />;
		case "Gateway Metrics":
			return <GatewayMetricsPage />;
		case "Settings":
			return (
				<SettingsPage
					onSaved={() => useDashboardStore.getState().setHasKey(!!_apiKey)}
				/>
			);
		default:
			return <OverviewPage />;
	}
}

export default function App() {
	const [page] = usePersistedState<NavPage>("brainiak:page", "Overview");
	const [, _setPage] = usePersistedState<NavPage>("brainiak:page", "Overview");
	const current = useDashboardStore((s) => s.currentWorkspace);
	const setHasKey = useDashboardStore((s) => s.setHasKey);

	// Keep zustand in sync with persisted page
	React.useEffect(() => {
		useDashboardStore.getState().setPage(page);
	}, [page]);

	// Workspace sync hook
	useWorkspaceSync();

	// Sync API key status
	React.useEffect(() => {
		_keyInit.then(() => setHasKey(!!_apiKey));
	}, [setHasKey]);

	return (
		<div style={s.root}>
			<AuthWarningBanner />
			<Sidebar />
			<main style={s.main}>
				<div
					style={{
						display: "flex",
						alignItems: "center",
						justifyContent: "space-between",
						padding: "6px 20px 6px 0",
						borderBottom: "1px solid var(--border)",
						marginBottom: 4,
					}}
				>
					<GlobalSearch />
					<ThemeToggle />
					<div
						style={{
							fontSize: "0.68rem",
							color: "var(--t3)",
							fontFamily: "'JetBrains Mono', monospace",
						}}
					>
						{current ? `ws: ${current}` : "no workspace"}
					</div>
				</div>
				<Suspense fallback={<PageFallback />}>
					<PageContent page={page} />
				</Suspense>
			</main>
			<TerminalPanel />
			<div
				aria-live="polite"
				aria-atomic="true"
				className="sr-only"
				id="announcements"
			/>
		</div>
	);
}
