import { useEffect, useState, useCallback } from "react";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";

interface DashboardData {
	total_requests?: number;
	errors?: number;
	providers?: number;
	models?: number;
	avg_latency_ms?: number;
	avg_tokens_per_second?: number;
}

interface ModelStats {
	stats: Array<{
		model: string;
		requests: number;
		avg_latency_ms: number;
		avg_tokens_per_second: number;
		errors: number;
	}>;
	rankings: Array<{
		model_id: string;
		category: string;
		score: number;
		rank: number;
	}>;
}

interface ProviderStats {
	provider: string;
	requests: number;
	avg_latency_ms: number;
	error_rate: number;
	rate_limit_count: number;
}

interface RedactionStats {
	total_secrets_redacted: number;
	by_workspace: Record<string, number>;
}

interface ContextStats {
	total_context_tokens: number;
	avg_per_request: number;
	total_skills_injected: number;
	total_tools_injected: number;
}

interface ErrorStats {
	total_errors: number;
	by_error_type: Record<string, number>;
	by_status_code: Record<string, number>;
}

interface RequestLog {
	total: number;
	offset: number;
	limit: number;
	entries: Array<{
		request_id: string;
		timestamp: string;
		provider: string;
		model: string;
		status: number;
		latency_ms: number;
		input_tokens: number;
		output_tokens: number;
		streaming: boolean;
	}>;
}

interface ToolEvents {
	summary: {
		total_calls: number;
		by_tool: Record<string, number>;
		by_status: Record<string, number>;
	};
	recent: Array<{
		request_id: string;
		tool_name: string;
		result_status: string;
		duration_ms: number;
		redacted: boolean;
		timestamp: string;
	}>;
}

interface RoutingDecisions {
	provider_distribution: Record<string, number>;
	model_distribution: Record<string, number>;
	policy_decision_distribution: Record<string, number>;
	fallback_stats: {
		total_fallbacks: number;
		by_reason: Record<string, number>;
	};
	recent: Array<{
		request_id: string;
		provider: string;
		model: string;
		policy_decision: string;
		timestamp: string;
	}>;
}

type Tab = "overview" | "models" | "providers" | "request-log" | "tool-events" | "routing";

