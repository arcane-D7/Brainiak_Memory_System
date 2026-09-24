import { useEffect, useState, useCallback } from "react";
import { api, apiFetch } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { Pagination } from "../atoms/Pagination";
import type { AuditEvent } from "../types";

const EVENT_TYPES = [
	"all", "tool_call", "llm_call", "policy_decision", "context_pack_prepared",
	"backup_created", "backup_restored", "workspace_created", "workspace_deleted",
	"provider_added", "provider_removed", "agent_run", "agent_cancelled",
	"sync_push", "sync_pull", "memory_delete", "conversation_delete",
	"fact_delete", "settings_change", "password_change", "error",
];

export default function AuditPage() {
	const [events, setEvents] = useState<AuditEvent[]>([]);
	const [workspaces, setWorkspaces] = useState<Array<{ id: string; name: string }>>([]);
	const [filters, setFilters] = useState({
		eventType: "all",
		dateFrom: new Date(Date.now() - 7 * 86400000).toISOString().slice(0, 10),
		dateTo: new Date().toISOString().slice(0, 10),
		workspaceId: "all",
	});
	const [doctor, setDoctor] = useState<{
		status: string;
		checks: Array<{ check: string; ok: boolean; detail: string }>;
		workspace_count: number;
	} | null>(null);
	const [auditLoading, setAuditLoading] = useState(false);
	const [doctorBusy, setDoctorBusy] = useState(false);
	const [error, setError] = useState("");
	const [page, setPage] = useState(1);
	const pageSize = 50;
	const totalPages = Math.ceil(events.length / pageSize);
	const pagedEvents = events.slice((page - 1) * pageSize, page * pageSize);

	// Knowledge audit state
	const [knowledgeAudit, setKnowledgeAudit] = useState<{
		total_facts: number;
		facts_without_themes: number;
		facts_without_workspace: number;
		duplicate_facts: number;
		categories: Array<{ category: string; count: number }>;
	} | null>(null);
	const [knowledgeAuditBusy, setKnowledgeAuditBusy] = useState(false);

	// Deduplication state
	const [dupGroups, setDupGroups] = useState<Array<{
		fact_text: string;
		ids: string[];
		items: Array<{ id: string; fact: string; themes: string[]; category: string; confidence: number }>;
	}>>([]);
	const [dupBusy, setDupBusy] = useState(false);
	const [dupError, setDupError] = useState("");
	const [merging, setMerging] = useState<Set<string>>(new Set());

	// Fetch workspaces for dropdown
	useEffect(() => {
		api.workspaces
			.list()
			.then((w) => setWorkspaces(w.map((ws) => ({ id: ws.id, name: ws.name }))))
			.catch(() => setWorkspaces([]));
	}, []);

	const fetchFiltered = useCallback(async () => {
		setAuditLoading(true);
		const params = new URLSearchParams();
		if (filters.eventType !== "all") params.set("event_type", filters.eventType);
		if (filters.dateFrom) params.set("date_from", filters.dateFrom);
		if (filters.dateTo) params.set("date_to", filters.dateTo);
		if (filters.workspaceId !== "all") params.set("workspace_id", filters.workspaceId);

		try {
			const res = await apiFetch(`/audit?${params}`) as { events: AuditEvent[] };
			setEvents(res.events ?? []);
		} catch (e) {
			setError(String(e));
		} finally {
			setAuditLoading(false);
		}
	}, [filters]);

	useEffect(() => {
		fetchFiltered();
	}, [fetchFiltered]);

	const exportCSV = useCallback(async () => {
		const params = new URLSearchParams();
		params.set("format", "csv");
		if (filters.eventType !== "all") params.set("event_type", filters.eventType);
		if (filters.dateFrom) params.set("date_from", filters.dateFrom);
		if (filters.dateTo) params.set("date_to", filters.dateTo);
		if (filters.workspaceId !== "all") params.set("workspace_id", filters.workspaceId);

		const res = await fetch(`/api/v1/audit/export?${params}`, {
			headers: { Authorization: `Bearer ${localStorage.getItem("brainiak_api_key") ?? ""}` },
		});
		if (res.ok) {
			const blob = await res.blob();
			const url = URL.createObjectURL(blob);
			const a = document.createElement("a");
			a.href = url;
			a.download = `audit-${filters.dateFrom}-${filters.dateTo}.csv`;
			a.click();
			URL.revokeObjectURL(url);
		}
	}, [filters]);

	const runDoctor = async () => {
		setDoctorBusy(true);
		try {
			setDoctor(await api.ops.doctor());
		} catch (e) {
			setError(String(e));
		} finally {
			setDoctorBusy(false);
		}
	};

	const runKnowledgeAudit = async () => {
		setKnowledgeAuditBusy(true);
		try {
			const r = await apiFetch("/ops/knowledge/audit") as { total_facts: number; facts_without_themes: number; facts_without_workspace: number; duplicate_facts: number; categories: Array<{ category: string; count: number }> };
			setKnowledgeAudit(r);
		} catch (e) {
			setError(String(e));
		} finally {
			setKnowledgeAuditBusy(false);
		}
	};

	const findDuplicates = async () => {
		setDupBusy(true);
		setDupError("");
		try {
			const r = await api.knowledge.dedup();
			setDupGroups(r.duplicate_groups ?? []);
		} catch (e) {
			setDupError(String(e));
		} finally {
			setDupBusy(false);
		}
	};

	const mergeGroup = async (keepId: string, mergeIds: string[]) => {
		setMerging((prev) => new Set(prev).add(keepId));
		try {
			await api.knowledge.mergeDedup({ keep_id: keepId, merge_ids: mergeIds });
			await findDuplicates();
		} catch (e) {
			setDupError(String(e));
		} finally {
			setMerging((prev) => {
				const next = new Set(prev);
				next.delete(keepId);
				return next;
			});
		}
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.09" title="Audit & Diagnostics" />
			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}

			{/* Doctor */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div
					className={`flex items-center justify-between${doctor ? "mb-3.5" : "mb-0"}`}
				>
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-0">
						System Doctor
					</div>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={runDoctor}
						disabled={doctorBusy}
					>
						{doctorBusy ? "⟳ Running…" : "🩺 Run Diagnostics"}
					</button>
				</div>
				{doctor && (
					<>
						<div className="mb-2.5 flex gap-2 items-center">
							<Bdg c={doctor.status === "ok" ? "g" : "r"}>{doctor.status}</Bdg>
							<span className="text-[var(--t3)] text-[0.78rem]">
								{doctor.workspace_count} workspace
								{doctor.workspace_count !== 1 ? "s" : ""}
							</span>
						</div>
						<div className="flex flex-col gap-1.5">
							{doctor.checks.map((c, i) => (
								<div
									// biome-ignore lint/suspicious/noArrayIndexKey: checks are stable
									key={i}
									className={`flex items-start gap-2.5 rounded-[5px] border px-3 py-[7px]${c.ok
											? "border-[oklch(68%_0.11_152_/_0.2)] bg-[oklch(68%_0.11_152_/_0.05)]"
											: "border-[oklch(58%_0.16_22_/_0.2)] bg-[oklch(58%_0.16_22_/_0.07)]"}`}
								>
									<span
										className={`shrink-0 text-[0.9rem] font-bold${c.ok ? "text-primary" : "text-destructive"}`}
										role="img"
										aria-label={c.ok ? "passed" : "failed"}
									>
										{c.ok ? "✓" : "✗"}
									</span>
									<div>
										<div className="text-[0.79rem] text-foreground font-semibold">
											{c.check}
										</div>
										<div className="text-[0.74rem] text-[var(--t3)] mt-0.5">
											{c.detail}
										</div>
									</div>
								</div>
							))}
						</div>
					</>
				)}
			</div>

			{/* Knowledge Audit */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-4">
				<div
					className={`flex items-center justify-between${knowledgeAudit ? "mb-3.5" : "mb-0"}`}
				>
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-0">
						Knowledge Audit
					</div>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={runKnowledgeAudit}
						disabled={knowledgeAuditBusy}
					>
						{knowledgeAuditBusy ? "⟳ Running…" : "🔍 Audit Knowledge"}
					</button>
				</div>
				{knowledgeAudit && (
					<div className="flex flex-col gap-2.5">
						<div className="flex flex-wrap items-center gap-2 gap-2 flex-wrap" >
							<Bdg color="b">{knowledgeAudit.total_facts} facts</Bdg>
							{knowledgeAudit.duplicate_facts > 0 && (
								<Bdg color="r">{knowledgeAudit.duplicate_facts} duplicates</Bdg>
							)}
							{knowledgeAudit.facts_without_themes > 0 && (
								<Bdg color="a">
									{knowledgeAudit.facts_without_themes} no themes
								</Bdg>
							)}
							{knowledgeAudit.facts_without_workspace > 0 && (
								<Bdg color="p">
									{knowledgeAudit.facts_without_workspace} no workspace
								</Bdg>
							)}
						</div>
						{knowledgeAudit.categories.length > 0 && (
							<div>
								<div className="text-[0.76rem] text-[var(--t3)] mb-1.5">
									Categories
								</div>
								<div className="flex flex-wrap items-center gap-2 gap-1.5 flex-wrap" >
									{knowledgeAudit.categories.map((c) => (
										<Bdg key={c.category} color="g">
											{c.category}: {c.count}
										</Bdg>
									))}
								</div>
							</div>
						)}
					</div>
				)}
			</div>

			{/* Deduplication */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-4" >
				<div className="flex items-center justify-between">
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-0" >
						Deduplication
					</div>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={findDuplicates}
						disabled={dupBusy}
					>
						{dupBusy ? "⟳ Scanning…" : "🔍 Find Duplicates"}
					</button>
				</div>
				{dupError && (
					<div className="text-destructive text-[0.82rem] mt-2">
						⚠️ {dupError}
					</div>
				)}
				{dupGroups.length === 0 && !dupBusy && !dupError && (
					<div className="text-[var(--t3)] text-[0.82rem] px-0 py-3">
						No duplicate groups detected. Click "Find Duplicates" to scan.
					</div>
				)}
				{dupGroups.length > 0 && (
					<div className="flex flex-col gap-2.5 mt-3">
						{dupGroups.map((group) => {
							const keepId = group.ids[0];
							const mergeIds = group.ids.slice(1);
							const isMerging = merging.has(keepId);
							return (
								<div
key={group.fact_text} className="p-3 rounded-lg border bg-[oklch(14% 0.009 210)]">
									<div className="text-[0.82rem] text-muted-foreground mb-2">
										{group.fact_text.substring(0, 120)}
										{group.fact_text.length > 120 ? "…" : ""}
										<span className="text-[var(--t3)] ml-2">
											({group.ids.length} copies)
										</span>
									</div>
									<div className="flex flex-wrap items-center gap-2 gap-1.5 flex-wrap" >
										{group.items.map((item) => (
											<div
												key={item.id}
												className={`rounded border px-2 py-[3px] text-[0.72rem] text-[var(--t3)]${item.id === keepId
														? "border-[oklch(68%_0.11_152_/_0.3)] bg-[oklch(68%_0.11_152_/_0.1)]"
														: "border-border bg-muted"}`}
											>
												<code>{item.id.slice(0, 8)}…</code>
												<Bdg color="g">{item.category}</Bdg>
												<Bdg color="b">conf: {item.confidence}</Bdg>
											</div>
										))}
									</div>
									{mergeIds.length > 0 && (
										<div className="mt-2.5">
											<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none text-[0.76rem]"
onClick={() => mergeGroup(keepId, mergeIds)}
disabled={isMerging}  >
												{isMerging
													? "⟳ Merging…"
													: `🗑️ Merge ${mergeIds.length} duplicate${mergeIds.length > 1 ? "s" : ""}`}
											</button>
										</div>
									)}
								</div>
							);
						})}
					</div>
				)}
			</div>

			{/* Audit log */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-4" >
				<div className="flex items-center justify-between mb-3.5">
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-0" >
						Audit Trail
					</div>
						<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={exportCSV}
						disabled={auditLoading}
					>
						📥 Export CSV
					</button>
				</div>

				{/* Filter bar */}
				<div
className="flex flex-wrap items-center gap-2 gap-2.5 flex-wrap mb-3.5 items-center"  >
					<select
value={filters.eventType}
onChange={(e) => {
setFilters((prev) => ({ ...prev, eventType: e.target.value }));
setPage(1);
						}}
className="select min-w-[160px] text-[0.78rem]"  >
						{EVENT_TYPES.map((t) => (
							<option key={t} value={t}>
								{t === "all" ? "All events" : t}
							</option>
						))}
					</select>

					<select
value={filters.workspaceId}
onChange={(e) => {
setFilters((prev) => ({ ...prev, workspaceId: e.target.value }));
setPage(1);
						}}
className="select min-w-[160px] text-[0.78rem]"  >
						<option value="all">All workspaces</option>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name}
							</option>
						))}
					</select>

					<input
type="date"
value={filters.dateFrom}
onChange={(e) => {
setFilters((prev) => ({ ...prev, dateFrom: e.target.value }));
setPage(1);
						}}
className="select text-[0.78rem]" />
					<span className="text-[var(--t3)] text-[0.78rem]">→</span>
					<input
type="date"
value={filters.dateTo}
onChange={(e) => {
setFilters((prev) => ({ ...prev, dateTo: e.target.value }));
setPage(1);
						}}
className="select text-[0.78rem]" />
				</div>

				{auditLoading && <div className="msg-info">Loading audit data…</div>}
				{!auditLoading && events.length === 0 ? (
					<div className="text-[var(--t3)] text-[0.82rem] px-0 py-5">
						No audit events match the selected filters.
					</div>
				) : (
					<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
						<thead>
							<tr>
								<th scope="col">Workspace</th>
								<th scope="col">Event Type</th>
								<th scope="col">Detail</th>
								<th scope="col">Timestamp</th>
							</tr>
						</thead>
						<tbody>
							{pagedEvents.map((e, i) => (
								<tr key={e.id ?? i}>
									<td>
										<code>{e.workspace_id}</code>
									</td>
									<td>
										<Bdg c="a">{e.event_type}</Bdg>
									</td>
									<td className="text-muted-foreground">{e.detail}</td>
									<td className="text-[var(--t3)] font-mono text-[0.74rem]">
										{e.created_at ?? "—"}
									</td>
								</tr>
							))}
							</tbody>
						</table>
					)}
					{!auditLoading && events.length > 0 && (
						<Pagination page={page} totalPages={totalPages} onPageChange={setPage} />
					)}
			</div>
		</div>
	);
}
