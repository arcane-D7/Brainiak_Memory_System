import React, { lazy, memo, Suspense } from "react";
import { useTranslation } from "react-i18next";
import { BrowserRouter, Routes, Route, Navigate } from "react-router-dom";
import { _apiKey, _keyInit } from "./api";
import type { NavPage } from "./constants/navigation";
import { usePersistedState } from "./hooks/usePersistedState";
import { useWorkspaceSync } from "./hooks/useWorkspaceSync";
import { AuthWarningBanner } from "./molecules/AuthWarningBanner";
import { ThemeToggle } from "./components/ThemeToggle";
import { Sidebar } from "./organisms/Sidebar";
import { TopBar } from "./organisms/TopBar";
import { CommandPalette } from "./organisms/CommandPalette";
import { TerminalPanel } from "./organisms/TerminalPanel";
import { useDashboardStore } from "./stores/useDashboardStore";
import { ErrorBoundary } from "./ErrorBoundary";
import { loadResolvedViews, type ResolvedViews } from "./shell/viewHost";
import { DeclarativeViewRenderer } from "./shell/DeclarativeViewRenderer";

// Lazy-loaded pages for code splitting
const ChatHomePage = lazy(() => import("./pages/ChatHomePage"));
const OverviewPage = lazy(() => import("./pages/OverviewPage"));
const NotFoundPage = lazy(() => import("./pages/NotFoundPage"));
// Dev-only theme parity page (S92-002) — never linked from navigation.
const DevThemePage = lazy(() => import("./pages/DevThemePage"));
// Dev-only primitive gallery (S93-010) — visual regression baseline.
const DevGalleryPage = lazy(() => import("./pages/DevGalleryPage"));
const WorkspacesPage = lazy(() => import("./pages/WorkspacesPage"));
const ProvidersPage = lazy(() => import("./pages/ProvidersPage"));
const ModelManagementPage = lazy(() => import("./pages/ModelManagementPage"));
const SubagentsPage = lazy(() => import("./pages/SubagentsPage"));
const ContextPackPage = lazy(() => import("./pages/ContextPackPage"));
const MemoryBrowserPage = lazy(() => import("./pages/MemoryBrowserPage"));
const Graph3DPage = lazy(() => import("./pages/Graph3DPage"));
const OrbitPage = lazy(() => import("./pages/OrbitPage"));
const GatewayMetricsPage = lazy(() => import("./pages/GatewayMetricsPage"));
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
const PageFallback = memo(function PageFallback() {
  return (
    <div className="px-1 py-5" aria-label="Loading page">
      {/* Skeleton header */}
      <div className="mb-2.5 h-2.5 w-10 rounded bg-border [animation:skelPulse_1.4s_ease-in-out_infinite]" />
      <div className="mb-[22px] h-6 w-45 rounded-md bg-border [animation:skelPulse_1.4s_ease-in-out_infinite_120ms]" />
      {/* Skeleton cards */}
      {[0, 1, 2].map((i) => (
        <div
          key={i}
          className={`mb-3 rounded-[10px] border border-border bg-card p-5 [animation:skelPulse_1.4s_ease-in-out_infinite]${i === 0 ? "[animation-delay:0ms]" : i === 1 ? "[animation-delay:160ms]" : "[animation-delay:320ms]"}`}
        >
          <div className="mb-3.5 h-3 w-[30%] rounded bg-border" />
          <div className="mb-2 h-2.5 w-[88%] rounded bg-border opacity-70" />
          <div className="h-2.5 w-[72%] rounded bg-border opacity-50" />
        </div>
      ))}
    </div>
  );
});

