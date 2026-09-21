import { memo } from "react";
import { Link, useLocation } from "react-router-dom";
import { BrainakMark } from "../atoms/BrainakMark";
import { Icons } from "../atoms/Icon";
import { NAV_SECTIONS, type NavPage } from "../constants/navigation";
import { useDashboardStore } from "../stores/useDashboardStore";
import { layoutStyles as s } from "../styles/layoutStyles";

function navPageToPath(label: NavPage): string {
  const map: Record<NavPage, string> = {
    Chat: "/",
    Overview: "/overview",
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
    <nav style={s.sidebar} aria-label="Primary">
      {/* Brand */}
      <div style={{ ...s.sidebarHead, paddingBottom: 14 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <BrainakMark />
          <div>
            <span
              style={{
                display: "block",
                fontSize: "0.88rem",
                fontWeight: 700,
                letterSpacing: "0.13em",
                color: "var(--accent)",
                textTransform: "uppercase",
                lineHeight: 1.2,
              }}
            >
              Brainiak
            </span>
            <span
              style={{
                fontSize: "0.58rem",
                color: "var(--t3)",
                letterSpacing: "0.16em",
                textTransform: "uppercase",
                fontWeight: 500,
                display: "block",
                marginTop: 2,
              }}
            >
              Memory System
            </span>
          </div>
        </div>
      </div>

      {/* Workspace selector */}
      <div style={{ padding: "2px 12px 10px" }}>
        <span
          style={{
            fontSize: "0.56rem",
            fontWeight: 600,
            letterSpacing: "0.12em",
            textTransform: "uppercase",
            color: "var(--t3)",
            display: "block",
            marginBottom: 4,
            padding: "0 2px",
          }}
        >
          Workspace
        </span>
        <select
          aria-label="Select workspace"
          className="field"
          style={{
            width: "100%",
            fontSize: "0.72rem",
            padding: "6px 8px",
            borderRadius: 7,
            borderColor: "var(--border)",
            background: "var(--bg)",
            cursor: "pointer",
          }}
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

      {/* Command palette hint */}
      <div style={{ padding: "0 12px 6px" }}>
        <button
          type="button"
          onClick={() => window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }))}
          aria-label="Open command palette (Ctrl+K)"
          style={{
            width: "100%",
            borderRadius: 7,
            border: "1px solid var(--border)",
            background: "var(--bg)",
            color: "var(--t3)",
            fontSize: "0.72rem",
            padding: "6px 10px",
            display: "flex",
            alignItems: "center",
            gap: 8,
            cursor: "pointer",
            transition: "border-color .15s, background .15s, color .15s",
          }}
        >
          <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" style={{ flexShrink: 0 }}>
            <circle cx="7" cy="7" r="4.5" />
            <line x1="10.5" y1="10.5" x2="14" y2="14" />
          </svg>
          <span style={{ flex: 1, textAlign: "left" }}>Commands</span>
          <span
            style={{
              padding: "1px 5px",
              border: "1px solid var(--border)",
              borderRadius: 4,
              fontSize: "0.56rem",
              fontFamily: "'JetBrains Mono', monospace",
              color: "var(--t3)",
              background: "var(--surface-hi)",
              flexShrink: 0,
            }}
          >
            Ctrl K
          </span>
        </button>
      </div>

      {/* Nav sections */}
      <div style={s.navScroll}>
        {NAV_SECTIONS.map(({ heading, pages }) => (
          <div key={heading}>
            <div
              style={{
                padding: "12px 16px 4px",
                fontSize: "0.57rem",
                fontWeight: 700,
                letterSpacing: "0.14em",
                textTransform: "uppercase",
                color: "var(--t3)",
                display: "flex",
                alignItems: "center",
                gap: 8,
              }}
            >
              <span style={{ width: 10, height: 1, background: "var(--border-hi)", flexShrink: 0 }} />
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
                  style={{
                    position: "relative",
                    borderRadius: 7,
                    margin: "1px 8px",
                    padding: "6px 10px",
                    width: "auto",
                  }}
                >
                  {isActive && (
                    <span
                      style={{
                        position: "absolute",
                        left: -8,
                        top: "50%",
                        transform: "translateY(-50%)",
                        width: 3,
                        height: 18,
                        borderRadius: 2,
                        background: "var(--accent)",
                        boxShadow: "0 0 8px oklch(68% 0.11 152 / 0.6)",
                      }}
                    />
                  )}
                  {Ic && <Ic />}
                  {label}
                </Link>
              );
            })}
          </div>
        ))}
      </div>

      {/* Footer — API status */}
      <div style={s.sidebarFoot}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 8,
            fontSize: "0.7rem",
            fontWeight: 500,
            color: hasKey ? "var(--accent)" : "var(--danger)",
            letterSpacing: "0.04em",
          }}
        >
          <span className={`dot ${hasKey ? "dot-g dot-live" : "dot-r"}`} />
          {hasKey ? "API key active" : "No API key"}
        </div>
        {!hasKey && (
          <div style={{ color: "var(--t3)", fontSize: "0.65rem", marginTop: 3 }}>
            Configure in Settings
          </div>
        )}
        <div
          style={{
            marginTop: 10,
            paddingTop: 8,
            borderTop: "1px solid var(--border)",
            display: "flex",
            alignItems: "center",
            gap: 6,
            color: "var(--t3)",
            fontSize: "0.6rem",
            fontFamily: "'JetBrains Mono', monospace",
          }}
        >
          <span style={{ color: "var(--accent)", fontWeight: 600 }}>●</span>
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            brainiak · local
          </span>
        </div>
      </div>
    </nav>
  );
});
