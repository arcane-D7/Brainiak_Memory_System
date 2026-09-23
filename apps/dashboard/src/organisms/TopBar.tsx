import { memo, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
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
  const { t } = useTranslation();
  const current = useDashboardStore((s) => s.currentWorkspace);
  const hasKey = useDashboardStore((s) => s.hasKey);
  const health = useGatewayHealth();
  const navigate = useNavigate();

  const status = [
    {
      id: "gateway",
      label: t("topbar.gateway"),
      ok: health === "ok",
      state:
        health === "unknown" ? "…" : health === "ok" ? t("topbar.online") : t("topbar.offline"),
      color: health === "ok" ? "var(--accent)" : health === "down" ? "var(--danger)" : "var(--t3)",
      onClick: () => navigate("/gateway-metrics"),
    },
    {
      id: "workspace",
      label: t("topbar.workspace"),
      ok: !!current,
      state: current || t("topbar.none"),
      color: current ? "var(--cyan)" : "var(--t3)",
      onClick: () => navigate("/workspaces"),
    },
    {
      id: "auth",
      label: t("topbar.auth"),
      ok: hasKey,
      state: hasKey ? t("topbar.configured") : t("topbar.noKey"),
      color: hasKey ? "var(--violet)" : "var(--amber)",
      onClick: () => navigate("/settings"),
    },
  ];

  return (
    <header className="flex h-[52px] shrink-0 items-center gap-3.5 border-b border-border bg-[color-mix(in_oklch,var(--surface)_72%,transparent)] px-5 backdrop-blur-[12px]">
      {/* S95-002: the search box is replaced by a palette trigger — symbols,
          files, pages and commands all live in one cmdk surface (Ctrl+K). */}
      <button
        type="button"
        onClick={() =>
          window.dispatchEvent(
            new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }),
          )
        }
        aria-label={t("topbar.openSearch")}
        className="flex h-8 min-w-0 max-w-[420px] flex-1 cursor-pointer items-center gap-2 rounded-md border border-border bg-background px-2.5 text-[0.78rem] text-[var(--t3)] transition-colors hover:border-[var(--border-hi)]"
      >
        <svg
          width="13"
          height="13"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.4"
          className="shrink-0"
        >
          <circle cx="7" cy="7" r="4.5" />
          <line x1="10.5" y1="10.5" x2="14" y2="14" />
        </svg>
        <span className="flex-1 text-left">{t("palette.placeholder")}</span>
        <span className="shrink-0 rounded border border-border bg-muted px-[5px] py-px font-mono text-[0.6rem]">
          Ctrl K
        </span>
      </button>

      <div
role="status"
aria-label="System status" className="flex items-center gap-0.5">
        {status.map((s) => (
          <button
key={s.id}
type="button"
onClick={s.onClick}
title={`${s.label}: ${s.state} (click to open)`} className="flex items-center gap-[7px] px-[10px] py-[5px] rounded-md bg-transparent border border-transparent cursor-pointer font-inherit text-muted-foreground transition-colors">
            <span
              className="size-1.5 shrink-0 rounded-full"
              style={{ background: s.color, boxShadow: `0 0 6px ${s.color}` }}
            />
            <span className="text-[0.6rem] font-semibold tracking-[0.1em] uppercase text-[var(--t3)]">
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
