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
		<div className="page">
			<PageHead prefix="sys.09" title="Audit & Diagnostics" />
			{error && <div className="msg-err">{error}</div>}

			{/* Doctor */}
			<div className="card">
				<div
					style={{
						display: "flex",
						alignItems: "center",
						justifyContent: "space-between",
						marginBottom: doctor ? 14 : 0,
					}}
				>
					<div className="card-title" style={{ marginBottom: 0 }}>
						System Doctor
					</div>
					<button
						type="button"
						className="btn-ghost"
						onClick={runDoctor}
						disabled={doctorBusy}
					>
						{doctorBusy ? "⟳ Running…" : "🩺 Run Diagnostics"}
					</button>
				</div>
				{doctor && (
					<>
						<div
							style={{
								marginBottom: 10,
								display: "flex",
								gap: 8,
								alignItems: "center",
							}}
						>
							<Bdg c={doctor.status === "ok" ? "g" : "r"}>{doctor.status}</Bdg>
							<span style={{ color: "var(--t3)", fontSize: "0.78rem" }}>
								{doctor.workspace_count} workspace
								{doctor.workspace_count !== 1 ? "s" : ""}
							</span>
						</div>
						<div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
							{doctor.checks.map((c, i) => (
								<div
									// biome-ignore lint/suspicious/noArrayIndexKey: checks are stable
									key={i}
									style={{
										display: "flex",
										alignItems: "flex-start",
										gap: 10,
										padding: "7px 12px",
										borderRadius: 5,
										background: c.ok
											? "oklch(68% 0.11 152 / 0.05)"
											: "oklch(58% 0.16 22 / 0.07)",
										border: `1px solid ${c.ok ? "oklch(68% 0.11 152 / 0.2)" : "oklch(58% 0.16 22 / 0.2)"}`,
									}}
								>
									<span
										style={{
											color: c.ok ? "var(--accent)" : "var(--danger)",
											fontWeight: 700,
											fontSize: "0.9rem",
											flexShrink: 0,
										}}										role="img"
										aria-label={c.ok ? "passed" : "failed"}									>
										{c.ok ? "✓" : "✗"}
									</span>
									<div>
										<div
											style={{
												fontSize: "0.79rem",
												color: "var(--t1)",
												fontWeight: 600,
											}}
										>
											{c.check}
										</div>
										<div
											style={{
												fontSize: "0.74rem",
												color: "var(--t3)",
												marginTop: 2,
											}}
										>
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
			<div className="card" style={{ marginTop: 16 }}>
				<div
					style={{
						display: "flex",
						alignItems: "center",
						justifyContent: "space-between",
						marginBottom: knowledgeAudit ? 14 : 0,
					}}
				>
					<div className="card-title" style={{ marginBottom: 0 }}>
						Knowledge Audit
					</div>
					<button
						type="button"
						className="btn-ghost"
						onClick={runKnowledgeAudit}
						disabled={knowledgeAuditBusy}
					>
						{knowledgeAuditBusy ? "⟳ Running…" : "🔍 Audit Knowledge"}
					</button>
				</div>
				{knowledgeAudit && (
					<div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
						<div className="frow" style={{ gap: 8, flexWrap: "wrap" }}>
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
								<div
									style={{
										fontSize: "0.76rem",
										color: "var(--t3)",
										marginBottom: 6,
									}}
								>
									Categories
								</div>
								<div className="frow" style={{ gap: 6, flexWrap: "wrap" }}>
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
			<div className="card" style={{ marginTop: 16 }}>
				<div
					style={{
						display: "flex",
						alignItems: "center",
						justifyContent: "space-between",
					}}
				>
					<div className="card-title" style={{ marginBottom: 0 }}>
						Deduplication
					</div>
					<button
						type="button"
						className="btn-ghost"
						onClick={findDuplicates}
						disabled={dupBusy}
					>
						{dupBusy ? "⟳ Scanning…" : "🔍 Find Duplicates"}
					</button>
				</div>
				{dupError && (
					<div style={{ color: "var(--danger)", fontSize: "0.82rem", marginTop: 8 }}>
						⚠️ {dupError}
					</div>
				)}
				{dupGroups.length === 0 && !dupBusy && !dupError && (
					<div
						style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "12px 0" }}
					>
						No duplicate groups detected. Click "Find Duplicates" to scan.
					</div>
				)}
				{dupGroups.length > 0 && (
					<div
						style={{
							display: "flex",
							flexDirection: "column",
							gap: 10,
							marginTop: 12,
						}}
					>
						{dupGroups.map((group) => {
							const keepId = group.ids[0];
							const mergeIds = group.ids.slice(1);
							const isMerging = merging.has(keepId);
							return (
								<div
									key={group.fact_text}
									style={{
										padding: 12,
										borderRadius: 8,
										border: "1px solid var(--border)",
										background: "oklch(14% 0.009 210)",
									}}
								>
									<div
										style={{
											fontSize: "0.82rem",
											color: "var(--t2)",
											marginBottom: 8,
										}}
									>
										{group.fact_text.substring(0, 120)}
										{group.fact_text.length > 120 ? "…" : ""}
										<span style={{ color: "var(--t3)", marginLeft: 8 }}>
											({group.ids.length} copies)
										</span>
									</div>
									<div className="frow" style={{ gap: 6, flexWrap: "wrap" }}>
										{group.items.map((item) => (
											<div
												key={item.id}
												style={{
													fontSize: "0.72rem",
													padding: "3px 8px",
													borderRadius: 4,
													background:
																item.id === keepId
																	? "oklch(68% 0.11 152 / 0.1)"
																	: "var(--surface-hi)",
													border:
															item.id === keepId
																? "1px solid oklch(68% 0.11 152 / 0.3)"
															: "1px solid var(--border)",
													color: "var(--t3)",
												}}
											>
												<code>{item.id.slice(0, 8)}…</code>
												<Bdg color="g">{item.category}</Bdg>
												<Bdg color="b">conf: {item.confidence}</Bdg>
											</div>
										))}
									</div>
									{mergeIds.length > 0 && (
										<div style={{ marginTop: 10 }}>
											<button
												type="button"
												className="btn"
												onClick={() => mergeGroup(keepId, mergeIds)}
												disabled={isMerging}
												style={{ fontSize: "0.76rem" }}
											>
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
			<div className="card" style={{ marginTop: 16 }}>
				<div
					style={{
						display: "flex",
						alignItems: "center",
						justifyContent: "space-between",
						marginBottom: 14,
					}}
				>
					<div className="card-title" style={{ marginBottom: 0 }}>
						Audit Trail
					</div>
						<button
						type="button"
						className="btn-ghost"
						onClick={exportCSV}
						disabled={auditLoading}
					>
						📥 Export CSV
					</button>
				</div>

				{/* Filter bar */}
				<div
					className="frow"
					style={{ gap: 10, flexWrap: "wrap", marginBottom: 14, alignItems: "center" }}
				>
					<select
						value={filters.eventType}
						onChange={(e) => {
							setFilters((prev) => ({ ...prev, eventType: e.target.value }));
							setPage(1);
						}}
						className="select"
						style={{ minWidth: 160, fontSize: "0.78rem" }}
					>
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
						className="select"
						style={{ minWidth: 160, fontSize: "0.78rem" }}
					>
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
						className="select"
						style={{ fontSize: "0.78rem" }}
					/>
					<span style={{ color: "var(--t3)", fontSize: "0.78rem" }}>→</span>
					<input
						type="date"
						value={filters.dateTo}
						onChange={(e) => {
							setFilters((prev) => ({ ...prev, dateTo: e.target.value }));
							setPage(1);
						}}
						className="select"
						style={{ fontSize: "0.78rem" }}
					/>
				</div>

				{auditLoading && <div className="msg-info">Loading audit data…</div>}
				{!auditLoading && events.length === 0 ? (
					<div
						style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}
					>
						No audit events match the selected filters.
					</div>
				) : (
					<table className="tbl">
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
									<td style={{ color: "var(--t2)" }}>{e.detail}</td>
									<td
										style={{
											color: "var(--t3)",
											fontFamily: "'JetBrains Mono', monospace",
											fontSize: "0.74rem",
										}}
									>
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
