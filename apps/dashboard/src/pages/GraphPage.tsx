import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import { GraphView, type G3Node, type G3Edge } from "../graph/GraphView";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { GraphData } from "../types";

/** Empty-state: explains WHY the graph is empty and offers the fix. */
function GraphEmptyState({
	wsId,
	onRebuilt,
}: {
	wsId: string;
	onRebuilt: () => void;
}) {
	const [index, setIndex] = useState<Record<string, unknown> | null>(null);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState("");

	useEffect(() => {
		if (!wsId) return;
		api.ops
			.indexStatus(wsId)
			.then((s) => setIndex(s as Record<string, unknown>))
			.catch(() => setIndex(null));
	}, [wsId]);

	const rebuild = async () => {
		setBusy(true);
		setError("");
		try {
			await api.ops.graphRebuild(wsId);
			onRebuilt();
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	};

	const freshness = (index?.freshness as string) ?? null;
	const stale = (index?.stale_reason as string) ?? null;

	return (
		<div
			style={{
				height: 580,
				display: "flex",
				flexDirection: "column",
				alignItems: "center",
				justifyContent: "center",
				gap: 10,
				color: "var(--t2)",
				fontSize: "0.85rem",
				padding: 24,
				textAlign: "center",
			}}
		>
			<div style={{ fontSize: "2rem" }} aria-hidden="true">
				◌
			</div>
			<strong style={{ color: "var(--t1)", fontSize: "0.95rem" }}>
				No graph for this workspace yet
			</strong>
			{freshness && (
				<span style={{ color: "var(--t3)", fontSize: "0.78rem" }}>
					Index freshness: {freshness}
					{stale ? ` — ${stale}` : ""}
				</span>
			)}
			<button type="button" className="btn" onClick={() => void rebuild()} disabled={busy}>
				{busy ? "Rebuilding graph…" : "Rebuild graph"}
			</button>
			{error && <div className="msg-err">{error}</div>}
		</div>
	);
}

export default function GraphPage() {
	// Unified workspace selection (same as the sidebar)
	const currentWorkspace = useDashboardStore((s) => s.currentWorkspace);
	const setCurrentWorkspace = useDashboardStore((s) => s.setCurrentWorkspace);
	const workspaces = useDashboardStore((s) => s.workspaces);
	const wsId = currentWorkspace;
	const setWsId = setCurrentWorkspace;
	const [searchParams] = useSearchParams();
	const focus = searchParams.get("focus");

	const [graph, setGraph] = useState<GraphData | null>(null);
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState("");
	const [fetchMs, setFetchMs] = useState<number | null>(null);
	const [logs, setLogs] = useState<string[]>([]);

	const log = (line: string) => {
		const ts = new Date().toISOString().slice(11, 23);
		setLogs((l) => [...l.slice(-40), `[${ts}] ${line}`]);
	};

	// Auto-load when the workspace changes
	useEffect(() => {
		if (!wsId) return;
		let cancelled = false;
		setLoading(true);
		setError("");
		log(`fetching graph for "${wsId}"…`);
		const t0 = performance.now();
		api.graph
			.get(wsId)
			.then((d) => {
				if (cancelled) return;
				const ms = Math.round(performance.now() - t0);
				setFetchMs(ms);
				log(`graph loaded in ${ms}ms — ${(d.nodes ?? []).length} nodes, ${(d.edges ?? []).length} edges`);
				setGraph(d);
			})
			.catch((e) => {
				if (cancelled) return;
				log(`ERROR: ${String(e).slice(0, 120)}`);
				setError(String(e));
			})
			.finally(() => !cancelled && setLoading(false));
		return () => {
			cancelled = true;
		};
	}, [wsId]);

	// Manual reload
	const load = async () => {
		if (!wsId) return;
		setLoading(true);
		setError("");
		const t0 = performance.now();
		log(`manual reload for "${wsId}"…`);
		try {
			const d = (await api.graph.get(wsId)) as GraphData;
			setFetchMs(Math.round(performance.now() - t0));
			log(`reload OK in ${Math.round(performance.now() - t0)}ms`);
			setGraph(d);
		} catch (e) {
			log(`ERROR: ${String(e).slice(0, 120)}`);
			setError(String(e));
		} finally {
			setLoading(false);
		}
	};

	// G3 contract mapping
	const g3nodes: G3Node[] = (graph?.nodes ?? []).map((n) => ({
		id: n.id,
		label: n.label,
		node_type: n.kind,
		file_path: n.path,
		metadata: { edge_count: n.edge_count },
	}));
	const g3edges: G3Edge[] = (graph?.edges ?? []).map((e) => ({
		source_id: e.from,
		target_id: e.to,
		edge_type: e.kind,
		weight: 1,
	}));

	return (
		<div className="page">
			<PageHead prefix="sys.07" title="Knowledge Graph" />
			<div className="card">
				<div className="frow">
					<select
						className="field"
						style={{ width: "auto", minWidth: 160 }}
						value={wsId}
						onChange={(e) => setWsId(e.target.value)}
						aria-label="Select workspace"
					>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name || w.id}
							</option>
						))}
					</select>
					<button type="button" className="btn" onClick={() => void load()} disabled={loading}>
						{loading ? "Loading…" : "Reload graph"}
					</button>
					{focus && (
						<span style={{ fontSize: "0.75rem", color: "var(--cyan)", fontFamily: "'JetBrains Mono',monospace" }}>
							focus: {decodeURIComponent(focus).slice(0, 60)}
						</span>
					)}
					{fetchMs !== null && (
						<span style={{ fontSize: "0.75rem", color: "var(--t3)", fontFamily: "'JetBrains Mono',monospace" }}>
							last fetch: {fetchMs}ms
						</span>
					)}
				</div>
				{error && (
					<div className="msg-err" style={{ marginTop: 8 }}>
						{error}
					</div>
				)}
			</div>

			{loading && !graph && (
				<div className="card" style={{ textAlign: "center", color: "var(--t3)" }}>
					Fetching graph… (first load builds the layout server-side)
				</div>
			)}

			{graph && (
				<div
					className="card"
					style={{ padding: 0, overflow: "hidden", borderRadius: 8 }}
				>
					{g3nodes.length === 0 ? (
						<GraphEmptyState
							wsId={wsId}
							onRebuilt={() => {
								void load();
							}}
						/>
					) : (
						<GraphView
							nodes={g3nodes}
							edges={g3edges}
							height={620}
							onSelect={(node) => {
								if (node.file_path) {
									log(`selected: ${node.label} (${node.node_type}) — ${node.file_path}`);
								}
							}}
						/>
					)}
				</div>
			)}

			{/* Debug HUD — logs so you can see exactly what happens */}
			{logs.length > 0 && (
				<details className="card" style={{ padding: 0 }}>
					<summary
						style={{
							cursor: "pointer",
							padding: "10px 18px",
							fontSize: "0.75rem",
							color: "var(--t2)",
							fontFamily: "'JetBrains Mono',monospace",
							userSelect: "none",
						}}
					>
						Debug log ({logs.length})
					</summary>
					<pre
						style={{
							margin: 0,
							padding: "0 18px 12px",
							fontSize: "0.68rem",
							lineHeight: 1.7,
							color: "var(--t3)",
							fontFamily: "'JetBrains Mono',monospace",
							maxHeight: 180,
							overflowY: "auto",
						}}
					>
						{logs.join("\n")}
					</pre>
				</details>
			)}
		</div>
	);
}
