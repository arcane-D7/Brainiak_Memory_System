/**
 * Code Map — two lightweight, physics-free views over the workspace graph:
 *
 *   A. Treemap (left/full) — squarified rectangles sized by symbol count.
 *      SVG static, rendered once per level; hover tooltips, click to drill.
 *   B. Folder tree (side panel) — rows with file/symbol/ext-link sparklines.
 *
 * Both derive from the same O(N+E) index. No canvas loops, no physics —
 * the page costs nothing while idle.
 */
import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import {
  bucketFiles,
  buildTrail,
  folderChildren,
  getCodeIndex,
  isBucketPath,
  memorySummary,
  squarify,
  type FolderEntry,
  type TreemapRect,
} from "../graph/codemap";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { GraphData } from "../types";

/* ── Color scale: hue by extension, intensity by weight ── */
const EXT_COLOR: Record<string, string> = {
  ts: "#5ec4e8", tsx: "#5ec4e8", js: "#8fa4b3", jsx: "#8fa4b3",
  rs: "#f0a35e", py: "#5fcf8f", go: "#5fcf8f", md: "#b78cfa",
  json: "#94a3b8", yml: "#94a3b8", yaml: "#94a3b8", toml: "#94a3b8",
  css: "#e88fb0", html: "#e8d55e", sql: "#f0a35e", sh: "#8fa4b3",
};
const FALLBACK_COLOR = "#64748b";
const FOLDER_COLOR = "#3d6b8a";

function extColor(label: string, kind: "folder" | "file"): string {
  if (kind === "folder") return FOLDER_COLOR;
  const i = label.lastIndexOf(".");
  const ext = i > 0 ? label.slice(i + 1).toLowerCase() : "";
  return EXT_COLOR[ext] ?? FALLBACK_COLOR;
}

