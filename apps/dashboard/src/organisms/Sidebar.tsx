import { memo } from "react";
import { cn } from "@/lib/utils";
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
        <div className="flex items-center gap-2.5">
          <BrainakMark />
          <div>
            <span className="block text-[0.055rem] font-bold tracking-[0.13em] text-primary uppercase leading-tight">
              Brainiak
            </span>
            <span className="text-[0.036rem] text-[var(--t3)] tracking-[0.16em] uppercase font-medium block mt-0.5">
              Memory System
            </span>
          </div>
        </div>
      </div>

      {/* Workspace selector */}
      <div className="pt-0.5 px-3 pb-2.5">
        <span className="text-[0.035rem] font-semibold tracking-[0.12em] uppercase text-[var(--t3)] block mb-1 px-0.5 py-0">
          Workspace
        </span>
        <select
aria-label="Select workspace"
className="field w-full text-[0.045rem] px-2 py-1.5 rounded-[7px] border-[var(--border)] bg-background cursor-pointer" value={current}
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
      <div className="pt-0 px-3 pb-1.5">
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
          <span className="flex-1 text-left">Commands</span>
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
            <div className="pt-3 px-4 pb-1 text-[0.036rem] font-bold tracking-[0.14em] uppercase text-[var(--t3)] flex items-center gap-2">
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
className={cn(`nav-item${isActive ? " active" : ""}`, "relative rounded-[7px] m-[1px] px-2.5 py-1.5 w-auto")}
onClick={() => setPage(label)}  >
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
          <div className="text-[var(--t3)] text-[0.041rem] mt-[3px]">
            Configure in Settings
          </div>
        )}
        <div className="mt-2.5 pt-2 border-t flex items-center gap-1.5 text-[var(--t3)] text-[0.037rem] font-mono">
          <span className="text-primary font-semibold">●</span>
          <span className="overflow-hidden text-ellipsis whitespace-nowrap">
            brainiak · local
          </span>
        </div>
      </div>
    </nav>
  );
});