function AppLayout() {
  const { t } = useTranslation();
  const current = useDashboardStore((s) => s.currentWorkspace);
  const setHasKey = useDashboardStore((s) => s.setHasKey);
  const [dismissedWorkspaceError, setDismissedWorkspaceError] = React.useState(false);

  // P8 plugin host: resolved views render dynamically so the shell does not
  // need to know about plugin pages ahead of time (audit §P8). Failure is
  // silent — the core routes below keep working without the views API.
  const [pluginViews, setPluginViews] = React.useState<ResolvedViews | null>(null);
  React.useEffect(() => {
    let cancelled = false;
    _keyInit
      .then(() => loadResolvedViews("", _apiKey ?? ""))
      .then((resolved) => {
        if (!cancelled && resolved.views.length > 0) setPluginViews(resolved);
      })
      .catch(() => {
        /* views API unavailable — core routes only */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // Keep zustand page in sync with the persisted setting (used by sidebar active state)
  const [page] = usePersistedState<NavPage>("brainiak:page", "Chat");
  React.useEffect(() => {
    useDashboardStore.getState().setPage(page);
  }, [page]);

  // Workspace sync hook
  const workspaceSync = useWorkspaceSync();

  React.useEffect(() => {
    setDismissedWorkspaceError(false);
  }, [workspaceSync.error]);

  // Sync API key status
  React.useEffect(() => {
    _keyInit.then(() => setHasKey(!!_apiKey));
  }, [setHasKey]);

  return (
    <div className="flex h-screen overflow-hidden">
      <AuthWarningBanner />
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        <main className="min-w-0 flex-1 overflow-auto px-4 py-5 sm:px-6 sm:py-6 lg:px-8 lg:py-7">
          {workspaceSync.error && !dismissedWorkspaceError && (
            <div className="mb-4 flex flex-col gap-3 rounded-lg border border-destructive/30 bg-destructive/10 px-4 py-3 text-sm text-destructive sm:flex-row sm:items-center sm:justify-between" role="alert">
              <div>
                <p className="font-medium">{t("connection.offlineTitle")}</p>
                <p className="mt-1 text-xs text-destructive/80">{t("connection.offlineDescription")}</p>
              </div>
              <div className="flex shrink-0 gap-2">
                <button
                  type="button"
                  className="min-h-9 rounded-md border border-destructive/30 px-3 text-xs font-semibold hover:bg-destructive/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  onClick={workspaceSync.refreshWorkspaces}
                >
                  {t("connection.retry")}
                </button>
                <button
                  type="button"
                  className="min-h-9 rounded-md px-3 text-xs font-semibold hover:bg-destructive/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  onClick={() => setDismissedWorkspaceError(true)}
                >
                  {t("connection.dismiss")}
                </button>
              </div>
            </div>
          )}
          <Suspense fallback={<PageFallback />}>
            <Routes>
              <Route path="/" element={<ChatHomePage />} />
              <Route path="/overview" element={<OverviewPage />} />
              {/* Dev-only: token parity proof (S92-002) */}
              <Route path="/dev/theme" element={<DevThemePage />} />
              {/* Dev-only: primitive gallery baseline (S93-010) */}
              <Route path="/dev/gallery" element={<DevGalleryPage />} />
              <Route path="/workspaces" element={<WorkspacesPage />} />
              <Route path="/providers" element={<ProvidersPage />} />
              <Route path="/models" element={<ModelManagementPage />} />
              <Route path="/subagents" element={<SubagentsPage />} />
              <Route path="/context-pack" element={<ContextPackPage />} />
              <Route path="/memory" element={<MemoryBrowserPage />} />
              <Route path="/galaxy" element={<Graph3DPage />} />
              <Route path="/orbit" element={<OrbitPage />} />
              <Route path="/projects" element={<ProjectsPage />} />
              <Route path="/conversations" element={<ConversationsPage />} />
              <Route path="/skills" element={<SkillsPage />} />
              <Route path="/event-memory" element={<EventMemoryPage />} />
              <Route path="/knowledge" element={<KnowledgePage />} />
              <Route path="/tech-stack" element={<TechStackPage />} />
              <Route path="/approval-queue" element={<ApprovalQueuePage />} />
              <Route path="/backup" element={<BackupPage />} />
              <Route path="/audit" element={<AuditPage />} />
              <Route path="/security" element={<SecurityPage />} />
              <Route path="/policy" element={<PolicyPage />} />
              <Route path="/gateway-metrics" element={<GatewayMetricsPage />} />
              {/* P8 plugin-host routes: declarative views rendered dynamically */}
              {pluginViews?.views.map((v) => (
                <Route
                  key={v.id}
                  path={v.route}
                  element={
                    <DeclarativeViewRenderer
                      view={v}
                      base=""
                      apiKey={_apiKey ?? ""}
                    />
                  }
                />
              ))}
              <Route
                path="/settings"
                element={
                  <SettingsPage onSaved={() => useDashboardStore.getState().setHasKey(!!_apiKey)} />
                }
              />
              <Route path="*" element={<NotFoundPage />} />
              {/* P7 consolidation redirects (audit §16.3 rule 7): legacy routes
                  forward to successor surfaces for >= 2 releases. */}
              <Route path="/providers" element={<Navigate to="/models" replace />} />
              <Route path="/context-pack" element={<Navigate to="/memory" replace />} />
              <Route path="/event-memory" element={<Navigate to="/memory" replace />} />
              <Route path="/knowledge" element={<Navigate to="/memory" replace />} />
              <Route path="/tech-stack" element={<Navigate to="/projects" replace />} />
              <Route path="/approval-queue" element={<Navigate to="/policy" replace />} />
              <Route path="/backup" element={<Navigate to="/audit" replace />} />
              <Route path="/security" element={<Navigate to="/audit" replace />} />
              <Route path="/gateway-metrics" element={<Navigate to="/audit" replace />} />
            </Routes>
          </Suspense>
        </main>
      </div>
      <TerminalPanel />
      <CommandPalette />
      <div aria-live="polite" aria-atomic="true" className="sr-only" id="announcements" />
    </div>
  );
}

export default function App() {
  return (
    <ErrorBoundary>
      <BrowserRouter>
        <AppLayout />
      </BrowserRouter>
    </ErrorBoundary>
  );
}