export default function CodeMapPage() {
  // Unified workspace selection (same as the sidebar)
  const currentWorkspace = useDashboardStore((s) => s.currentWorkspace);
  const setCurrentWorkspace = useDashboardStore((s) => s.setCurrentWorkspace);
  const workspaces = useDashboardStore((s) => s.workspaces);
  const wsId = currentWorkspace;
  const setWsId = setCurrentWorkspace;

  const [graph, setGraph] = useState<GraphData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [fetchMs, setFetchMs] = useState<number | null>(null);

  // drill state
  const [path, setPath] = useState<string>("(root)");
  const [hover, setHover] = useState<TreemapRect | null>(null);
  const [expandedDirs, setExpandedDirs] = useState<Set<string>>(new Set());

  useEffect(() => {
    if (!wsId) return;
    let cancelled = false;
    setLoading(true);
    setError("");
    const t0 = performance.now();
    api.graph
      .get(wsId)
      .then((d) => {
        if (cancelled) return;
        setFetchMs(Math.round(performance.now() - t0));
        setGraph(d);
      })
      .catch((e) => !cancelled && setError(String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [wsId]);

  const g3nodes = (graph?.nodes ?? []).map((n) => ({
    id: n.id,
    label: n.label,
    node_type: n.kind,
    file_path: n.path,
  }));
  const g3edges = (graph?.edges ?? []).map((e) => ({
    source_id: e.from,
    target_id: e.to,
  }));

  const index = useMemo(
    () => getCodeIndex(g3nodes, g3edges),
    [g3nodes, g3edges],
  );

  /* ── Data for the current level ── */
  const entries: FolderEntry[] = useMemo(() => {
    if (isBucketPath(path)) return bucketFiles(path, index);
    return folderChildren(path, index);
  }, [path, index]);

  const rects: TreemapRect[] = useMemo(() => {
    if (entries.length === 0) return [];
    return squarify(entries, 0, 0, TREEMAP_W, TREEMAP_H);
  }, [entries]);

  const trail = useMemo(() => buildTrail(path, wsId), [path, wsId]);

  const memSummary = useMemo(() => memorySummary(index), [index]);

  const goUp = () => {
    if (path === "(root)") return;
    if (isBucketPath(path)) {
      setPath(path.split("#")[0]);
      return;
    }
    const i = path.lastIndexOf("/");
    setPath(i > 0 ? path.slice(0, i) : "(root)");
  };

  const drill = (entry: FolderEntry) => {
    if (entry.kind === "folder") setPath(entry.path);
    // files: no deeper level — tooltip already shows the details
  };

  /* ── Tree rows (B): folders expanded in expandedDirs ── */
  // Recursive memoized totals so folder rows match the treemap weights.
  const totals = useMemo(() => {
    const files = new Map<string, number>();
    const symbols = new Map<string, number>();
    const calc = (dir: string): { f: number; s: number } => {
      const hitF = files.get(dir);
      if (hitF !== undefined) return { f: hitF, s: symbols.get(dir) ?? 0 };
      const sub = index.folders.get(dir);
      if (!sub) return { f: 0, s: 0 };
      let f = sub.files.length;
      let s = 0;
      for (const fid of sub.files) s += index.symbolsOfFile.get(fid)?.length ?? 0;
      for (const d of sub.subdirs) {
        const r = calc(d);
        f += r.f;
        s += r.s;
      }
      files.set(dir, f);
      symbols.set(dir, s);
      return { f, s };
    };
    for (const dir of index.folders.keys()) calc(dir);
    return { files, symbols };
  }, [index]);

  const treeRows = useMemo(() => {
    type Row = {
      id: string; depth: number; label: string; path: string;
      kind: "folder" | "file"; files: number; symbols: number; extLinks: number;
    };
    const rows: Row[] = [];
    const walk = (dir: string, depth: number) => {
      const sub = index.folders.get(dir);
      if (!sub) return;
      const dirs = [...sub.subdirs].sort();
      const files = [...sub.files].sort((a, b) =>
        (index.byId.get(a)?.label ?? "").localeCompare(index.byId.get(b)?.label ?? ""),
      );

      rows.push({
        id: `dir:${dir}`,
        depth,
        label: dir === "(root)" ? "(root)" : dir.split("/").pop() ?? dir,
        path: dir,
        kind: "folder",
        files: totals.files.get(dir) ?? sub.files.length,
        symbols: totals.symbols.get(dir) ?? 0,
        extLinks: index.extLinks.get(dir) ?? 0,
      });

      if (!expandedDirs.has(dir)) return;
      for (const d of dirs) {
        const dsub = index.folders.get(d);
        if (!dsub) continue;
        rows.push({
          id: `dir:${d}`,
          depth: depth + 1,
          label: d.split("/").pop() ?? d,
          path: d,
          kind: "folder",
          files: totals.files.get(d) ?? dsub.files.length,
          symbols: totals.symbols.get(d) ?? 0,
          extLinks: index.extLinks.get(d) ?? 0,
        });
        if (expandedDirs.has(d)) walk(d, depth + 1);
      }
      for (const fid of files.slice(0, 50)) {
        const f = index.byId.get(fid);
        if (!f) continue;
        rows.push({
          id: fid,
          depth: depth + 1,
          label: f.label,
          path: f.file_path ?? fid,
          kind: "file",
          files: 0,
          symbols: index.symbolsOfFile.get(fid)?.length ?? 0,
          extLinks: 0,
        });
      }
    };
    walk("(root)", 0);
    return rows;
  }, [index, expandedDirs]);

  const toggleDir = (dir: string) => {
    setExpandedDirs((prev) => {
      const next = new Set(prev);
      if (next.has(dir)) next.delete(dir);
      else next.add(dir);
      return next;
    });
  };

  const maxExt = Math.max(1, ...treeRows.map((r) => r.extLinks));

  return (
    <div className="page">
      <PageHead prefix="sys.07" title="Code Map" />

      {/* Controls */}
      <div className="card">
        <div className="frow">
          <select
            className="field"
            style={{ width: "auto", minWidth: 160 }}
            value={wsId}
            onChange={(e) => {
              setWsId(e.target.value);
              setPath("(root)");
            }}
            aria-label="Select workspace"
          >
            {workspaces.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name || w.id}
              </option>
            ))}
          </select>
          <button type="button" className="btn" onClick={() => setPath("(root)")} disabled={path === "(root)"}>
            Reset view
          </button>
          {fetchMs !== null && (
            <span style={{ fontSize: "0.75rem", color: "var(--t3)", fontFamily: "'JetBrains Mono',monospace" }}>
              loaded in {fetchMs}ms
            </span>
          )}
          <span style={{ fontSize: "0.75rem", color: "var(--t3)", fontFamily: "'JetBrains Mono',monospace" }}>
            {index.nodeCount.toLocaleString()} nodes · {index.edgeCount.toLocaleString()} edges
          </span>
        </div>
        {/* Breadcrumb */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 6,
            marginTop: 10,
            flexWrap: "wrap",
            fontFamily: "'JetBrains Mono',monospace",
            fontSize: "0.78rem",
          }}
        >
          {trail.map((t, i) => (
            <span key={`${t.label}-${i}`} style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
              {i > 0 && <span style={{ color: "var(--t3)" }}>›</span>}
              {t.path !== null && i < trail.length - 1 ? (
                <button
                  type="button"
                  onClick={() => setPath(t.path!)}
                  style={{ background: "none", border: "none", color: "var(--cyan)", cursor: "pointer", font: "inherit", padding: 0 }}
                >
                  {t.label}
                </button>
              ) : (
                <span style={{ color: i === trail.length - 1 ? "var(--gold)" : "var(--t2)" }}>{t.label}</span>
              )}
            </span>
          ))}
        </div>
        {error && <div className="msg-err" style={{ marginTop: 8 }}>{error}</div>}
      </div>

      {loading && !graph && (
        <div className="card" style={{ textAlign: "center", color: "var(--t3)" }}>
          Fetching code map…
        </div>
      )}

      {graph && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 300px", gap: 12, alignItems: "start" }}>
          {/* ── A. TREEMAP ── */}
          <div className="card" style={{ padding: 0, overflow: "hidden", borderRadius: 8 }}>
            <div style={{ position: "relative", width: "100%", height: TREEMAP_H }}>
              <svg
                viewBox={`0 0 ${TREEMAP_W} ${TREEMAP_H}`}
                style={{ width: "100%", height: "100%", display: "block" }}
                role="img"
                aria-label="Code treemap"
              >
                {rects.map((r) => {
                  const color = extColor(r.label, r.kind);
                  const isHover = hover?.id === r.id;
                  const small = r.w < 42 || r.h < 18;
                  return (
                    <g key={r.id}>
                      <rect
                        x={r.x + 1}
                        y={r.y + 1}
                        width={Math.max(r.w - 2, 1)}
                        height={Math.max(r.h - 2, 1)}
                        rx={3}
                        fill={color}
                        fillOpacity={isHover ? 0.85 : r.kind === "folder" ? 0.55 : 0.38}
                        stroke={isHover ? "var(--gold)" : "var(--bg)"}
                        strokeWidth={isHover ? 2 : 1}
                        style={{ cursor: r.kind === "folder" ? "pointer" : "default" }}
                        onMouseEnter={() => setHover(r)}
                        onMouseLeave={() => setHover(null)}
                        onClick={() => {
                          const entry = entries.find((e) => e.id === r.id);
                          if (entry) drill(entry);
                        }}
                      />
                      {!small && (
                        <text
                          x={r.x + 8}
                          y={r.y + 18}
                          fill="var(--t1)"
                          fontSize={11}
                          fontFamily="'JetBrains Mono',monospace"
                          fontWeight={600}
                          style={{ pointerEvents: "none", userSelect: "none" }}
                        >
                          {r.label.length > Math.floor(r.w / 7) ? `${r.label.slice(0, Math.max(Math.floor(r.w / 7) - 1, 1))}…` : r.label}
                        </text>
                      )}
                      {!small && r.h > 34 && (
                        <text
                          x={r.x + 8}
                          y={r.y + 34}
                          fill="var(--t3)"
                          fontSize={10}
                          fontFamily="'JetBrains Mono',monospace"
                          style={{ pointerEvents: "none", userSelect: "none" }}
                        >
                          {r.kind === "folder" ? `📁 ${r.weight.toLocaleString()}` : `${r.weight} symbols`}
                        </text>
                      )}
                    </g>
                  );
                })}
                {rects.length === 0 && (
                  <text x={TREEMAP_W / 2} y={TREEMAP_H / 2} textAnchor="middle" fill="var(--t3)" fontSize={13}>
                    No files at this level
                  </text>
                )}
              </svg>

              {/* Tooltip */}
              {hover && (
                <div
                  style={{
                    position: "absolute",
                    bottom: 12,
                    left: 12,
                    padding: "10px 14px",
                    background: "var(--surface)",
                    border: "1px solid var(--border-hi)",
                    borderRadius: 6,
                    boxShadow: "0 8px 30px rgba(0,0,0,.5)",
                    fontSize: "0.75rem",
                    fontFamily: "'JetBrains Mono',monospace",
                    maxWidth: 380,
                    pointerEvents: "none",
                  }}
                >
                  <div style={{ color: "var(--t1)", fontWeight: 600, marginBottom: 4 }}>{hover.label}</div>
                  <div style={{ color: "var(--t3)" }}>{hover.path}</div>
                  <div style={{ color: "var(--cyan)", marginTop: 4 }}>
                    {hover.kind === "folder"
                      ? `${hover.weight.toLocaleString()} files inside`
                      : `${hover.weight} symbols`} · click to {hover.kind === "folder" ? "open" : "inspect"}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* ── B. FOLDER TREE ── */}
          <div className="card" style={{ padding: 0, maxHeight: TREEMAP_H, overflowY: "auto" }}>
            <div
              style={{
                position: "sticky",
                top: 0,
                background: "var(--surface)",
                padding: "10px 14px",
                borderBottom: "1px solid var(--border)",
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
              }}
            >
              <span className="card-title" style={{ marginBottom: 0 }}>Folder tree</span>
              <span style={{ fontSize: "0.65rem", color: "var(--t3)", fontFamily: "'JetBrains Mono',monospace" }}>
                files · syms · links
              </span>
            </div>
            <div style={{ padding: "6px 0" }}>
              {treeRows.map((row) => {
                const isExpanded = expandedDirs.has(row.path);
                return (
                  <div
                    key={row.id}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 6,
                      padding: "3px 10px 3px",
                      paddingLeft: 10 + row.depth * 14,
                      fontSize: "0.74rem",
                      fontFamily: "'JetBrains Mono',monospace",
                      color: row.kind === "folder" ? "var(--t1)" : "var(--t2)",
                      cursor: row.kind === "folder" ? "pointer" : "default",
                      borderLeft: `2px solid ${row.path === path ? "var(--gold)" : "transparent"}`,
                      background: row.path === path ? "var(--accent-lo)" : "transparent",
                    }}
                    onClick={() => {
                      if (row.kind === "folder") {
                        toggleDir(row.path);
                        setPath(row.path);
                      }
                    }}
                  >
                    <span style={{ color: "var(--t3)", width: 10, flexShrink: 0 }}>
                      {row.kind === "folder" ? (isExpanded ? "▾" : "▸") : ""}
                    </span>
                    <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {row.kind === "folder" ? "📁 " : "📄 "}{row.label}
                    </span>
                    {/* sparkline: files | symbols | ext links */}
                    <span style={{ display: "flex", gap: 3, flexShrink: 0, alignItems: "flex-end", height: 14 }}>
                      <SparkBar value={row.files} max={20} color="var(--cyan)" />
                      <SparkBar value={row.symbols} max={Math.max(maxExt, 30)} color="var(--accent)" />
                      <SparkBar value={row.extLinks} max={maxExt} color="var(--amber)" />
                    </span>
                    <span style={{ color: "var(--t3)", width: 52, textAlign: "right", flexShrink: 0, fontSize: "0.68rem" }}>
                      {row.files}·{row.symbols}·{row.extLinks}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* Memory summary */}
      {graph && memSummary.length > 0 && (
        <div className="card">
          <div className="card-title">Memory in this workspace</div>
          <div style={{ display: "flex", gap: 14, flexWrap: "wrap", fontFamily: "'JetBrains Mono',monospace", fontSize: "0.75rem" }}>
            {memSummary.map((m) => (
              <span key={m.kind} style={{ color: "var(--t2)" }}>
                <span style={{ color: "var(--amber)" }}>{m.count.toLocaleString()}</span> {m.kind}
              </span>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

const TREEMAP_W = 920;
const TREEMAP_H = 560;

function SparkBar({ value, max, color }: { value: number; max: number; color: string }) {
  const h = Math.max(2, Math.min((value / Math.max(max, 1)) * 14, 14));
  return (
    <span
      style={{
        display: "inline-block",
        width: 4,
        height: h,
        background: color,
        opacity: value > 0 ? 0.9 : 0.15,
        borderRadius: 1,
      }}
      aria-hidden="true"
    />
  );
}
