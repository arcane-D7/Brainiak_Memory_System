import { memo } from "react";
import { Link, useLocation } from "react-router-dom";
import { BrainakMark } from "../atoms/BrainakMark";
import { Icons } from "../atoms/Icon";
import { NAV_SECTIONS, type NavPage } from "../constants/navigation";
import { useDashboardStore } from "../stores/useDashboardStore";
import { layoutStyles as s } from "../styles/layoutStyles";

function navPageToPath(label: NavPage): string {
  const map: Record<NavPage, string> = {
    Overview: "/",
    Workspaces: "/workspaces",
    "Model Providers": "/providers",
    "Model Management": "/models",
    Subagents: "/subagents",
    "Context Pack": "/context-pack",
    "Memory Browser": "/memory",
    "Code Galaxy": "/galaxy",
    Orbit: "/orbit",
    Projects: "/projects",
    Conversations: "/conversations",
    Skills: "/skills",
    "Event Memory": "/event-memory",
    Knowledge: "/knowledge",
    "Tech Stack": "/tech-stack",
    "Approval Queue": "/approval-queue",
    Backup: "/backup",
    Audit: "/audit",
    Security: "/security",
    Policy: "/policy",
    "Gateway Metrics": "/gateway-metrics",
    Settings: "/settings",
  };
  return map[label];
}

export const Sidebar = memo(function Sidebar() {
  const location = useLocation();
  const page = useDashboardStore((s) => s.page);
  const setPage = useDashboardStore((s) => s.setPage);
  const workspaces = useDashboardStore((s) => s.workspaces);
  const current = useDashboardStore((s) => s.currentWorkspace);
  const setCurrent = useDashboardStore((s) => s.setCurrentWorkspace);
  const hasKey = useDashboardStore((s) => s.hasKey);

  return (
    <nav style={s.sidebar}>
      <div style={s.sidebarHead}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 10,
            marginBottom: 5,
          }}
        >
          <BrainakMark />
          <span
            style={{
              fontSize: "0.92rem",
              fontWeight: 700,
              letterSpacing: "0.13em",
              color: "var(--accent)",
              textTransform: "uppercase",
            }}
          >
            Brainiak
          </span>
        </div>
        <div
          style={{
            fontSize: "0.59rem",
            color: "var(--t3)",
            letterSpacing: "0.15em",
            textTransform: "uppercase",
            fontWeight: 500,
            paddingLeft: 32,
          }}
        >
          Memory System
        </div>
      </div>

      <div style={{ padding: "8px 12px" }}>
        <select
          aria-label="Select workspace"
          className="field"
          style={{ width: "100%", fontSize: "0.72rem", padding: "4px 8px" }}
          value={current}
          onChange={(e) => setCurrent(e.target.value)}
        >
          {workspaces.length === 0 && <option value="">— no workspaces —</option>}
          {workspaces.map((w) => (
            <option key={w.id} value={w.id}>
              {w.name || w.id}
            </option>
          ))}
        </select>
      </div>

      <div style={s.navScroll}>
        {NAV_SECTIONS.map(({ heading, pages }) => (
          <div key={heading}>
            <div
              style={{
                padding: "10px 16px 3px",
                fontSize: "0.59rem",
                fontWeight: 600,
                letterSpacing: "0.13em",
                textTransform: "uppercase",
                color: "var(--t3)",
              }}
            >
              {heading}
            </div>
            {pages.map((label: NavPage) => {
              const Ic = Icons[label];
              const path = navPageToPath(label);
              const isActive = location.pathname === path;
              return (
                <Link
                  key={label}
                  to={path}
                  className={`nav-item${isActive ? " active" : ""}`}
                  onClick={() => setPage(label)}
                >
                  {Ic && <Ic />}
                  {label}
                </Link>
              );
            })}
          </div>
        ))}
      </div>

      <div style={s.sidebarFoot}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 7,
            fontSize: "0.72rem",
            fontWeight: 500,
            color: hasKey ? "var(--accent)" : "var(--danger)",
            letterSpacing: "0.04em",
          }}
        >
          <span className={`dot ${hasKey ? "dot-g dot-live" : "dot-r"}`} />
          {hasKey ? "API key active" : "No API key"}
        </div>
        {!hasKey && (
          <div style={{ color: "var(--t3)", fontSize: "0.67rem", marginTop: 3 }}>
            Configure in Settings
          </div>
        )}
      </div>
    </nav>
  );
});
