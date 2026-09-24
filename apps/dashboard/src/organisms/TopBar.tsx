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
      tone: health === "ok" ? "primary" : health === "down" ? "danger" : "muted",
      onClick: () => navigate("/gateway-metrics"),
    },
    {
      id: "workspace",
      label: t("topbar.workspace"),
      ok: !!current,
      state: current || t("topbar.none"),
      tone: current ? "cyan" : "muted",
      onClick: () => navigate("/workspaces"),
    },
    {
      id: "auth",
      label: t("topbar.auth"),
      ok: hasKey,
      state: hasKey ? t("topbar.configured") : t("topbar.noKey"),
      tone: hasKey ? "violet" : "amber",
      onClick: () => navigate("/settings"),
    },
  ];

  return (
    <header className="flex min-h-[52px] shrink-0 items-center gap-2 border-b border-border bg-background/95 px-3 pl-14 backdrop-blur-[12px] sm:gap-3 sm:px-5 sm:pl-5">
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
        className="flex h-9 min-w-0 max-w-[420px] flex-1 cursor-pointer items-center gap-2 rounded-md border border-border bg-background px-2.5 text-[0.78rem] text-[var(--t3)] transition-colors hover:border-[var(--border-hi)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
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
        <span className="hidden flex-1 truncate text-left sm:block">{t("palette.placeholder")}</span>
        <span className="sr-only sm:hidden">{t("palette.searchAria")}</span>
        <span className="hidden shrink-0 rounded border border-border bg-muted px-[5px] py-px font-mono text-[0.6rem] sm:block">
          Ctrl K
        </span>
      </button>

      <div
role="status"
aria-label={t("topbar.systemStatus")} className="ml-auto flex items-center gap-0.5">
        {status.map((s) => (
          <button
key={s.id}
type="button"
onClick={s.onClick}
title={`${s.label}: ${s.state} (click to open)`} className="flex min-h-9 items-center gap-1.5 rounded-md border border-transparent bg-transparent px-2 text-muted-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring sm:gap-[7px] sm:px-[10px]">
            <span
              className={`size-1.5 shrink-0 rounded-full shadow-[0_0_6px_currentColor] ${
                s.tone === "primary"
                  ? "bg-primary text-primary"
                  : s.tone === "danger"
                    ? "bg-destructive text-destructive"
                    : s.tone === "cyan"
                      ? "bg-cyan text-cyan"
                      : s.tone === "violet"
                        ? "bg-violet text-violet"
                        : s.tone === "amber"
                          ? "bg-amber text-amber"
                          : "bg-muted-foreground text-muted-foreground"
              }`}
            />
            <span className="hidden text-[0.6rem] font-semibold tracking-[0.1em] uppercase text-[var(--t3)] sm:inline">
              {s.label}
            </span>
            <span
              className={`max-w-[72px] overflow-hidden text-ellipsis whitespace-nowrap text-[0.68rem] font-semibold sm:max-w-[140px] sm:text-[0.72rem] ${
                s.tone === "primary"
                  ? "text-primary"
                  : s.tone === "danger"
                    ? "text-destructive"
                    : s.tone === "cyan"
                      ? "text-cyan"
                      : s.tone === "violet"
                        ? "text-violet"
                        : s.tone === "amber"
                          ? "text-amber"
                          : "text-muted-foreground"
              }`}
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