export default function GatewayMetricsPage() {
	const [tab, setTab] = useState<Tab>("overview");
	const [dashboard, setDashboard] = useState<DashboardData | null>(null);
	const [modelStats, setModelStats] = useState<ModelStats | null>(null);
	const [providerStats, setProviderStats] = useState<ProviderStats[]>([]);
	const [redactions, setRedactions] = useState<RedactionStats | null>(null);
	const [contextStats, setContextStats] = useState<ContextStats | null>(null);
	const [errorStats, setErrorStats] = useState<ErrorStats | null>(null);
	const [requestLog, setRequestLog] = useState<RequestLog | null>(null);
	const [toolEvents, setToolEvents] = useState<ToolEvents | null>(null);
	const [routing, setRouting] = useState<RoutingDecisions | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [loading, setLoading] = useState(false);

	const fetchAll = useCallback(async () => {
		setLoading(true);
		setError(null);
		try {
			const [dash, models, providers, reds, ctx, errs, log, tools, routes] =
				await Promise.allSettled([
					api.gateway.dashboard(),
					api.gateway.metricsModels(),
					api.gateway.metricsProviders(),
					api.gateway.metricsRedactions(),
					api.gateway.metricsContext(),
					api.gateway.metricsErrors(),
					api.gateway.requestLog({ limit: 20 }),
					api.gateway.toolEvents(),
					api.gateway.routingDecisions(),
				]);

			if (dash.status === "fulfilled") setDashboard(dash.value as DashboardData);
			if (models.status === "fulfilled") setModelStats(models.value as ModelStats);
			if (providers.status === "fulfilled") setProviderStats(providers.value as ProviderStats[]);
			if (reds.status === "fulfilled") setRedactions(reds.value as RedactionStats);
			if (ctx.status === "fulfilled") setContextStats(ctx.value as ContextStats);
			if (errs.status === "fulfilled") setErrorStats(errs.value as ErrorStats);
			if (log.status === "fulfilled") setRequestLog(log.value as RequestLog);
			if (tools.status === "fulfilled") setToolEvents(tools.value as ToolEvents);
			if (routes.status === "fulfilled") setRouting(routes.value as RoutingDecisions);
		} catch (e) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		fetchAll();
		// Visible auto-refresh (audit §16.4): poll only while the page is
		// visible, and surface the interval + toggle in the UI.
		const interval = setInterval(() => {
			if (!document.hidden) fetchAll();
		}, 10000);
		const onVis = () => {
			if (!document.hidden) fetchAll();
		};
		document.addEventListener("visibilitychange", onVis);
		return () => {
			clearInterval(interval);
			document.removeEventListener("visibilitychange", onVis);
		};
	}, [fetchAll]);

	const tabs: Array<{ id: Tab; label: string }> = [
		{ id: "overview", label: "Overview" },
		{ id: "models", label: "Models" },
		{ id: "providers", label: "Providers" },
		{ id: "request-log", label: "Request Log" },
		{ id: "tool-events", label: "Tool Events" },
		{ id: "routing", label: "Routing" },
	];

	return (
		<div className="page">
			<PageHead prefix="gw.01" title="Gateway Metrics" />
			<div style={{ fontSize: "0.75rem", color: "var(--t3)", marginBottom: 8 }} aria-live="polite">
				Auto-refresh every 10s while this tab is visible.
			</div>

			{error && <div className="msg-err">{error}</div>}

			<div className="tag-row" style={{ marginBottom: 16, flexWrap: "wrap" }}>
				{tabs.map((t) => (
					<button
						key={t.id}
						className={`btn ${tab === t.id ? "" : "btn-ghost"}`}
						onClick={() => setTab(t.id)}
						style={{ fontSize: "0.8rem" }}
					>
						{t.label}
					</button>
				))}
				<button
					className="btn btn-ghost"
					onClick={fetchAll}
					disabled={loading}
					style={{ fontSize: "0.8rem", marginLeft: "auto" }}
				>
					{loading ? "Refreshing…" : "Refresh"}
				</button>
			</div>

			{tab === "overview" && (
				<>
					<div className="stat-strip">
						<div className="stat-cell">
							<div className="stat-label">Total Requests</div>
							<div className="stat-value">{dashboard?.total_requests ?? "—"}</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Errors</div>
							<div className="stat-value">
								<span className={`dot ${errorStats && errorStats.total_errors > 0 ? "dot-r" : "dot-g dot-live"}`} />
								{dashboard?.errors ?? errorStats?.total_errors ?? 0}
							</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Providers</div>
							<div className="stat-value">{dashboard?.providers ?? "—"}</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Models</div>
							<div className="stat-value">{dashboard?.models ?? "—"}</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Avg Latency</div>
							<div className="stat-value">
								{dashboard?.avg_latency_ms ? `${Math.round(dashboard.avg_latency_ms)}ms` : "—"}
							</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Avg Tokens/s</div>
							<div className="stat-value">
								{dashboard?.avg_tokens_per_second ? Math.round(dashboard.avg_tokens_per_second) : "—"}
							</div>
						</div>
					</div>

					<div className="fg2">
						<div className="card">
							<div className="card-title">Secrets Redacted</div>
							<div className="stat-value" style={{ fontSize: "1.8rem", margin: "8px 0" }}>
								{redactions?.total_secrets_redacted ?? 0}
							</div>
							{redactions?.by_workspace && Object.keys(redactions.by_workspace).length > 0 && (
								<table className="tbl">
									<thead>
										<tr><th>Workspace</th><th>Redactions</th></tr>
									</thead>
									<tbody>
										{Object.entries(redactions.by_workspace).map(([ws, count]) => (
											<tr key={ws}><td>{ws}</td><td>{count}</td></tr>
										))}
									</tbody>
								</table>
							)}
						</div>

						<div className="card">
							<div className="card-title">Context Injection</div>
							<div className="stat-strip" style={{ marginTop: 8 }}>
								<div className="stat-cell">
									<div className="stat-label">Total Tokens</div>
									<div className="stat-value">{contextStats?.total_context_tokens ?? 0}</div>
								</div>
								<div className="stat-cell">
									<div className="stat-label">Avg/Request</div>
									<div className="stat-value">{contextStats?.avg_per_request ? Math.round(contextStats.avg_per_request) : 0}</div>
								</div>
								<div className="stat-cell">
									<div className="stat-label">Skills</div>
									<div className="stat-value">{contextStats?.total_skills_injected ?? 0}</div>
								</div>
								<div className="stat-cell">
									<div className="stat-label">Tools</div>
									<div className="stat-value">{contextStats?.total_tools_injected ?? 0}</div>
								</div>
							</div>
						</div>
					</div>

					{errorStats && errorStats.total_errors > 0 && (
						<div className="card">
							<div className="card-title">Error Breakdown</div>
							<div className="fg2">
								<div>
									<div className="sub-label">By Error Type</div>
									<table className="tbl">
										<thead><tr><th>Type</th><th>Count</th></tr></thead>
										<tbody>
											{Object.entries(errorStats.by_error_type).map(([type, count]) => (
												<tr key={type}><td>{type}</td><td>{count}</td></tr>
											))}
										</tbody>
									</table>
								</div>
								<div>
									<div className="sub-label">By Status Code</div>
									<table className="tbl">
										<thead><tr><th>Code</th><th>Count</th></tr></thead>
										<tbody>
											{Object.entries(errorStats.by_status_code).map(([code, count]) => (
												<tr key={code}><td>{code}</td><td>{count}</td></tr>
											))}
										</tbody>
									</table>
								</div>
							</div>
						</div>
					)}
				</>
			)}

			{tab === "models" && modelStats && (
				<>
					<div className="card">
						<div className="card-title">Model Performance</div>
						<table className="tbl">
							<thead>
								<tr><th>Model</th><th>Requests</th><th>Avg Latency</th><th>Avg Tokens/s</th><th>Errors</th></tr>
							</thead>
							<tbody>
								{modelStats.stats.map((s) => (
									<tr key={s.model}>
										<td>{s.model}</td>
										<td>{s.requests}</td>
										<td>{Math.round(s.avg_latency_ms)}ms</td>
										<td>{Math.round(s.avg_tokens_per_second)}</td>
										<td>{s.errors}</td>
									</tr>
								))}
							</tbody>
						</table>
					</div>

					{modelStats.rankings.length > 0 && (
						<div className="card">
							<div className="card-title">Model Rankings</div>
							<table className="tbl">
								<thead>
									<tr><th>Rank</th><th>Model</th><th>Category</th><th>Score</th></tr>
								</thead>
								<tbody>
									{modelStats.rankings.map((r) => (
										<tr key={r.model_id}>
											<td>{r.rank}</td>
											<td>{r.model_id}</td>
											<td><span className="bdg">{r.category}</span></td>
											<td>{(r.score * 100).toFixed(1)}%</td>
										</tr>
									))}
								</tbody>
							</table>
						</div>
					)}
				</>
			)}

			{tab === "providers" && (
				<div className="card">
					<div className="card-title">Provider Statistics</div>
					{providerStats.length === 0 ? (
						<div className="sub-label">No provider data available</div>
					) : (
						<table className="tbl">
							<thead>
								<tr><th>Provider</th><th>Requests</th><th>Avg Latency</th><th>Error Rate</th><th>Rate Limits</th></tr>
							</thead>
							<tbody>
								{providerStats.map((p) => (
									<tr key={p.provider}>
										<td>{p.provider}</td>
										<td>{p.requests}</td>
										<td>{Math.round(p.avg_latency_ms)}ms</td>
										<td>
											<span className={`dot ${p.error_rate > 0.05 ? "dot-r" : "dot-g dot-live"}`} />
											{(p.error_rate * 100).toFixed(1)}%
										</td>
										<td>{p.rate_limit_count}</td>
									</tr>
								))}
							</tbody>
						</table>
					)}
				</div>
			)}

			{tab === "request-log" && requestLog && (
				<div className="card">
					<div className="card-title">Recent Requests ({requestLog.total} total)</div>
					<table className="tbl">
						<thead>
							<tr><th>Time</th><th>Request ID</th><th>Provider</th><th>Model</th><th>Status</th><th>Latency</th><th>Tokens</th></tr>
						</thead>
						<tbody>
							{requestLog.entries.map((e) => (
								<tr key={e.request_id}>
									<td style={{ fontSize: "0.75rem", color: "var(--t3)" }}>{e.timestamp.slice(11, 19)}</td>
									<td style={{ fontFamily: "var(--mono)", fontSize: "0.75rem" }}>{e.request_id.slice(0, 12)}…</td>
									<td>{e.provider}</td>
									<td>{e.model}</td>
									<td>
										<span className={`bdg ${e.status >= 200 && e.status < 300 ? "" : "bdg-r"}`}>{e.status}</span>
									</td>
									<td>{e.latency_ms}ms</td>
									<td>{e.input_tokens + e.output_tokens}</td>
								</tr>
							))}
						</tbody>
					</table>
				</div>
			)}

			{tab === "tool-events" && toolEvents && (
				<>
					<div className="stat-strip">
						<div className="stat-cell">
							<div className="stat-label">Total Tool Calls</div>
							<div className="stat-value">{toolEvents.summary.total_calls}</div>
						</div>
						<div className="stat-cell">
							<div className="stat-label">Unique Tools</div>
							<div className="stat-value">{Object.keys(toolEvents.summary.by_tool).length}</div>
						</div>
					</div>

					<div className="fg2">
						<div className="card">
							<div className="card-title">Calls by Tool</div>
							<table className="tbl">
								<thead><tr><th>Tool</th><th>Calls</th></tr></thead>
								<tbody>
									{Object.entries(toolEvents.summary.by_tool).map(([tool, count]) => (
										<tr key={tool}><td>{tool}</td><td>{count}</td></tr>
									))}
								</tbody>
							</table>
						</div>
						<div className="card">
							<div className="card-title">Calls by Status</div>
							<table className="tbl">
								<thead><tr><th>Status</th><th>Count</th></tr></thead>
								<tbody>
									{Object.entries(toolEvents.summary.by_status).map(([status, count]) => (
										<tr key={status}><td>{status}</td><td>{count}</td></tr>
									))}
								</tbody>
							</table>
						</div>
					</div>

					<div className="card">
						<div className="card-title">Recent Tool Events</div>
						<table className="tbl">
							<thead>
								<tr><th>Time</th><th>Tool</th><th>Status</th><th>Duration</th><th>Redacted</th></tr>
							</thead>
							<tbody>
								{toolEvents.recent.map((e, i) => (
									<tr key={i}>
										<td style={{ fontSize: "0.75rem", color: "var(--t3)" }}>{e.timestamp.slice(11, 19)}</td>
										<td>{e.tool_name}</td>
										<td><span className="bdg">{e.result_status}</span></td>
										<td>{e.duration_ms}ms</td>
										<td>{e.redacted ? <span className="bdg">🔒</span> : "—"}</td>
									</tr>
								))}
							</tbody>
						</table>
					</div>
				</>
			)}

			{tab === "routing" && routing && (
				<>
					<div className="stat-strip">
						<div className="stat-cell">
							<div className="stat-label">Total Fallbacks</div>
							<div className="stat-value">{routing.fallback_stats.total_fallbacks}</div>
						</div>
					</div>

					<div className="fg2">
						<div className="card">
							<div className="card-title">Provider Distribution</div>
							<table className="tbl">
								<thead><tr><th>Provider</th><th>Requests</th></tr></thead>
								<tbody>
									{Object.entries(routing.provider_distribution).map(([p, c]) => (
										<tr key={p}><td>{p}</td><td>{c}</td></tr>
									))}
								</tbody>
							</table>
						</div>
						<div className="card">
							<div className="card-title">Model Distribution</div>
							<table className="tbl">
								<thead><tr><th>Model</th><th>Requests</th></tr></thead>
								<tbody>
									{Object.entries(routing.model_distribution).map(([m, c]) => (
										<tr key={m}><td>{m}</td><td>{c}</td></tr>
									))}
								</tbody>
							</table>
						</div>
					</div>

					<div className="card">
						<div className="card-title">Policy Decisions</div>
						<table className="tbl">
							<thead><tr><th>Decision</th><th>Count</th></tr></thead>
							<tbody>
								{Object.entries(routing.policy_decision_distribution).map(([d, c]) => (
									<tr key={d}><td><span className="bdg">{d}</span></td><td>{c}</td></tr>
								))}
							</tbody>
						</table>
					</div>

					{routing.fallback_stats.total_fallbacks > 0 && (
						<div className="card">
							<div className="card-title">Fallback Reasons</div>
							<table className="tbl">
								<thead><tr><th>Reason</th><th>Count</th></tr></thead>
								<tbody>
									{Object.entries(routing.fallback_stats.by_reason).map(([r, c]) => (
										<tr key={r}><td>{r}</td><td>{c}</td></tr>
									))}
								</tbody>
							</table>
						</div>
					)}
				</>
			)}
		</div>
	);
}