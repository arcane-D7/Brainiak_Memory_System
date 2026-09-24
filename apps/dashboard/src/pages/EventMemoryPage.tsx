import type React from "react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { Pagination } from "../atoms/Pagination";
import { useFocusTrap } from "../hooks/useFocusTrap";
import type { EventMemory } from "../types";

function SyntaxHighlightedJson({ json }: { json: string }) {
	const lines = useMemo(() => {
		const formatted = (() => {
			try {
				return JSON.stringify(JSON.parse(json), null, 2);
			} catch {
				return json;
			}
		})();
		return formatted.split("\n").map((line) => {
			const trimmed = line.trimStart();
			const indent = line.length - trimmed.length;
			const m = /^("(?:\\.|[^"\\])*")\s*:/.exec(trimmed);
			if (m) {
				const key = m[1];
				const rest = trimmed.slice(m[0].length);
				const val = rest.trimStart();
				let valColor = "#c9d1d9";
				if (val.startsWith('"')) valColor = "#a5d6ff";
				else if (/^(true|false)$/.test(val.replace(/,$/, ""))) valColor = "#ff7b72";
				else if (/^-?\d+(\.\d+)?$/.test(val.replace(/,$/, ""))) valColor = "#79c0ff";
				else if (val.startsWith("{")) valColor = "#d2a8ff";
				return { indent, key, afterKey: rest, valColor, isKeyValue: true as const };
			}
			let color = "#c9d1d9";
			if (trimmed.startsWith('"')) color = "#a5d6ff";
			else if (/^(true|false)$/.test(trimmed.replace(/,$/, ""))) color = "#ff7b72";
			else if (/^-?\d+(\.\d+)?$/.test(trimmed.replace(/,$/, ""))) color = "#79c0ff";
			else if (trimmed.startsWith("{")) color = "#d2a8ff";
			return { indent, key: undefined as string | undefined, afterKey: trimmed, valColor: color, isKeyValue: false as const };
		});
	}, [json]);

	return (
		<pre className="bg-[#0d1117] rounded-md px-3.5 py-2.5 text-[0.72rem] overflow-x-auto text-[#c9d1d9] leading-relaxed m-0 font-mono">
			{lines.map((ln, i) => (
				<div key={i} style={{ paddingLeft: ln.indent * 7 }}>
					{ln.isKeyValue ? (
						<>
							<span className="text-[#7ee787]">{`"${ln.key}"`}</span>
							<span style={{ color: ln.valColor }}>{ln.afterKey}</span>
						</>
					) : (
						<span style={{ color: ln.valColor }}>{ln.afterKey}</span>
					)}
				</div>
			))}
		</pre>
	);
}

import { useWorkspaceSelector } from "../hooks/useWorkspaceSelector";

export default function EventMemoryPage() {
	const { workspaces, wsId, setWsId } = useWorkspaceSelector("brainiak:em:wsId");
	const [events, setEvents] = useState<EventMemory[]>([]);
	const [eventType, setEventType] = useState("");
	const [query, setQuery] = useState("");
	const [loading, setLoading] = useState(false);
	const [selected, setSelected] = useState<EventMemory | null>(null);
	const [error, setError] = useState("");
	const [page, setPage] = useState(1);
	const pageSize = 50;
	const totalPages = Math.ceil(events.length / pageSize);
	const pagedEvents = events.slice((page - 1) * pageSize, page * pageSize);
	const jsonModalRef = useRef<HTMLDivElement>(null);
	useFocusTrap(jsonModalRef, selected !== null);

	const load = useCallback(
		async (ws = wsId) => {
			if (!ws) return;
			setLoading(true);
			setError("");
			try {
				const res = await api.events.list(
					ws,
					eventType || undefined,
					query || undefined,
					undefined,
					500,
				);
				setEvents(res.events ?? []);
			} catch (e: unknown) {
				setError(String(e));
			} finally {
				setLoading(false);
			}
		},
		[wsId, eventType, query],
	);

	// Auto-load when workspace changes
	useEffect(() => {
		if (wsId) load(wsId);
	}, [wsId, load]);

	const payloadPreview = (p: string) => {
		try {
			const obj = JSON.parse(p);
			const text =
				obj.content ??
				obj.tool ??
				obj.summary ??
				obj.action ??
				obj.description ??
				p;
			return typeof text === "string"
				? text.slice(0, 130)
				: JSON.stringify(text).slice(0, 130);
		} catch {
			return p.slice(0, 130);
		}
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.14" title="Event Memory" />

			{/* Filters */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="flex gap-2 flex-wrap items-center">
					<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[160px]" value={wsId}
onChange={(e) => setWsId(e.target.value)}
					>
						<option value="">Select workspace…</option>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name || w.id}
							</option>
						))}
					</select>
					<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[150px]" value={eventType}
