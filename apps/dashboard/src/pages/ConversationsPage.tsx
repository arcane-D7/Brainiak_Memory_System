import type React from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { useFocusTrap } from "../hooks/useFocusTrap";
import type { Conversation, ConversationMessage, Workspace } from "../types";

function usePersistedState<T>(
	key: string,
	defaultValue: T,
): [T, React.Dispatch<React.SetStateAction<T>>] {
	const [state, setState] = useState<T>(() => {
		try {
			const raw = localStorage.getItem(key);
			return raw !== null ? (JSON.parse(raw) as T) : defaultValue;
		} catch {
			return defaultValue;
		}
	});
	useEffect(() => {
		try {
			localStorage.setItem(key, JSON.stringify(state));
		} catch {}
	}, [key, state]);
	return [state, setState];
}

export default function ConversationsPage() {
	const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
	const [wsId, setWsId] = usePersistedState("brainiak:cv:wsId", "");
	const [convs, setConvs] = useState<Conversation[]>([]);
	const [query, setQuery] = useState("");
	const [searchResults, setSearchResults] = useState<ConversationMessage[]>([]);
	const [loading, setLoading] = useState(false);
	const [syncing, setSyncing] = useState(false);
	const [syncMsg, setSyncMsg] = useState("");
	const [error, setError] = useState("");
	// Message view
	const [openConvId, setOpenConvId] = useState<string | null>(null);
	const [messages, setMessages] = useState<ConversationMessage[]>([]);
	const [msgLoading, setMsgLoading] = useState(false);
	const [showDelete, setShowDelete] = useState<string | null>(null);
	const msgPanelRef = useRef<HTMLDivElement>(null);
	useFocusTrap(msgPanelRef, openConvId !== null);

	useEffect(() => {
		api.workspaces
			.list()
			.then((ws) => {
				setWorkspaces(ws);
				setWsId((cur) =>
					cur && ws.some((w) => w.id === cur) ? cur : (ws[0]?.id ?? ""),
				);
			})
			.catch(() => {});
	}, [setWsId]);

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
		<div className="page">
			<PageHead prefix="sys.13" title="Conversations" />

			{/* Controls */}
			<div className="card">
				<div
					style={{
						display: "flex",
						gap: 8,
						flexWrap: "wrap" as const,
						alignItems: "center",
					}}
				>
					<select
						className="field"
						style={{ width: "auto", minWidth: 180 }}
						value={wsId}
						onChange={(e) => setWsId(e.target.value)}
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
						className="btn-ghost"
						onClick={() => loadList()}
						disabled={loading}
					>
						↺ Refresh
					</button>
					<button
						type="button"
						className="btn"
						onClick={syncVscode}
						disabled={syncing}
					>
						{syncing ? "⟳ Syncing…" : "⬇ Sync VS Code"}
					</button>
					{syncMsg && (
						<span
							style={{
								fontSize: "0.78rem",
								color: syncMsg.startsWith("Error")
									? "var(--danger)"
									: "var(--accent)",
							}}
						>
							{syncMsg}
						</span>
					)}
				</div>
			</div>

			{/* Search */}
			<div className="card">
				<div className="frow">
					<input
						className="field"
						style={{ flex: 1 }}
						placeholder="Search messages…"
						value={query}
						onChange={(e) => setQuery(e.target.value)}
						onKeyDown={(e) => e.key === "Enter" && doSearch()}
					/>
					<button
						type="button"
						className="btn-ghost"
						onClick={doSearch}
						disabled={loading || !query}
					>
						Search
					</button>
				</div>
				{searchResults.length > 0 && (
					<div style={{ marginTop: 12 }}>
						<div
							style={{
								fontSize: "0.72rem",
								color: "var(--t3)",
								marginBottom: 8,
							}}
						>
							Search results ({searchResults.length})
						</div>
						{searchResults.map((m, i) => (
							<div
								// biome-ignore lint/suspicious/noArrayIndexKey: search results are stable
								key={i}
								style={{
									padding: "8px 0",
									borderBottom: "1px solid var(--border)",
									fontSize: "0.81rem",
									display: "flex",
									gap: 10,
								}}
							>
								<Bdg c={m.role === "user" ? "b" : "g"}>{m.role}</Bdg>
								<span style={{ color: "var(--t2)" }}>
									{m.content?.slice(0, 300)}
								</span>
							</div>
						))}
					</div>
				)}
			</div>

			{/* Conversations list */}
			{convs.length > 0 ? (
				<div className="card" style={{ padding: 0, overflow: "auto" }}>
					<table className="tbl" style={{ margin: 0 }}>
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
							{convs.map((c) => (
								<tr
									key={c.id}
									onClick={() => openMessages(c.id)}
									style={{ cursor: "pointer" }}
								>
									<td>
										<span style={{ fontWeight: 500, fontSize: "0.83rem" }}>
											{c.title ?? "Untitled"}
										</span>
										<div
											style={{
												fontSize: "0.68rem",
												color: "var(--t3)",
												fontFamily: "'JetBrains Mono', monospace",
											}}
										>
											{c.id?.slice(0, 18)}…
										</div>
									</td>
									<td style={{ textAlign: "center" as const }}>
										{c.message_count}
									</td>
									<td>
										<Bdg c="v">{c.source}</Bdg>
									</td>
									<td
										style={{
											color: "var(--t3)",
											fontSize: "0.72rem",
											whiteSpace: "nowrap" as const,
										}}
									>
										{c.imported_at?.slice(0, 16)}
									</td>
									<td>
										<button
											type="button"
											className="btn-ghost"
											style={{ fontSize: "0.72rem", padding: "2px 8px" }}
											onClick={(ev) => {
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
					</table>
				</div>
			) : (
				!loading &&
				wsId && (
					<div
						style={{
							color: "var(--t3)",
							textAlign: "center" as const,
							padding: "40px 20px",
						}}
					>
						<div style={{ fontSize: "2rem", marginBottom: 10 }}>💬</div>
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
					tabIndex={-1}
					style={{
						position: "fixed",
						inset: 0,
						background: "oklch(0% 0 0 / 0.75)",
						zIndex: 1000,
						display: "flex",
						alignItems: "stretch",
						justifyContent: "flex-end",
					}}
					onClick={() => setOpenConvId(null)}
					onKeyDown={(e) => { if (e.key === "Escape") setOpenConvId(null); }}
				>
					<div
						ref={msgPanelRef}
						role="dialog"
						aria-modal="true"
						aria-label="Conversation messages"
						style={{
							background: "var(--surface)",
							borderLeft: "1px solid var(--border)",
							width: "100%",
							maxWidth: 640,
							overflow: "auto",
							padding: 24,
							display: "flex",
							flexDirection: "column" as const,
							gap: 0,
						}}
						onClick={(e) => e.stopPropagation()}
						onKeyDown={(e) => e.stopPropagation()}
					>
						<div
							style={{
								display: "flex",
								justifyContent: "space-between",
								marginBottom: 16,
								alignItems: "center",
							}}
						>
							<div>
								<div style={{ fontWeight: 600 }}>
									{convs.find((c) => c.id === openConvId)?.title ??
										"Conversation"}
								</div>
								<div
									style={{
										fontSize: "0.7rem",
										color: "var(--t3)",
										fontFamily: "'JetBrains Mono', monospace",
									}}
								>
									{openConvId}
								</div>
							</div>
							<button
								type="button"
								className="btn-ghost"
								style={{ padding: "2px 10px" }}
								onClick={() => setOpenConvId(null)}
								aria-label="Close conversation viewer"
							>
								✕
							</button>
						</div>
						{msgLoading ? (
							<div
								style={{
									color: "var(--t3)",
									textAlign: "center" as const,
									padding: 40,
								}}
							>
								Loading messages…
							</div>
						) : messages.length === 0 ? (
							<div
								style={{
									color: "var(--t3)",
									textAlign: "center" as const,
									padding: 40,
								}}
							>
								No messages found.
							</div>
						) : (
							<div
								style={{
									display: "flex",
									flexDirection: "column" as const,
									gap: 12,
								}}
							>
								{messages.map((m, i) => {
									const isUser = m.role === "user";
									const model = getModel(m);
									return (
										<div
											// biome-ignore lint/suspicious/noArrayIndexKey: messages are append-only
											key={i}
											style={{
												display: "flex",
												flexDirection: "column" as const,
												alignItems: isUser ? "flex-end" : "flex-start",
											}}
										>
											<div
												style={{
													display: "flex",
													gap: 6,
													alignItems: "center",
													marginBottom: 4,
													flexDirection: isUser
														? ("row-reverse" as const)
														: ("row" as const),
												}}
											>
												<Bdg c={isUser ? "b" : "g"}>{m.role}</Bdg>
												{model && <Bdg c="a">{model}</Bdg>}
												{m.timestamp && (
													<span
														style={{ fontSize: "0.65rem", color: "var(--t3)" }}
													>
														{String(m.timestamp).slice(0, 16)}
													</span>
												)}
											</div>
											<div
												style={{
													background: isUser
														? "oklch(25% 0.04 230)"
														: "oklch(16% 0.005 210)",
													border: "1px solid var(--border)",
													borderRadius: isUser
														? "12px 4px 12px 12px"
														: "4px 12px 12px 12px",
													padding: "8px 14px",
													fontSize: "0.82rem",
													lineHeight: 1.6,
													color: "var(--t1)",
													maxWidth: "90%",
													whiteSpace: "pre-wrap" as const,
													wordBreak: "break-word" as const,
												}}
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
				<div className="msg-err" style={{ marginTop: 8 }}>
					{error}
					<button onClick={() => setError("")} style={{ float: "right", background: "none", border: "none", color: "inherit", cursor: "pointer" }}>×</button>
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
