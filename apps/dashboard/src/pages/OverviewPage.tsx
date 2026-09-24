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
    <div className="animate-[fadein_0.22s_ease-out]">
      <PageHead prefix="sys.01" title="System Status" />
      {initialLoad && <Skeleton rows={4} height={56} />}
      {!initialLoad && (
        <div className="mb-3 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-px overflow-hidden rounded-lg border border-border bg-[var(--border)]">
          <div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
            <div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">API Server</div>
            <div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
              <span className={`inline-block size-1.5 rounded-full shrink-0 align-middle mr-1${ok ? "bg-[var(--accent)] shadow-[0_0_5px_oklch(68%_0.11_152/0.5)] animate-[pulse-glow_2.8s_ease-in-out_infinite]" : "bg-[var(--danger)]"}`} />
              {health?.status ?? "—"}
            </div>
          </div>
          <div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
            <div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Workspaces</div>
            <div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{workspaces.length}</div>
          </div>
          <div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
            <div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Version</div>
            <div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)] text-[var(--t3)] text-[0.8rem]" >
              {health?.version ?? "—"}
            </div>
          </div>
          <div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
            <div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Mode</div>
            <div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)] text-[var(--t3)] text-[0.8rem]" >
              local
            </div>
          </div>
        </div>
      )}

      {/* Quick Actions */}
      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
        <div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Quick Actions</div>
        <div className="flex gap-2.5 items-center flex-wrap mb-3">
          <select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[160px]" value={current}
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
            className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
            disabled={cmdBusy.index || !current}
            onClick={() => runCmd("index")}
          >
            {cmdBusy.index ? "⟳ Indexing…" : "⚡ Rebuild Index"}
          </button>
          <button
            type="button"
            className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
            disabled={cmdBusy.graph || !current}
            onClick={() => runCmd("graph")}
          >
            {cmdBusy.graph ? "⟳ Building…" : "⬡ Build Graph"}
          </button>
          <button
            type="button"
            className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
            disabled={cmdBusy.doctor}
            onClick={() => runCmd("doctor")}
          >
            {cmdBusy.doctor ? "⟳ Running…" : "🩺 Doctor"}
          </button>
        </div>
        {(cmdResult.index || cmdResult.graph || cmdResult.doctor) && (
          <pre className="font-mono text-[0.76rem] text-muted-foreground bg-[oklch(10% 0.007 210)] border rounded-md px-3.5 py-2.5 whitespace-pre-wrap m-0">
            {[cmdResult.index, cmdResult.graph, cmdResult.doctor].filter(Boolean).join("\n\n")}
          </pre>
        )}
        {indexStatus && (
          <div className="flex gap-[18px] flex-wrap text-[var(--t3)] text-xs">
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

      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
        <div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Initialization Sequence</div>
        <div className="flex flex-col gap-[11px]">
          {(
            [
              ["01", "Create workspace", "brainiak workspace create --id <name>"],
              ["02", "Register model provider", "brainiak model add"],
              ["03", "Configure subagent", "brainiak subagent create"],
              ["04", "Build knowledge index", "brainiak index rebuild --workspace <id>"],
              ["05", "Attach MCP server", "brainiak mcp start"],
            ] as [string, string, string][]
          ).map(([n, label, cmd]) => (
            <div key={n} className="flex gap-3.5 items-baseline">
              <span className="w-5 shrink-0 font-mono text-[0.67rem] text-primary">
                {n}
              </span>
              <span className="text-[0.83rem] text-muted-foreground flex-1">{label}</span>
              <code>{cmd}</code>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
