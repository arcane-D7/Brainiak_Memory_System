import React, { lazy, memo, Suspense } from "react";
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
import { layoutStyles as s } from "./styles/layoutStyles";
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
    <div style={{ padding: "20px 4px" }} aria-label="Loading page">
      {/* Skeleton header */}
      <div
        style={{
          width: 40,
          height: 10,
          borderRadius: 4,
          background: "var(--border)",
          marginBottom: 10,
          animation: "skelPulse 1.4s ease-in-out infinite",
        }}
      />
      <div
        style={{
          width: 180,
          height: 24,
          borderRadius: 6,
          background: "var(--border)",
          marginBottom: 22,
          animation: "skelPulse 1.4s ease-in-out infinite 120ms",
        }}
      />
      {/* Skeleton cards */}
      {[0, 1, 2].map((i) => (
        <div
          key={i}
          style={{
            background: "var(--surface)",
            border: "1px solid var(--border)",
            borderRadius: 10,
            padding: 20,
            marginBottom: 12,
            animation: "skelPulse 1.4s ease-in-out infinite",
            animationDelay: `${i * 160}ms`,
          }}
        >
          <div
            style={{
              width: "30%",
              height: 12,
              borderRadius: 4,
              background: "var(--border)",
              marginBottom: 14,
            }}
          />
          <div
            style={{
              width: "88%",
              height: 10,
              borderRadius: 4,
              background: "var(--border)",
              marginBottom: 8,
              opacity: 0.7,
            }}
          />
          <div
            style={{
              width: "72%",
              height: 10,
              borderRadius: 4,
              background: "var(--border)",
              opacity: 0.5,
            }}
          />
        </div>
      ))}
    </div>
  );
});

function AppLayout() {
  const current = useDashboardStore((s) => s.currentWorkspace);
  const setHasKey = useDashboardStore((s) => s.setHasKey);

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

  // Sync API key status
  React.useEffect(() => {
    _keyInit.then(() => setHasKey(!!_apiKey));
  }, [setHasKey]);

  return (
    <div style={s.root}>
      <AuthWarningBanner />
      <Sidebar />
      <div style={{ display: "flex", flexDirection: "column", flex: 1, minWidth: 0 }}>
        <TopBar />
        <main style={s.main}>
          {workspaceSync.error && (
            <div className="msg-err" role="alert">
              Unable to load workspaces: {workspaceSync.error}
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
