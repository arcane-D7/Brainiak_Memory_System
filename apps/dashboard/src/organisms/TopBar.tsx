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
		<header className="flex h-[52px] shrink-0 items-center gap-3.5 border-b border-border bg-[color-mix(in_oklch,var(--surface)_72%,transparent)] px-5 backdrop-blur-[12px]">
			<div className="min-w-0 flex-1">
        <GlobalSearch />
      </div>

      <div
role="status"
aria-label="System status" className="flex items-center gap-0.5">
        {status.map((s) => (
          <button
            key={s.label}
            type="button"
            onClick={s.onClick}
            title={`${s.label}: ${s.state} (click to open)`}
            className="flex cursor-pointer items-center gap-1.5 rounded-md border border-transparent bg-transparent px-2.5 py-1.5 text-[var(--t2)] transition-[background,border-color] duration-150"
          >
            <span
              className="size-1.5 shrink-0 rounded-full"
              style={{ background: s.color, boxShadow: `0 0 6px ${s.color}` }}
            />
            <span className="text-[0.67rem] font-semibold tracking-[0.1em] uppercase text-[var(--t3)]">
              {s.label}
            </span>
            <span
              className="max-w-[140px] overflow-hidden text-ellipsis whitespace-nowrap text-[0.72rem] font-semibold"
              style={{ color: s.color }}
            >
              {s.state}
            </span>
          </button>
        ))}
      </div>

      <ThemeToggle />
    </header>
  );
});
