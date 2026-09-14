import { useEffect, useState } from "react";
import { Skeleton } from "../atoms/EmptyState";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";

export default function OverviewPage() {
  const current = useDashboardStore((s) => s.currentWorkspace);
  const workspaces = useDashboardStore((s) => s.workspaces);
  const setCurrent = useDashboardStore((s) => s.setCurrentWorkspace);
  const [health, setHealth] = useState<{
    status: string;
    version?: string;
  } | null>(null);
  const [cmdResult, setCmdResult] = useState<Record<string, string>>({});
  const [cmdBusy, setCmdBusy] = useState<Record<string, boolean>>({});
  const [indexStatus, setIndexStatus] = useState<{
    freshness: string;
    revision: number;
    pending_files: number;
    ann_ready: boolean;
    graph_pending: boolean;
    graph_ready: boolean;
    graph_error?: string;
  } | null>(null);
  // Audit F12: initial load for skeleton display.
  const [initialLoad, setInitialLoad] = useState(true);

  useEffect(() => {
    api
      .health()
      .then(setHealth)
      .catch(() => setHealth({ status: "unreachable" }))
      .finally(() => setInitialLoad(false));
  }, []);

  useEffect(() => {
    if (!current) {
      setIndexStatus(null);
      return;
    }
    api.ops
      .indexStatus(current)
      .then(setIndexStatus)
      .catch(() => setIndexStatus(null));
  }, [current]);

  const termPush = (line: string) => {
    const fn = (window as unknown as Record<string, unknown>).__termPush;
    if (typeof fn === "function") fn(line);
  };
  const runCmd = async (cmd: "index" | "graph" | "doctor") => {
    setCmdBusy((b) => ({ ...b, [cmd]: true }));
    setCmdResult((r) => ({ ...r, [cmd]: "" }));
    try {
      if (cmd === "doctor") {
        const r = await api.ops.doctor();
        const lines = r.checks.map((c) => `${c.ok ? "✓" : "✗"} ${c.check}: ${c.detail}`).join("\n");
        const result = `Status: ${r.status}\n${lines}`;
        setCmdResult((x) => ({ ...x, doctor: result }));
        termPush(`[doctor] ${r.status}`);
        for (const c of r.checks) {
          termPush(`  ${c.ok ? "✓" : "✗"} ${c.check}: ${c.detail}`);
        }
      } else if (cmd === "index") {
        if (!current) {
          setCmdResult((x) => ({ ...x, index: "Select a workspace first." }));
          return;
        }
        const r = await api.ops.indexRebuild(current);
        const msg = `✓ Indexed ${r.files} files, ${r.symbols} symbols`;
        setCmdResult((x) => ({ ...x, index: msg }));
        termPush(`[index:${current}] ${msg}`);
      } else {
        if (!current) {
          setCmdResult((x) => ({ ...x, graph: "Select a workspace first." }));
          return;
        }
        const r = await api.ops.graphRebuild(current);
        const msg = `✓ Graph built: ${r.nodes} nodes, ${r.edges} edges`;
        setCmdResult((x) => ({ ...x, graph: msg }));
        termPush(`[graph:${current}] ${msg}`);
      }
    } catch (e) {
      const msg = `✗ ${String(e)}`;
      setCmdResult((x) => ({ ...x, [cmd]: msg }));
      termPush(`[${cmd}] ${msg}`);
    } finally {
      setCmdBusy((b) => ({ ...b, [cmd]: false }));
    }
  };

  const ok = health?.status === "ok";
  return (
    <div className="page">
      <PageHead prefix="sys.01" title="System Status" />
      {initialLoad && <Skeleton rows={4} height={56} />}
      {!initialLoad && (
        <div className="stat-strip">
          <div className="stat-cell">
            <div className="stat-label">API Server</div>
            <div className="stat-value">
              <span className={`dot ${ok ? "dot-g dot-live" : "dot-r"}`} />
              {health?.status ?? "—"}
            </div>
          </div>
          <div className="stat-cell">
            <div className="stat-label">Workspaces</div>
            <div className="stat-value">{workspaces.length}</div>
          </div>
          <div className="stat-cell">
            <div className="stat-label">Version</div>
            <div className="stat-value" style={{ color: "var(--t3)", fontSize: "0.8rem" }}>
              {health?.version ?? "—"}
            </div>
          </div>
          <div className="stat-cell">
            <div className="stat-label">Mode</div>
            <div className="stat-value" style={{ color: "var(--t3)", fontSize: "0.8rem" }}>
              local
            </div>
          </div>
        </div>
      )}

      {/* Quick Actions */}
      <div className="card">
        <div className="card-title">Quick Actions</div>
        <div
          style={{
            display: "flex",
            gap: 10,
            alignItems: "center",
            flexWrap: "wrap",
            marginBottom: 12,
          }}
        >
          <select
            className="field"
            style={{ width: "auto", minWidth: 160 }}
            value={current}
            onChange={(e) => setCurrent(e.target.value)}
          >
            {workspaces.length === 0 && <option value="">— no workspaces —</option>}
            {workspaces.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name || w.id}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="btn"
            disabled={cmdBusy.index || !current}
            onClick={() => runCmd("index")}
          >
            {cmdBusy.index ? "⟳ Indexing…" : "⚡ Rebuild Index"}
          </button>
          <button
            type="button"
            className="btn-ghost"
            disabled={cmdBusy.graph || !current}
            onClick={() => runCmd("graph")}
          >
            {cmdBusy.graph ? "⟳ Building…" : "⬡ Build Graph"}
          </button>
          <button
            type="button"
            className="btn-ghost"
            disabled={cmdBusy.doctor}
            onClick={() => runCmd("doctor")}
          >
            {cmdBusy.doctor ? "⟳ Running…" : "🩺 Doctor"}
          </button>
        </div>
        {(cmdResult.index || cmdResult.graph || cmdResult.doctor) && (
          <pre
            style={{
              fontFamily: "'JetBrains Mono', monospace",
              fontSize: "0.76rem",
              color: "var(--t2)",
              background: "oklch(10% 0.007 210)",
              border: "1px solid var(--border)",
              borderRadius: 6,
              padding: "10px 14px",
              whiteSpace: "pre-wrap",
              margin: 0,
            }}
          >
            {[cmdResult.index, cmdResult.graph, cmdResult.doctor].filter(Boolean).join("\n\n")}
          </pre>
        )}
        {indexStatus && (
          <div
            style={{
              display: "flex",
              gap: 18,
              flexWrap: "wrap",
              color: "var(--t3)",
              fontSize: "0.75rem",
            }}
          >
            <span>
              Index: <strong>{indexStatus.freshness}</strong>
            </span>
            <span>Revision: {indexStatus.revision}</span>
            <span>Pending: {indexStatus.pending_files}</span>
            <span>ANN: {indexStatus.ann_ready ? "ready" : "fallback"}</span>
            <span>
              Graph:{" "}
              {indexStatus.graph_pending
                ? "pending"
                : indexStatus.graph_ready
                  ? "ready"
                  : indexStatus.graph_error
                    ? "failed"
                    : "not configured"}
            </span>
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-title">Initialization Sequence</div>
        <div style={{ display: "flex", flexDirection: "column", gap: 11 }}>
          {(
            [
              ["01", "Create workspace", "brainiak workspace create --id <name>"],
              ["02", "Register model provider", "brainiak model add"],
              ["03", "Configure subagent", "brainiak subagent create"],
              ["04", "Build knowledge index", "brainiak index rebuild --workspace <id>"],
              ["05", "Attach MCP server", "brainiak mcp start"],
            ] as [string, string, string][]
          ).map(([n, label, cmd]) => (
            <div key={n} style={{ display: "flex", gap: 14, alignItems: "baseline" }}>
              <span
                style={{
                  fontFamily: "'JetBrains Mono', monospace",
                  fontSize: "0.67rem",
                  color: "var(--accent)",
                  width: 20,
                  flexShrink: 0,
                }}
              >
                {n}
              </span>
              <span style={{ fontSize: "0.83rem", color: "var(--t2)", flex: 1 }}>{label}</span>
              <code>{cmd}</code>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
