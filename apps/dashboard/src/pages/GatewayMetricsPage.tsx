import { useEffect, useState, useCallback } from "react";
import { cn } from "@/lib/utils";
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
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="gw.01" title="Gateway Metrics" />
			<div aria-live="polite"className="text-xs text-[var(--t3)] mb-2">
				Auto-refresh every 10s while this tab is visible.
			</div>

			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}

			<div className="mt-1.5 flex flex-wrap gap-[5px] mb-4 flex-wrap" >
				{tabs.map((t) => (
					<button
key={t.id}
className={cn(
	tab === t.id
		? "inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px"
		: "inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)]",
	"text-[0.8rem]",
)}
onClick={() => setTab(t.id)}  >
						{t.label}
					</button>
				))}
				<button
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.8rem] ml-auto"
onClick={fetchAll}
disabled={loading}  >
					{loading ? "Refreshing…" : "Refresh"}
				</button>
			</div>

			{tab === "overview" && (
				<>
					<div className="mb-3 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-px overflow-hidden rounded-lg border border-border bg-[var(--border)]">
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Total Requests</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{dashboard?.total_requests ?? "—"}</div>
						</div>
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Errors</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
								<span className={`inline-block size-1.5 rounded-full shrink-0 align-middle mr-1${errorStats && errorStats.total_errors > 0 ? "bg-[var(--danger)]" : "bg-[var(--accent)] shadow-[0_0_5px_oklch(68%_0.11_152/0.5)] animate-[pulse-glow_2.8s_ease-in-out_infinite]"}`} />
								{dashboard?.errors ?? errorStats?.total_errors ?? 0}
							</div>
						</div>
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Providers</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{dashboard?.providers ?? "—"}</div>
						</div>
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Models</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{dashboard?.models ?? "—"}</div>
						</div>
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Avg Latency</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
								{dashboard?.avg_latency_ms ? `${Math.round(dashboard.avg_latency_ms)}ms` : "—"}
							</div>
						</div>
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Avg Tokens/s</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
								{dashboard?.avg_tokens_per_second ? Math.round(dashboard.avg_tokens_per_second) : "—"}
							</div>
						</div>
					</div>

					<div className="grid grid-cols-2 gap-[9px]">
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Secrets Redacted</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)] text-[1.8rem] mt-2 mb-2 mr-0 ml-0" >
								{redactions?.total_secrets_redacted ?? 0}
							</div>
							{redactions?.by_workspace && Object.keys(redactions.by_workspace).length > 0 && (
								<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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

						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Context Injection</div>
							<div className="mb-3 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-px overflow-hidden rounded-lg border border-border bg-[var(--border)] mt-2" >
								<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Total Tokens</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{contextStats?.total_context_tokens ?? 0}</div>
								</div>
								<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Avg/Request</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{contextStats?.avg_per_request ? Math.round(contextStats.avg_per_request) : 0}</div>
								</div>
								<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Skills</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{contextStats?.total_skills_injected ?? 0}</div>
								</div>
								<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Tools</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{contextStats?.total_tools_injected ?? 0}</div>
								</div>
							</div>
						</div>
					</div>

					{errorStats && errorStats.total_errors > 0 && (
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Error Breakdown</div>
							<div className="grid grid-cols-2 gap-[9px]">
								<div>
									<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">By Error Type</div>
									<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
										<thead><tr><th>Type</th><th>Count</th></tr></thead>
										<tbody>
											{Object.entries(errorStats.by_error_type).map(([type, count]) => (
												<tr key={type}><td>{type}</td><td>{count}</td></tr>
											))}
										</tbody>
									</table>
								</div>
								<div>
									<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">By Status Code</div>
									<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
					<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
						<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Model Performance</div>
						<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Model Rankings</div>
							<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
								<thead>
									<tr><th>Rank</th><th>Model</th><th>Category</th><th>Score</th></tr>
								</thead>
								<tbody>
									{modelStats.rankings.map((r) => (
										<tr key={r.model_id}>
											<td>{r.rank}</td>
											<td>{r.model_id}</td>
											<td><span className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap">{r.category}</span></td>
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
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Provider Statistics</div>
					{providerStats.length === 0 ? (
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">No provider data available</div>
					) : (
						<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
											<span className={`inline-block size-1.5 rounded-full shrink-0 align-middle mr-1${p.error_rate > 0.05 ? "bg-[var(--danger)]" : "bg-[var(--accent)] shadow-[0_0_5px_oklch(68%_0.11_152/0.5)] animate-[pulse-glow_2.8s_ease-in-out_infinite]"}`} />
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
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Recent Requests ({requestLog.total} total)</div>
					<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
						<thead>
							<tr><th>Time</th><th>Request ID</th><th>Provider</th><th>Model</th><th>Status</th><th>Latency</th><th>Tokens</th></tr>
						</thead>
						<tbody>
							{requestLog.entries.map((e) => (
								<tr key={e.request_id}>
									<td className="text-xs text-[var(--t3)]">{e.timestamp.slice(11, 19)}</td>
									<td className="font-mono text-xs">{e.request_id.slice(0, 12)}…</td>
									<td>{e.provider}</td>
									<td>{e.model}</td>
									<td>
										<span className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap${e.status >= 200 && e.status < 300 ? "" : "bdg-r"}`}>{e.status}</span>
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
					<div className="mb-3 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-px overflow-hidden rounded-lg border border-border bg-[var(--border)]">
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Total Tool Calls</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{toolEvents.summary.total_calls}</div>
						</div>
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Unique Tools</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{Object.keys(toolEvents.summary.by_tool).length}</div>
						</div>
					</div>

					<div className="grid grid-cols-2 gap-[9px]">
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Calls by Tool</div>
							<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
								<thead><tr><th>Tool</th><th>Calls</th></tr></thead>
								<tbody>
									{Object.entries(toolEvents.summary.by_tool).map(([tool, count]) => (
										<tr key={tool}><td>{tool}</td><td>{count}</td></tr>
									))}
								</tbody>
							</table>
						</div>
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Calls by Status</div>
							<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
								<thead><tr><th>Status</th><th>Count</th></tr></thead>
								<tbody>
									{Object.entries(toolEvents.summary.by_status).map(([status, count]) => (
										<tr key={status}><td>{status}</td><td>{count}</td></tr>
									))}
								</tbody>
							</table>
						</div>
					</div>

					<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
						<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Recent Tool Events</div>
						<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
							<thead>
								<tr><th>Time</th><th>Tool</th><th>Status</th><th>Duration</th><th>Redacted</th></tr>
							</thead>
							<tbody>
								{toolEvents.recent.map((e, i) => (
									<tr key={i}>
										<td className="text-xs text-[var(--t3)]">{e.timestamp.slice(11, 19)}</td>
										<td>{e.tool_name}</td>
										<td><span className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap">{e.result_status}</span></td>
										<td>{e.duration_ms}ms</td>
										<td>{e.redacted ? <span className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap">🔒</span> : "—"}</td>
									</tr>
								))}
							</tbody>
						</table>
					</div>
				</>
			)}

			{tab === "routing" && routing && (
				<>
					<div className="mb-3 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-px overflow-hidden rounded-lg border border-border bg-[var(--border)]">
						<div className="bg-[var(--surface)] px-[18px] py-4 transition-colors hover:bg-[var(--surface-hi)]">
							<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">Total Fallbacks</div>
							<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">{routing.fallback_stats.total_fallbacks}</div>
						</div>
					</div>

					<div className="grid grid-cols-2 gap-[9px]">
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Provider Distribution</div>
							<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
								<thead><tr><th>Provider</th><th>Requests</th></tr></thead>
								<tbody>
									{Object.entries(routing.provider_distribution).map(([p, c]) => (
										<tr key={p}><td>{p}</td><td>{c}</td></tr>
									))}
								</tbody>
							</table>
						</div>
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Model Distribution</div>
							<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
								<thead><tr><th>Model</th><th>Requests</th></tr></thead>
								<tbody>
									{Object.entries(routing.model_distribution).map(([m, c]) => (
										<tr key={m}><td>{m}</td><td>{c}</td></tr>
									))}
								</tbody>
							</table>
						</div>
					</div>

					<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
						<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Policy Decisions</div>
						<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
							<thead><tr><th>Decision</th><th>Count</th></tr></thead>
							<tbody>
								{Object.entries(routing.policy_decision_distribution).map(([d, c]) => (
									<tr key={d}><td><span className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap">{d}</span></td><td>{c}</td></tr>
								))}
							</tbody>
						</table>
					</div>

					{routing.fallback_stats.total_fallbacks > 0 && (
						<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
							<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Fallback Reasons</div>
							<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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