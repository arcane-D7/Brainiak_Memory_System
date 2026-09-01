import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import type { G3Edge, G3Node } from "../graph/GraphWebGL";
import { GraphWebGL } from "../graph/GraphWebGL";
import { GraphExplorer } from "../graph/GraphExplorer";
import { usePersistedState } from "../hooks/usePersistedState";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { GraphData } from "../types";

const KIND_COLOR: Record<
	string,
	"g" | "b" | "p" | "a" | "r" | "m" | "c" | "v"
> = { file: "b", function: "g", class: "p", module: "a", type: "r" };

/** Empty-state for graph views: explains WHY it is empty and offers the fix. */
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
			{freshness === "pending" || freshness === "stale" ? (
				<span style={{ color: "var(--t3)", fontSize: "0.78rem", maxWidth: 420 }}>
					The index is reconciling filesystem changes. The graph is built
					after the index is fresh — rebuild it now, or come back once the
					index settles.
				</span>
			) : (
				<span style={{ color: "var(--t3)", fontSize: "0.78rem", maxWidth: 420 }}>
					Run the index first (Overview → Rebuild index), then rebuild the
					graph here.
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
	// Unified workspace selection: follows the sidebar's global selector.
	// (Before, this page kept a separate persisted selector that silently
	// diverged from the sidebar — the root cause of "the graph is empty".)
	const currentWorkspace = useDashboardStore((s) => s.currentWorkspace);
	const setCurrentWorkspace = useDashboardStore((s) => s.setCurrentWorkspace);
	const { workspaces, wsId, setWsId } = {
		workspaces: useDashboardStore((s) => s.workspaces),
		wsId: currentWorkspace,
		setWsId: setCurrentWorkspace,
	};
	const [searchParams] = useSearchParams();
	const focus = searchParams.get("focus");
	const [graph, setGraph] = useState<GraphData | null>(null);
	const [filter, setFilter] = usePersistedState("brainiak:graph:filter", "");
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState("");
const [viewTab, setViewTab] = usePersistedState<"table" | "3d" | "webgl" | "explorer">(
				"brainiak:graph:viewTab",
				"explorer",
	);

	// Auto-load the graph when wsId changes
	useEffect(() => {
		if (wsId) {
			setLoading(true);
			setError("");
			api.graph
				.get(wsId)
				.then((d) => setGraph(d))
				.catch((e) => setError(String(e)))
				.finally(() => setLoading(false));
		}
	}, [wsId]);

	const load = async () => {
		if (!wsId) {
			setError("Select a workspace first.");
			return;
		}
		setLoading(true);
		setError("");
		try {
			setGraph((await api.graph.get(wsId)) as GraphData);
		} catch (e) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	};

	const filtered =
		graph?.nodes?.filter(
			(n) =>
				!filter ||
				n.label.toLowerCase().includes(filter.toLowerCase()) ||
				n.kind.toLowerCase().includes(filter.toLowerCase()),
		) ?? [];

	// Convert to G3 format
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

		const GTab = ({ id, label }: { id: "table" | "webgl" | "explorer"; label: string }) => (
		<button
			type="button"
			onClick={() => setViewTab(id)}
			style={{
				padding: "6px 18px",
				background: "transparent",
				border: "none",
				borderBottom: `2px solid ${viewTab === id ? "var(--gold)" : "transparent"}`,
				color: viewTab === id ? "var(--t1)" : "var(--t3)",
				cursor: "pointer",
				fontSize: "0.78rem",
				fontWeight: 600,
				letterSpacing: "0.05em",
				textTransform: "uppercase",
				fontFamily: "inherit",
				transition: "color 0.15s",
			}}
		>
			{label}
		</button>
	);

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
					>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name || w.id}
							</option>
						))}
					</select>
					<button
						type="button"
						className="btn"
						onClick={load}
						disabled={loading}
					>
						{loading ? "Loading…" : "Load Graph"}
					</button>
				</div>
				{error && (
					<div className="msg-err" style={{ marginTop: 8 }}>
						{error}
					</div>
				)}
			</div>
			{graph && (
				<>
					<div className="stat-strip">
						<div className="stat-cell">
							<div className="stat-label">Nodes</div>
							<div className="stat-value">{graph.nodes?.length ?? 0}</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Edges</div>
							<div className="stat-value">{graph.edges?.length ?? 0}</div>
						</div>
					</div>

					{/* View tabs */}
					<div
						style={{
							display: "flex",
							borderBottom: "1px solid var(--border)",
							marginBottom: 16,
						}}
					>
						<GTab id="explorer" label="Explore" />
						<GTab id="webgl" label="Full graph" />
						<GTab id="table" label="Table" />
					</div>

{viewTab === "explorer" && (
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
								<GraphExplorer
									nodes={g3nodes}
									edges={g3edges}
									workspaceLabel={wsId || null}
									height={580}
								/>
							)}
						</div>
					)}

					{viewTab === "webgl" && (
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
								<GraphWebGL
									nodes={g3nodes}
									edges={g3edges}
									height={580}
									active={viewTab === "webgl" && document.visibilityState !== "hidden"}
									onSelect={(node) => {
										if (node.file_path) {
											setFilter(node.file_path);
										}
									}}
								/>
							)}
						</div>
					)}

					{viewTab === "table" && (
						<div className="card">
							<input
								className="field"
								style={{ marginBottom: 14 }}
								placeholder="Filter by label or kind…"
								value={filter}
								onChange={(e) => setFilter(e.target.value)}
							/>
							{filtered.length === 0 ? (
								<div style={{ color: "var(--t3)", fontSize: "0.82rem" }}>
									No nodes. Run{" "}
									<code>brainiak index rebuild --workspace {wsId}</code> first.
								</div>
							) : (
								<table className="tbl">
									<thead>
										<tr>
											<th>Kind</th>
											<th>Label</th>
											<th>Path</th>
											<th>Edges</th>
										</tr>
									</thead>
									<tbody>
										{filtered.slice(0, 200).map((n, i) => (
											<tr key={n.id || i}>
												<td>
													<Bdg color={KIND_COLOR[n.kind] ?? "m"}>{n.kind}</Bdg>
												</td>
												<td>{n.label}</td>
												<td
													style={{
														fontFamily: "'JetBrains Mono', monospace",
														fontSize: "0.74rem",
														color: "var(--t3)",
													}}
												>
													{n.path ?? "—"}
												</td>
												<td style={{ color: "var(--t3)" }}>
													{n.edge_count ?? "—"}
												</td>
											</tr>
										))}
									</tbody>
								</table>
							)}
							{filtered.length > 200 && (
								<div
									style={{
										color: "var(--t3)",
										fontSize: "0.78rem",
										marginTop: 8,
									}}
								>
									Showing 200 of {filtered.length} nodes.
								</div>
							)}
						</div>
					)}

					{viewTab === "table" &&
						(graph.edges ?? []).length > 0 &&
						(() => {
							const nodeById = Object.fromEntries(
								(graph.nodes ?? []).map((n) => [n.id, n]),
							);
							const resolveLabel = (id: string) => nodeById[id]?.label ?? id;
							const resolveKind = (id: string) => nodeById[id]?.kind;
							return (
								<div className="card">
									<div className="card-title">Edges (first 100)</div>
									<table className="tbl">
										<thead>
											<tr>
												<th>From</th>
												<th>Relation</th>
												<th>To</th>
											</tr>
										</thead>
										<tbody>
											{(graph.edges ?? []).slice(0, 100).map((e) => (
												<tr key={`${e.from}-${e.to}-${e.kind}`}>
													<td>
														{resolveKind(e.from) && (
															<Bdg
																color={
																	KIND_COLOR[resolveKind(e.from) ?? ""] ?? "m"
																}
															>
																{resolveKind(e.from)}
															</Bdg>
														)}
														<span
															style={{
																marginLeft: 6,
																fontFamily: "'JetBrains Mono', monospace",
																fontSize: "0.75rem",
																color: "var(--blue)",
															}}
														>
															{resolveLabel(e.from)}
														</span>
													</td>
													<td>
														<Bdg color="a">{e.kind}</Bdg>
													</td>
													<td>
														{resolveKind(e.to) && (
															<Bdg
																color={
																	KIND_COLOR[resolveKind(e.to) ?? ""] ?? "m"
																}
															>
																{resolveKind(e.to)}
															</Bdg>
														)}
														<span
															style={{
																marginLeft: 6,
																fontFamily: "'JetBrains Mono', monospace",
																fontSize: "0.75rem",
																color: "var(--purple)",
															}}
														>
															{resolveLabel(e.to)}
														</span>
													</td>
												</tr>
											))}
										</tbody>
									</table>
								</div>
							);
						})()}
				</>
			)}
		</div>
	);
}
