import type React from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { Pagination } from "../atoms/Pagination";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { useFocusTrap } from "../hooks/useFocusTrap";
import type { Conversation, ConversationMessage } from "../types";

import { useWorkspaceSelector } from "../hooks/useWorkspaceSelector";

export default function ConversationsPage() {
	const { workspaces, wsId, setWsId } = useWorkspaceSelector("brainiak:cv:wsId");
	const [convs, setConvs] = useState<Conversation[]>([]);
	const [query, setQuery] = useState("");
	const [searchResults, setSearchResults] = useState<ConversationMessage[]>([]);
	const [loading, setLoading] = useState(false);
	const [syncing, setSyncing] = useState(false);
	const [syncMsg, setSyncMsg] = useState("");
	const [error, setError] = useState("");
	const [page, setPage] = useState(1);
	const pageSize = 50;
	const totalPages = Math.ceil(convs.length / pageSize);
	const pagedConvs = convs.slice((page - 1) * pageSize, page * pageSize);
	// Message view
	const [openConvId, setOpenConvId] = useState<string | null>(null);
	const [messages, setMessages] = useState<ConversationMessage[]>([]);
	const [msgLoading, setMsgLoading] = useState(false);
	const [showDelete, setShowDelete] = useState<string | null>(null);
	const msgPanelRef = useRef<HTMLDivElement>(null);
	useFocusTrap(msgPanelRef, openConvId !== null);

	const loadList = useCallback(
		async (ws = wsId) => {
			if (!ws) return;
			setLoading(true);
			setError("");
			try {
				const res = await api.conversations.list(ws);
				setConvs(res.conversations ?? []);
			} catch (e: unknown) {
				setError(String(e));
			} finally {
				setLoading(false);
			}
		},
		[wsId],
	);

	// Auto-load when workspace changes
	useEffect(() => {
		if (wsId) loadList(wsId);
	}, [wsId, loadList]);

	const doSearch = useCallback(async () => {
		if (!wsId || !query) return;
		setLoading(true);
		setError("");
		try {
			const res = await api.conversations.search(wsId, query);
			setSearchResults(res.results ?? []);
		} catch (e: unknown) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	}, [wsId, query]);

	const openMessages = async (convId: string) => {
		setOpenConvId(convId);
		setMessages([]);
		setMsgLoading(true);
		setError("");
		try {
			const res = await api.conversations.messages(convId);
			setMessages(res.messages ?? []);
		} catch (e: unknown) {
			setError(String(e));
		} finally {
			setMsgLoading(false);
		}
	};

	const syncVscode = async () => {
		if (!wsId) {
			setSyncMsg("Select a workspace first.");
			return;
		}
		setSyncing(true);
		setSyncMsg("");
		try {
			const res = await api.conversations.syncVscode(wsId);
			setSyncMsg(
				`Synced ${res.sessions} sessions · ${res.total_messages} messages`,
			);
			loadList();
		} catch (e: unknown) {
			const msg = e instanceof Error ? e.message : String(e);
			setSyncMsg(`Error: ${msg}`);
		} finally {
			setSyncing(false);
		}
	};

	const getModel = (msg: ConversationMessage) => {
		try {
			const m = JSON.parse(msg.metadata_json ?? "{}");
			return m.model ?? "";
		} catch {
			return "";
		}
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.13" title="Conversations" />

			{/* Controls */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="flex gap-2 flex-wrap items-center">
					<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[180px]" value={wsId}
onChange={(e) => { setWsId(e.target.value); setPage(1); }}
					>
						<option value="">Select workspace…</option>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name || w.id}
							</option>
						))}
					</select>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={() => loadList()}
						disabled={loading}
					>
						↺ Refresh
					</button>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
						onClick={syncVscode}
						disabled={syncing}
					>
						{syncing ? "⟳ Syncing…" : "⬇ Sync VS Code"}
					</button>
					{syncMsg && (
						<span
							className={`text-[0.78rem]${syncMsg.startsWith("Error") ? "text-destructive" : "text-primary"}`}
						>
							{syncMsg}
						</span>
					)}
				</div>
			</div>

			{/* Search */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="flex flex-wrap items-center gap-2">
					<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1" placeholder="Search messages…"
value={query}
onChange={(e) => setQuery(e.target.value)}
onKeyDown={(e) => e.key === "Enter" && doSearch()}
/>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={doSearch}
						disabled={loading || !query}
					>
						Search
					</button>
				</div>
				{searchResults.length > 0 && (
					<div className="mt-3">
						<div className="text-[0.72rem] text-[var(--t3)] mb-2">
							Search results ({searchResults.length})
						</div>
						{searchResults.map((m, i) => (
							<div
// biome-ignore lint/suspicious/noArrayIndexKey: search results are stable
key={i} className="px-0 py-2 border-b text-[0.81rem] flex gap-2.5">
								<Bdg c={m.role === "user" ? "b" : "g"}>{m.role}</Bdg>
								<span className="text-muted-foreground">
									{m.content?.slice(0, 300)}
								</span>
							</div>
						))}
					</div>
				)}
			</div>

			{/* Conversations list */}
			{convs.length > 0 ? (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] p-0 overflow-auto" >
					<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0 m-0" >
						<thead>
							<tr>
								<th scope="col">Title</th>
								<th scope="col">Msgs</th>
								<th scope="col">Source</th>
								<th scope="col">Imported</th>
								<th scope="col"></th>
							</tr>
						</thead>
						<tbody>
							{pagedConvs.map((c) => (
								<tr
key={c.id}
onClick={() => openMessages(c.id)} className="cursor-pointer">
									<td>
										<span className="font-medium text-[0.83rem]">
											{c.title ?? "Untitled"}
										</span>
										<div className="text-[0.68rem] text-[var(--t3)] font-mono">
											{c.id?.slice(0, 18)}…
										</div>
									</td>
									<td className="text-center">
										{c.message_count}
									</td>
									<td>
										<Bdg c="v">{c.source}</Bdg>
									</td>
									<td className="text-[var(--t3)] text-[0.72rem] whitespace-nowrap">
										{c.imported_at?.slice(0, 16)}
									</td>
									<td>
										<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.72rem] px-2 py-0.5" onClick={(ev) => {
ev.stopPropagation();
openMessages(c.id);
											}}
										>
											View
										</button>
									</td>
								</tr>
							))}
						</tbody>
					</table>					<Pagination page={page} totalPages={totalPages} onPageChange={setPage} />				</div>
			) : (
				!loading &&
				wsId && (
					<div className="text-[var(--t3)] text-center px-5 py-10">
						<div className="text-3xl mb-2.5">💬</div>
						<div>
							No conversations yet. Click "Sync VS Code" to import chat history.
						</div>
					</div>
				)
			)}

			{/* Messages modal */}
			{openConvId && (
				// biome-ignore lint/a11y/noStaticElementInteractions: modal overlay needs click-to-close
				<div
role="presentation"
tabIndex={-1} onClick={() => setOpenConvId(null)}
onKeyDown={(e) => { if (e.key === "Escape") setOpenConvId(null); }} className="fixed inset-0 bg-[oklch(0% 0 / 0.75)] z-[1000] flex items-stretch justify-end">
					<div
ref={msgPanelRef}
role="dialog"
aria-modal="true"
aria-label="Conversation messages" onClick={(e) => e.stopPropagation()}
onKeyDown={(e) => e.stopPropagation()} className="bg-card border-l w-full max-w-[640px] overflow-auto p-6 flex flex-col gap-0">
						<div className="flex justify-between mb-4 items-center">
							<div>
								<div className="font-semibold">
									{convs.find((c) => c.id === openConvId)?.title ??
										"Conversation"}
								</div>
								<div className="text-[0.7rem] text-[var(--t3)] font-mono">
									{openConvId}
								</div>
							</div>
							<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-2.5 py-0.5" onClick={() => setOpenConvId(null)}
aria-label="Close conversation viewer"
							>
								✕
							</button>
						</div>
						{msgLoading ? (
							<div className="text-[var(--t3)] text-center p-10">
								Loading messages…
							</div>
						) : messages.length === 0 ? (
							<div className="text-[var(--t3)] text-center p-10">
								No messages found.
							</div>
						) : (
							<div className="flex flex-col gap-3">
								{messages.map((m, i) => {
									const isUser = m.role === "user";
									const model = getModel(m);
									return (
										<div
											// biome-ignore lint/suspicious/noArrayIndexKey: messages are append-only
											key={i}
											className={`flex flex-col${isUser ? "items-end" : "items-start"}`}
										>
											<div
												className={`mb-1 flex items-center gap-1.5${isUser ? "flex-row-reverse" : "flex-row"}`}
											>
												<Bdg c={isUser ? "b" : "g"}>{m.role}</Bdg>
												{model && <Bdg c="a">{model}</Bdg>}
												{m.timestamp && (
													<span className="text-[0.65rem] text-[var(--t3)]">
														{String(m.timestamp).slice(0, 16)}
													</span>
												)}
											</div>
											<div
												className={`max-w-[90%] border border-border px-3.5 py-2 text-[0.82rem] leading-relaxed whitespace-pre-wrap break-words text-[var(--t1)]${isUser
														? "rounded-[12px_4px_12px_12px] bg-[oklch(25%_0.04_230)]"
														: "rounded-[4px_12px_12px_12px] bg-[oklch(16%_0.005_210)]"}`}
											>
												{m.content}
											</div>
										</div>
									);
								})}
							</div>
						)}
					</div>
				</div>
			)}
			{error && (
				<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mt-2" >
					{error}
					<button onClick={() => setError("")} className="float-right bg-transparent border-0 text-inherit cursor-pointer">×</button>
				</div>
			)}
			{showDelete && wsId && (
				<ConfirmDialog
					title="Delete Conversation"
					message={`Permanently delete this conversation? This cannot be undone.`}
					confirmLabel="Delete"
					variant="danger"
					onConfirm={async () => {
						try {
							await api.conversations.delete(wsId, showDelete);
							setConvs((prev) => prev.filter((c) => c.id !== showDelete));
						} catch (e: unknown) {
							setError(String(e));
						}
						setShowDelete(null);
					}}
					onCancel={() => setShowDelete(null)}
				/>
			)}
		</div>
	);
}
