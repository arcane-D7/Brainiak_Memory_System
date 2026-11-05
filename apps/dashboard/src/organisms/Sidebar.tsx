import { memo } from "react";
import { useTranslation } from "react-i18next";
import { Link, useLocation } from "react-router-dom";
import { Menu } from "lucide-react";
import { BrainakMark } from "../atoms/BrainakMark";
import { Icons } from "../atoms/Icon";
import {
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "../components/ui/sheet";
import {
  NAV_SECTIONS,
  type NavPage,
  navLabelKey,
  navSectionKey,
} from "../constants/navigation";
import { useDashboardStore } from "../stores/useDashboardStore";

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
    Marketplace: "/marketplace",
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

function SidebarContents({ onNavigate }: { onNavigate?: () => void }) {
  const { t } = useTranslation();
  const location = useLocation();
  const page = useDashboardStore((s) => s.page);
  const setPage = useDashboardStore((s) => s.setPage);
  const workspaces = useDashboardStore((s) => s.workspaces);
  const current = useDashboardStore((s) => s.currentWorkspace);
  const setCurrent = useDashboardStore((s) => s.setCurrentWorkspace);
  const hasKey = useDashboardStore((s) => s.hasKey);

  return (
    <div className="flex h-full flex-col overflow-hidden bg-sidebar" aria-label={t("shell.primaryNav")}>
      {/* Brand */}
      <div className="border-b border-border px-4 pt-5 pb-3.5">
        <div className="flex items-center gap-2.5">
          <BrainakMark />
          <div>
            <span className="block text-[0.88rem] font-bold tracking-[0.13em] text-primary uppercase leading-tight">
              Brainiak
            </span>
            <span className="text-[0.58rem] text-[var(--t3)] tracking-[0.16em] uppercase font-medium block mt-0.5">
              {t("shell.brandSubtitle")}
            </span>
          </div>
        </div>
      </div>

      {/* Workspace selector */}
      <div className="pt-0.5 px-3 pb-2.5">
        <span className="text-[0.56rem] font-semibold tracking-[0.12em] uppercase text-[var(--t3)] block mb-1 px-0.5 py-0">
          {t("shell.workspace")}
        </span>
        <select
aria-label={t("shell.selectWorkspace")}
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full text-[0.72rem] px-2 py-1.5 rounded-[7px] border-[var(--border)] bg-background cursor-pointer" value={current}
onChange={(e) => setCurrent(e.target.value)}
        >
          {workspaces.length === 0 && <option value="">{t("shell.noWorkspaces")}</option>}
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
aria-label={t("shell.openPalette")} className="w-full rounded-[7px] border bg-background text-[var(--t3)] text-[0.72rem] px-2.5 py-1.5 flex items-center gap-2 cursor-pointer transition-colors">
          <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" className="shrink-0">
            <circle cx="7" cy="7" r="4.5" />
            <line x1="10.5" y1="10.5" x2="14" y2="14" />
          </svg>
          <span className="flex-1 text-left">{t("shell.commands")}</span>
          <span className="shrink-0 rounded border border-border bg-muted px-[5px] py-px font-mono text-[0.56rem] text-[var(--t3)]">
            Ctrl K
          </span>
        </button>
      </div>

      {/* Nav sections */}
      <div className="flex-1 overflow-y-auto py-2">
        {NAV_SECTIONS.map(({ heading, pages }) => (
          <div key={heading}>
            <div className="flex items-center gap-2 px-4 pt-3 pb-1 text-[0.57rem] font-bold tracking-[0.14em] uppercase text-[var(--t3)]">
              <span className="h-px w-2.5 shrink-0 bg-[var(--border-hi)]" />
              {t(navSectionKey(heading), heading)}
            </div>
            {pages.map((label: NavPage) => {
              const Ic = Icons[label];
              const path = navPageToPath(label);
              const isActive = location.pathname === path;
              const key = navLabelKey(label);
              return (
                <Link
                  key={label}
                  to={path}
                  className={`relative mx-2 my-px flex min-h-10 w-auto items-center gap-2 rounded-md px-2.5 py-1.5 text-sm font-medium text-[var(--t2)] transition-colors hover:bg-[var(--surface-hi)] hover:text-[var(--t1)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${isActive ? "bg-[color-mix(in_oklch,var(--accent)_10%,var(--surface))] text-[var(--accent)]" : ""}`}
                  onClick={() => {
                    setPage(label);
                    onNavigate?.();
                  }}
                >
                  {isActive && (
                    <span className="absolute -left-2 top-1/2 h-[18px] w-[3px] -translate-y-1/2 rounded-sm bg-primary shadow-[0_0_8px_oklch(68%_0.11_152_/_0.6)]" />
                  )}
                  {Ic && <Ic />}
                  {key ? t(key, label) : label}
                </Link>
              );
            })}
          </div>
        ))}
      </div>

      {/* Footer — API status */}
      <div className="border-t border-border px-4 py-3">
        <div
          className={`flex items-center gap-2 text-[0.7rem] font-medium tracking-[0.04em] ${hasKey ? "text-primary" : "text-destructive"}`}
        >
          <span className={`inline-block size-1.5 shrink-0 rounded-full align-middle ${hasKey ? "bg-primary shadow-[0_0_5px_oklch(68%_0.11_152/0.5)] animate-[pulse-glow_2.8s_ease-in-out_infinite]" : "bg-destructive"}`} />
          {hasKey ? t("shell.apiKeyActive") : t("shell.noApiKey")}
        </div>
        {!hasKey && (
          <div className="text-[var(--t3)] text-[0.65rem] mt-[3px]">
            {t("shell.configureInSettings")}
          </div>
        )}
        <div className="mt-2.5 pt-2 border-t flex items-center gap-1.5 text-[var(--t3)] text-[0.6rem] font-mono">
          <span className="text-primary font-semibold">●</span>
          <span className="overflow-hidden text-ellipsis whitespace-nowrap">
            {t("shell.footer")}
          </span>
        </div>
      </div>
    </div>
  );
}

export const Sidebar = memo(function Sidebar() {
  const { t } = useTranslation();

  return (
    <>
      <nav className="hidden h-screen w-56 shrink-0 flex-col overflow-hidden border-r border-border bg-sidebar md:flex" aria-label={t("shell.primaryNav")}>
        <SidebarContents />
      </nav>
      <div className="fixed left-3 top-2 z-50 md:hidden">
        <Sheet>
          <SheetTrigger asChild>
            <button
              type="button"
              aria-label={t("shell.openNavigation")}
              className="inline-flex size-10 items-center justify-center rounded-md border border-border bg-background text-foreground shadow-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              <Menu className="size-5" aria-hidden="true" />
            </button>
          </SheetTrigger>
          <SheetContent side="left" className="w-[min(86vw,18rem)] p-0">
            <SheetHeader className="sr-only">
              <SheetTitle>{t("shell.primaryNav")}</SheetTitle>
            </SheetHeader>
            <SidebarContents />
          </SheetContent>
        </Sheet>
      </div>
    </>
  );
});
