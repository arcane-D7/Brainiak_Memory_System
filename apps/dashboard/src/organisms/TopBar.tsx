import { memo, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { GlobalSearch } from "../molecules/GlobalSearch";
import { ThemeToggle } from "../components/ThemeToggle";
import { useDashboardStore } from "../stores/useDashboardStore";
import { api } from "../api";

function useGatewayHealth() {
  const [state, setState] = useState<"ok" | "down" | "unknown">("unknown");
  useEffect(() => {
    let alive = true;
    const check = async () => {
      try {
        const r = await api.health();
        if (alive) setState(r?.status === "ok" ? "ok" : "down");
      } catch {
        if (alive) setState("down");
      }
    };
    check();
    const t = window.setInterval(check, 30000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, []);
  return state;
}

export const TopBar = memo(function TopBar() {
  const current = useDashboardStore((s) => s.currentWorkspace);
  const hasKey = useDashboardStore((s) => s.hasKey);
  const health = useGatewayHealth();
  const navigate = useNavigate();

  const status = [
    {
      label: "gateway",
      ok: health === "ok",
      state: health === "unknown" ? "…" : health === "ok" ? "online" : "offline",
      color: health === "ok" ? "var(--accent)" : health === "down" ? "var(--danger)" : "var(--t3)",
      onClick: () => navigate("/gateway-metrics"),
    },
    {
      label: "workspace",
      ok: !!current,
      state: current || "none",
      color: current ? "var(--cyan)" : "var(--t3)",
      onClick: () => navigate("/workspaces"),
    },
    {
      label: "auth",
      ok: hasKey,
      state: hasKey ? "configured" : "no key",
      color: hasKey ? "var(--violet)" : "var(--amber)",
      onClick: () => navigate("/settings"),
    },
  ];

  return (
    <header
      style={{
        display: "flex",
        alignItems: "center",
        gap: 14,
        padding: "0 20px",
        height: 52,
        borderBottom: "1px solid var(--border)",
        background: "color-mix(in oklch, var(--surface) 72%, transparent)",
        backdropFilter: "blur(12px)",
        WebkitBackdropFilter: "blur(12px)",
        flexShrink: 0,
      }}
    >
      <div style={{ flex: 1, minWidth: 0 }}>
        <GlobalSearch />
      </div>

      <div
        role="status"
        aria-label="System status"
        style={{ display: "flex", alignItems: "center", gap: 2 }}
      >
        {status.map((s) => (
          <button
            key={s.label}
            type="button"
            onClick={s.onClick}
            title={`${s.label}: ${s.state} (click to open)`}
            style={{
              display: "flex",
              alignItems: "center",
              gap: 7,
              padding: "5px 10px",
              borderRadius: 6,
              background: "transparent",
              border: "1px solid transparent",
              cursor: "pointer",
              fontFamily: "inherit",
              color: "var(--t2)",
              transition: "background .15s, border-color .15s",
            }}
          >
            <span
              style={{
                width: 6,
                height: 6,
                borderRadius: "50%",
                background: s.color,
                boxShadow: `0 0 6px ${s.color}`,
                flexShrink: 0,
              }}
            />
            <span style={{ fontSize: "0.6rem", fontWeight: 600, letterSpacing: "0.1em", textTransform: "uppercase", color: "var(--t3)" }}>
              {s.label}
            </span>
            <span style={{ fontSize: "0.72rem", fontWeight: 600, color: s.color, maxWidth: 140, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {s.state}
            </span>
          </button>
        ))}
      </div>

      <ThemeToggle />
    </header>
  );
});
