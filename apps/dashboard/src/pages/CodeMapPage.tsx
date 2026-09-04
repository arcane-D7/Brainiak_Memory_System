/**
 * Code Map — lightweight, physics-free views over the workspace graph:
 *
 *   A. Treemap — squarified SVG rectangles sized by symbol count,
 *      rendered once per level; hover tooltip, click to drill.
 *   B. Insight panel — level donut (current drill level), language
 *      composition bars and coupling hotspots. Pure HTML/SVG, no loops.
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
  hotspots,
  isBucketPath,
  languageComposition,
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
const DONUT_PALETTE = ["#5ec4e8", "#f0a35e", "#5fcf8f", "#b78cfa", "#e88fb0", "#e8d55e", "#8fa4b3", "#94a3b8"];

function extColor(label: string, kind: "folder" | "file"): string {
  if (kind === "folder") return FOLDER_COLOR;
  const i = label.lastIndexOf(".");
  const ext = i > 0 ? label.slice(i + 1).toLowerCase() : "";
  return EXT_COLOR[ext] ?? FALLBACK_COLOR;
}

const MONO = "'JetBrains Mono',monospace";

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
  const langComp = useMemo(() => languageComposition(index, path), [index, path]);
  const hotspotList = useMemo(() => hotspots(index, 6), [index]);
  const hoveredId = hover?.id ?? null;

  /* ── Level donut: share of each entry at the current drill level ── */
  const donut = useMemo(() => {
    const items = entries
      .filter((e) => e.weight > 0)
      .sort((a, b) => b.weight - a.weight)
      .slice(0, 8);
    const total = entries.reduce((s, e) => s + Math.max(e.weight, 0), 0);
    if (total <= 0 || items.length === 0) return null;
    const R = 62;
    const SW = 16;
    const C = 2 * Math.PI * R;
    let offset = 0;
    const arcs = items.map((e, i) => {
      const frac = e.weight / total;
      const len = Math.max(frac * C - 2, 1.5); // 2px gap between arcs
      const arc = {
        id: e.id,
        label: e.label,
        frac,
        dash: `${len} ${C - len}`,
        dashOffset: -offset,
        color: e.kind === "folder" ? DONUT_PALETTE[i % DONUT_PALETTE.length] : extColor(e.label, "file"),
        active: hoveredId === e.id,
      };
      offset += frac * C;
      return arc;
    });
    return { arcs, total, R, SW };
  }, [entries, hoveredId]);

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

  const maxLang = Math.max(1, ...langComp.map((l) => l.count));
  const maxHotLinks = Math.max(1, ...hotspotList.map((h) => h.extLinks));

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
          <button type="button" className="btn" onClick={goUp} disabled={path === "(root)"}>
            ← Up
          </button>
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

          {/* ── B. INSIGHT PANEL ── */}
          <div style={{ display: "grid", gap: 12 }}>
            {/* Level donut — share of each child at the current level */}
            {donut && (
              <div className="card" style={{ display: "flex", flexDirection: "column", alignItems: "center", padding: "14px 12px 12px" }}>
                <span className="card-title" style={{ alignSelf: "flex-start", marginBottom: 4 }}>Level share</span>
                <div style={{ position: "relative", width: 164, height: 164 }}>
                  <svg viewBox="0 0 164 164" width={164} height={164} role="img" aria-label="Level share donut">
                    <g transform="rotate(-90 82 82)">
                      {donut.arcs.map((a) => (
                        <circle
                          key={a.id}
                          cx={82}
                          cy={82}
                          r={donut.R}
                          fill="none"
                          stroke={a.color}
                          strokeWidth={a.active ? donut.SW + 4 : donut.SW}
                          strokeDasharray={a.dash}
                          strokeDashoffset={a.dashOffset}
                          opacity={hoveredId && !a.active ? 0.25 : 0.95}
                          style={{ cursor: "pointer", transition: "stroke-width .12s, opacity .12s" }}
                          onMouseEnter={() => {
                            const rect = rects.find((r) => r.id === a.id);
                            if (rect) setHover(rect);
                          }}
                          onMouseLeave={() => setHover(null)}
                          onClick={() => {
                            const entry = entries.find((e) => e.id === a.id);
                            if (entry) drill(entry);
                          }}
                        />
                      ))}
                    </g>
                    <text x={82} y={79} textAnchor="middle" fill="var(--t1)" fontSize={14} fontFamily={MONO} fontWeight={700}>
                      {donut.total > 9999 ? `${(donut.total / 1000).toFixed(1)}k` : donut.total.toLocaleString()}
                    </text>
                    <text x={82} y={95} textAnchor="middle" fill="var(--t3)" fontSize={9} fontFamily={MONO}>
                      total weight
                    </text>
                  </svg>
                </div>
                <div style={{ display: "flex", flexWrap: "wrap", gap: "4px 12px", justifyContent: "center", marginTop: 8, fontSize: "0.68rem", fontFamily: MONO }}>
                  {donut.arcs.map((a) => (
                    <span
                      key={a.id}
                      style={{
                        display: "inline-flex", gap: 5, alignItems: "center", color: "var(--t2)",
                        cursor: "pointer", opacity: hoveredId && !a.active ? 0.45 : 1, transition: "opacity .12s",
                      }}
                      onMouseEnter={() => {
                        const rect = rects.find((r) => r.id === a.id);
                        if (rect) setHover(rect);
                      }}
                      onMouseLeave={() => setHover(null)}
                      onClick={() => {
                        const entry = entries.find((e) => e.id === a.id);
                        if (entry) drill(entry);
                      }}
                    >
                      <span style={{ width: 8, height: 8, borderRadius: 2, background: a.color, display: "inline-block" }} />
                      {a.label.length > 14 ? `${a.label.slice(0, 13)}…` : a.label}
                      <span style={{ color: "var(--t3)" }}>{(a.frac * 100).toFixed(0)}%</span>
                    </span>
                  ))}
                </div>
              </div>
            )}

            {/* Language composition — recursive from the current level */}
            {langComp.length > 0 && (
              <div className="card" style={{ padding: "14px 12px" }}>
                <span className="card-title">Languages</span>
                <div style={{ display: "grid", gap: 8, marginTop: 10 }}>
                  {langComp.slice(0, 7).map((l) => (
                    <div key={l.ext} style={{ display: "grid", gridTemplateColumns: "42px 1fr auto", gap: 8, alignItems: "center", fontSize: "0.7rem", fontFamily: MONO }}>
                      <span style={{ color: "var(--t2)" }}>{l.ext}</span>
                      <div style={{ height: 8, borderRadius: 4, background: "rgba(255,255,255,.06)", overflow: "hidden" }}>
                        <div
                          style={{
                            width: `${(l.count / maxLang) * 100}%`,
                            height: "100%",
                            borderRadius: 4,
                            background: `linear-gradient(90deg, ${extColor(`x.${l.ext}`, "file")}, ${extColor(`x.${l.ext}`, "file")}55)`,
                          }}
                        />
                      </div>
                      <span style={{ color: "var(--t3)", textAlign: "right", whiteSpace: "nowrap" }}>
                        {l.count.toLocaleString()}
                        <span style={{ opacity: 0.6 }}> · {l.symbols.toLocaleString()} sym</span>
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {/* Coupling hotspots — top folders by cross-folder links */}
            {hotspotList.length > 0 && (
              <div className="card" style={{ padding: "14px 12px" }}>
                <span className="card-title">Coupling hotspots</span>
                <div style={{ fontSize: "0.64rem", color: "var(--t3)", marginTop: 2, fontFamily: MONO }}>
                  most cross-folder links — click to inspect
                </div>
                <div style={{ display: "grid", gap: 9, marginTop: 10 }}>
                  {hotspotList.map((h) => (
                    <div
                      key={h.path}
                      style={{ display: "grid", gridTemplateColumns: "1fr 70px", gap: 10, alignItems: "center", cursor: "pointer" }}
                      onClick={() => setPath(h.path)}
                      title={`${h.path} — ${h.files} files · ${h.symbols} symbols · ${h.extLinks} external links`}
                    >
                      <div style={{ overflow: "hidden" }}>
                        <div style={{ fontSize: "0.72rem", color: "var(--t1)", fontFamily: MONO, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {h.label}
                        </div>
                        <div style={{ fontSize: "0.62rem", color: "var(--t3)", fontFamily: MONO }}>
                          {h.files.toLocaleString()} files · {h.symbols.toLocaleString()} sym
                        </div>
                      </div>
                      <div style={{ height: 6, borderRadius: 3, background: "rgba(255,255,255,.06)", overflow: "hidden" }}>
                        <div
                          style={{
                            width: `${(h.extLinks / maxHotLinks) * 100}%`,
                            height: "100%",
                            borderRadius: 3,
                            background: "linear-gradient(90deg, var(--amber), rgba(240,163,94,.4))",
                          }}
                        />
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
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
