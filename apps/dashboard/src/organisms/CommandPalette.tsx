import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { NAV_SECTIONS, type NavPage } from "../constants/navigation";
import { useDashboardStore } from "../stores/useDashboardStore";

const RECENTS_KEY = "brainiak:palette-recents";

interface NavEntry {
  kind: "page";
  label: NavPage;
  path: string;
  section: string;
}

interface ActionEntry {
  kind: "action";
  label: string;
  section: string;
  hint: string;
  run: () => void;
}

type Entry = NavEntry | ActionEntry;

function navPath(label: NavPage): string {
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

function getRecents(): string[] {
  try {
    const raw = localStorage.getItem(RECENTS_KEY);
    return raw ? (JSON.parse(raw) as string[]).slice(0, 6) : [];
  } catch {
    return [];
  }
}

function pushRecent(label: string) {
  try {
    const next = [label, ...getRecents().filter((r) => r !== label)].slice(0, 6);
    localStorage.setItem(RECENTS_KEY, JSON.stringify(next));
  } catch {
    /* storage unavailable — recents are a nicety */
  }
}

// Simple fuzzy score: 0 = no match, >0 = score (higher is better)
function fuzzyScore(query: string, target: string): number {
  if (!query) return target.length === 0 ? 1 : 0;
  const q = query.toLowerCase();
  const t = target.toLowerCase();
  if (t === q) return 1000;
  if (t.startsWith(q)) return 500 + t.length;
  let qi = 0;
  let score = 0;
  let last = -2;
  for (let ti = 0; ti < t.length && qi < q.length; ti++) {
    if (t[ti] === q[qi]) {
      score += ti === last + 1 ? 3 : 1;
      last = ti;
      qi++;
    }
  }
  return qi === q.length ? score + 10 : 0;
}

export const CommandPalette = memo(function CommandPalette() {
  const navigate = useNavigate();
  const setPage = useDashboardStore((s) => s.setPage);
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [highlightedIndex, setHighlightedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const actions = useMemo<ActionEntry[]>(() => {
    const toggleTheme = () => {
      const root = document.documentElement;
      root.classList.toggle("light");
      localStorage.setItem("brainiak-theme", root.classList.contains("light") ? "light" : "dark");
    };
    return [
      { kind: "action", label: "Toggle theme", section: "Actions", hint: "dark/light", run: toggleTheme },
      {
        kind: "action",
        label: "Go to Settings",
        section: "Actions",
        hint: "config",
        run: () => navigate("/settings"),
      },
      {
        kind: "action",
        label: "Go to Workspaces",
        section: "Actions",
        hint: "manage",
        run: () => navigate("/workspaces"),
      },
    ];
  }, [navigate]);

  const entries = useMemo<Entry[]>(() => {
    const pages: Entry[] = NAV_SECTIONS.flatMap(({ heading, pages }) =>
      pages.map((label) => ({ kind: "page", label, path: navPath(label), section: heading })),
    );
    return [...pages, ...actions];
  }, [actions]);

  const results = useMemo(() => {
    if (!q.trim()) {
      const recents = getRecents();
      return [...entries].sort((a, b) => {
        const ar = recents.includes(a.label) ? 1 : 0;
        const br = recents.includes(b.label) ? 1 : 0;
        return br - ar;
      });
    }
    return entries
      .map((e) => ({ e, score: fuzzyScore(q, e.label) }))
      .filter((r) => r.score > 0)
      .sort((a, b) => b.score - a.score)
      .map((r) => r.e);
  }, [q, entries]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((o) => !o);
        setQ("");
        setHighlightedIndex(0);
      } else if (e.key === "Escape" && open) {
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  useEffect(() => {
    if (open) {
      requestAnimationFrame(() => inputRef.current?.focus());
      setHighlightedIndex(0);
    }
  }, [open]);

  const runEntry = useCallback(
    (entry: Entry | undefined) => {
      if (!entry) return;
      setOpen(false);
      if (entry.kind === "page") {
        pushRecent(entry.label);
        setPage(entry.label);
        navigate(entry.path);
      } else {
        entry.run();
      }
    },
    [navigate, setPage],
  );

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setHighlightedIndex((i) => Math.min(i + 1, results.length - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setHighlightedIndex((i) => Math.max(i - 1, 0));
      } else if (e.key === "Enter") {
        e.preventDefault();
        runEntry(results[highlightedIndex]);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, results, highlightedIndex, runEntry]);

  useEffect(() => {
    listRef.current
      ?.querySelector(`[data-index="${highlightedIndex}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [highlightedIndex]);

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setOpen(false);
      }}
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 1000,
        display: "flex",
        alignItems: "flex-start",
        justifyContent: "center",
        paddingTop: "14vh",
        background: "oklch(0% 0 0 / 0.5)",
        backdropFilter: "blur(6px)",
        WebkitBackdropFilter: "blur(6px)",
        animation: "fadein 0.12s ease-out",
      }}
    >
      <div
        style={{
          width: "min(560px, 92vw)",
          background: "var(--surface)",
          border: "1px solid var(--border-hi)",
          borderRadius: 12,
          boxShadow: "0 24px 64px oklch(0% 0 0 / 0.5), 0 0 0 1px oklch(100% 0 0 / 0.03)",
          overflow: "hidden",
          animation: "paletteDrop 0.16s cubic-bezier(0.2, 0.8, 0.2, 1)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", borderBottom: "1px solid var(--border)", padding: "14px 16px", gap: 10 }}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" style={{ color: "var(--t3)", flexShrink: 0 }}>
            <circle cx="7" cy="7" r="4.5" />
            <line x1="10.5" y1="10.5" x2="14" y2="14" />
          </svg>
          <input
            ref={inputRef}
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setHighlightedIndex(0);
            }}
            placeholder="Type a command, page, or action…"
            aria-label="Search commands"
            style={{
              flex: 1,
              background: "transparent",
              border: "none",
              outline: "none",
              color: "var(--t1)",
              fontSize: "0.92rem",
              fontFamily: "inherit",
            }}
          />
          <span style={{ color: "var(--t3)", fontSize: "0.62rem", fontFamily: "'JetBrains Mono', monospace", border: "1px solid var(--border)", borderRadius: 4, padding: "2px 6px" }}>
            ESC
          </span>
        </div>
        <div ref={listRef} role="listbox" aria-label="Commands" style={{ maxHeight: "46vh", overflowY: "auto", padding: 6 }}>
          {results.length === 0 && (
            <div style={{ padding: "20px 16px", color: "var(--t3)", fontSize: "0.82rem", textAlign: "center" }}>
              No matches for “{q}”
            </div>
          )}
          {results.map((entry, i) => {
            const isHighlight = i === highlightedIndex;
            const title = entry.label;
            const group = entry.section;
            return (
              <div
                key={`${group}-${title}`}
                role="option"
                aria-selected={isHighlight}
                data-index={i}
                onMouseEnter={() => setHighlightedIndex(i)}
                onMouseDown={(e) => {
                  e.preventDefault();
                  runEntry(entry);
                }}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  padding: "9px 12px",
                  borderRadius: 8,
                  cursor: "pointer",
                  background: isHighlight ? "var(--surface-hi)" : "transparent",
                  color: isHighlight ? "var(--t1)" : "var(--t2)",
                  border: isHighlight ? "1px solid var(--border-hi)" : "1px solid transparent",
                }}
              >
                <span style={{ color: isHighlight ? "var(--accent)" : "var(--t3)", fontSize: "0.6rem", letterSpacing: "0.08em", textTransform: "uppercase", width: 76, flexShrink: 0, fontWeight: 600 }}>
                  {group}
                </span>
                <span style={{ fontSize: "0.84rem", fontWeight: isHighlight ? 600 : 500, flex: 1 }}>{title}</span>
                {entry.kind === "page" && (
                  <span style={{ color: "var(--t3)", fontSize: "0.62rem", fontFamily: "'JetBrains Mono', monospace" }}>{entry.path}</span>
                )}
                {entry.kind === "action" && (
                  <span style={{ color: "var(--t3)", fontSize: "0.62rem", fontFamily: "'JetBrains Mono', monospace" }}>{entry.hint}</span>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
});
