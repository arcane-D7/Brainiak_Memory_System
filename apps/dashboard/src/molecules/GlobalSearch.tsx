import { memo, useCallback, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../api";
import { useDashboardStore } from "../stores/useDashboardStore";

export const GlobalSearch = memo(function GlobalSearch() {
  const navigate = useNavigate();
  const current = useDashboardStore((s) => s.currentWorkspace);
  const dataRevision = useDashboardStore((s) => s.dataRevision);
  const [q, setQ] = useState("");
  const [mode, setMode] = useState<"all" | "symbol" | "file">("all");
  const [results, setResults] = useState<
    Array<{
      kind: string;
      path?: string;
      name?: string;
      file?: string;
      line?: number;
      symbol_kind?: string;
    }>
  >([]);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [highlightedIndex, setHighlightedIndex] = useState(-1);

  const selectResult = useCallback(
    (r: (typeof results)[number]) => {
      setOpen(false);
      if (!r) return;
      if (r.kind === "file" && r.path) {
        // Files land in the workspace graph focused via query param
        navigate(`/knowledge?q=${encodeURIComponent(r.path)}`);
        return;
      }
      if (r.file) {
        navigate(`/knowledge?q=${encodeURIComponent(r.file)}`);
        return;
      }
      // Symbols default to the graph too (closest exploration surface today)
      navigate(`/knowledge?q=${encodeURIComponent(r.name ?? "")}`);
    },
    [navigate],
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (!open) return;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setHighlightedIndex((i) => Math.min(i + 1, results.length - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setHighlightedIndex((i) => Math.max(i - 1, 0));
      } else if (e.key === "Enter") {
        e.preventDefault();
        if (highlightedIndex >= 0) {
          selectResult(results[highlightedIndex]);
        }
      } else if (e.key === "Escape") {
        setOpen(false);
      }
    },
    [open, results, highlightedIndex, selectResult],
  );

  const doSearch = useCallback(async () => {
    if (!q.trim() || !current) return;
    setBusy(true);
    setOpen(true);
    try {
      if (mode === "symbol") {
        const r = await api.search.symbol(current, q);
        setResults(r.matches ?? []);
      } else if (mode === "file") {
        const r = await api.search.files(current, q);
        setResults(r.files?.map((f) => ({ kind: "file", path: f })) ?? []);
      } else {
        const [symbols, files] = await Promise.all([
          api.search.symbol(current, q),
          api.search.files(current, q),
        ]);
        setResults([
          ...(symbols.matches ?? []),
          ...(files.files ?? []).map((path) => ({ kind: "file", path })),
        ]);
      }
    } catch {
      setResults([]);
    } finally {
      setBusy(false);
    }
  }, [q, mode, current]);

  useEffect(() => {
    const t = setTimeout(doSearch, 300);
    return () => clearTimeout(t);
  }, [doSearch, dataRevision]);

  return (
    <div style={{ position: "relative", marginRight: 16 }}>
      <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
        <input
          className="field"
          style={{ width: 220, fontSize: "0.76rem", padding: "4px 10px" }}
          placeholder="Search symbols, files…"
          aria-label="Search symbols and files"
          value={q}
          onChange={(e) => {
            setQ(e.target.value);
            setHighlightedIndex(-1);
          }}
          onFocus={() => {
            if (results.length > 0) setOpen(true);
          }}
          onKeyDown={handleKeyDown}
          onBlur={() => setTimeout(() => setOpen(false), 200)}
        />
        <select
          className="field"
          style={{ width: "auto", fontSize: "0.7rem", padding: "3px 6px" }}
          aria-label="Search result type"
          value={mode}
          onChange={(e) => setMode(e.target.value as "all" | "symbol" | "file")}
        >
          <option value="all">All</option>
          <option value="symbol">Symbol</option>
          <option value="file">File</option>
        </select>
        {busy && <span style={{ fontSize: "0.7rem", color: "var(--t3)" }}>⟳</span>}
      </div>
      {open && results.length > 0 && (
        <div
          role="listbox"
          aria-label="Search results"
          aria-activedescendant={
            highlightedIndex >= 0 ? `search-result-${highlightedIndex}` : undefined
          }
          style={{
            position: "absolute",
            top: "100%",
            left: 0,
            right: 0,
            zIndex: 999,
            background: "var(--surface)",
            border: "1px solid var(--border)",
            borderRadius: 6,
            maxHeight: 240,
            overflowY: "auto",
            boxShadow: "0 8px 30px oklch(0% 0 0 / 0.6)",
          }}
        >
          {results.slice(0, 12).map((r, i) => (
            <div
              key={`${r.kind}-${r.name ?? ""}-${r.path ?? ""}-${r.file ?? ""}`}
              role="option"
              aria-selected={i === highlightedIndex}
              id={`search-result-${i}`}
              tabIndex={0}
              onMouseEnter={() => setHighlightedIndex(i)}
              onClick={() => selectResult(r)}
              style={{
                padding: "5px 10px",
                fontSize: "0.73rem",
                fontFamily: "'JetBrains Mono', monospace",
                color: "var(--t2)",
                borderBottom: "1px solid var(--border)",
                cursor: "pointer",
              }}
            >
              <span style={{ color: "var(--accent)", marginRight: 6 }}>
                {r.kind === "symbol" ? "◆" : "📄"}
              </span>
              {r.name && <span style={{ fontWeight: 600 }}>{r.name}</span>}
              {r.symbol_kind && (
                <span style={{ color: "var(--t3)", marginLeft: 4 }}>({r.symbol_kind})</span>
              )}
              {(r.file || r.path) && (
                <span style={{ marginLeft: 8, color: "var(--t3)" }}>
                  {r.file || r.path}
                  {r.line ? `:${r.line}` : ""}
                </span>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
});