onChange={(e) => {
setEventType(e.target.value);
setPage(1);
setTimeout(() => load(), 50);
						}}
					>
						<option value="">All Types</option>
						<option value="mcp_call">mcp_call</option>
						<option value="mcp.tool.call">mcp.tool.call</option>
						<option value="import">import</option>
						<option value="decision">decision</option>
						<option value="agent">agent</option>
						<option value="manual.entry">manual.entry</option>
						<option value="context.note">context.note</option>
					</select>
					<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1 min-w-[140px]" placeholder="Search payload…"
value={query}
onChange={(e) => {
setQuery(e.target.value);
setPage(1);
						}}
onKeyDown={(e) => e.key === "Enter" && load()}
/>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
						onClick={() => { setPage(1); load(); }}
						disabled={loading}
					>
						{loading ? "⟳" : "Load"}
					</button>
				</div>
				{events.length > 0 && (
					<div className="text-[0.7rem] text-[var(--t3)] mt-2">
						{events.length} events{eventType ? ` · type: ${eventType}` : ""}
					</div>
				)}
			</div>

			{/* Table */}
			{events.length > 0 ? (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] p-0 overflow-auto" >
					<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0 m-0" >
						<thead>
							<tr>
								<th scope="col">Type</th>
								<th scope="col">Source</th>
								<th scope="col">Project</th>
								<th scope="col" className="min-w-[220px]">Payload</th>
								<th scope="col">Sens.</th>
								<th scope="col">Created</th>
							</tr>
						</thead>
						<tbody>
							{pagedEvents.map((e) => (
								<tr
key={e.id} onClick={() => setSelected(e)} className="cursor-pointer">
									<td>
										<Bdg c="a">{e.event_type}</Bdg>
									</td>
									<td className="text-[var(--t3)] text-[0.72rem] whitespace-nowrap">
										{e.source}
									</td>
									<td className="text-[var(--t3)] text-[0.72rem]">
										{e.project_id?.slice(0, 14) ?? "—"}
									</td>
									<td className="max-w-[280px] overflow-hidden text-ellipsis whitespace-nowrap">
										<code className="text-[0.72rem] text-muted-foreground">
											{payloadPreview(e.payload_json)}
										</code>
									</td>
									<td>
										<Bdg c={e.sensitivity === "sensitive" ? "r" : "m"}>
											{e.sensitivity}
										</Bdg>
									</td>
									<td className="text-[var(--t3)] text-[0.72rem] whitespace-nowrap">
										{e.created_at?.slice(0, 16)}
									</td>
								</tr>
							))}
						</tbody>
					</table>					<Pagination page={page} totalPages={totalPages} onPageChange={setPage} />				</div>
			) : (
				<div className="text-[var(--t3)] text-[0.82rem] px-5 py-10 text-center">
					{wsId ? (
						<>
							<div className="text-3xl mb-2.5">📭</div>
							<div>No events found.</div>
							<div className="text-[0.72rem] mt-1">
								Record events via MCP tools or{" "}
								<code>brainiak memory record-event</code>.
							</div>
						</>
					) : (
						<div>Select a workspace to view events.</div>
					)}
				</div>
			)}

			{/* Detail modal */}
			{selected && (
				// biome-ignore lint/a11y/noStaticElementInteractions: modal overlay needs click-to-close
				<div
role="presentation"
tabIndex={-1} onClick={() => setSelected(null)}
onKeyDown={(e) => { if (e.key === "Escape") setSelected(null); }} className="fixed inset-0 bg-[oklch(0% 0 / 0.7)] z-[1000] flex items-center justify-center p-5">
					<div
ref={jsonModalRef}
role="dialog"
aria-modal="true"
aria-label="Event detail" onClick={(e) => e.stopPropagation()}
onKeyDown={(e) => e.stopPropagation()} className="bg-card border rounded-[10px] max-w-[720px] w-full max-h-[85vh] overflow-auto p-6">
						<div className="flex justify-between mb-3.5">
							<Bdg c="a">{selected.event_type}</Bdg>
							<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-2.5 py-0.5" onClick={() => setSelected(null)}
							>
								✕
							</button>
						</div>
						<div className="mb-3.5 grid grid-cols-[120px_1fr] gap-x-3 gap-y-[5px] text-[0.78rem]">
							{(
								[
									["ID", selected.id],
									["Workspace", selected.workspace_id],
									["Source", selected.source],
									["Project", selected.project_id ?? "—"],
									["Sensitivity", selected.sensitivity],
									["Created", selected.created_at?.slice(0, 19) ?? ""],
								] as [string, string][]
							).map(([k, v]) => (
								<>
									<span className="text-[var(--t3)] font-mono">
										{k}
									</span>
									<span className="text-foreground">{v}</span>
								</>
							))}
						</div>
						<div className="text-[0.72rem] text-[var(--t3)] mb-[5px]">
							Payload JSON
						</div>
						<SyntaxHighlightedJson json={selected.payload_json} />
					</div>
				</div>
			)}
			{error && (
				<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mt-2" >
					{error}
					<button onClick={() => setError("")} className="float-right bg-transparent border-0 text-inherit cursor-pointer">×</button>
				</div>
			)}
		</div>
	);
}
