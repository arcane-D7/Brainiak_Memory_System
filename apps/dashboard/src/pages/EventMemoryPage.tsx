import type React from "react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { useFocusTrap } from "../hooks/useFocusTrap";
import type { EventMemory, Workspace } from "../types";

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
		<pre
			style={{
				background: "#0d1117",
				borderRadius: 6,
				padding: "10px 14px",
				fontSize: "0.72rem",
				overflowX: "auto",
				color: "#c9d1d9",
				lineHeight: 1.6,
				margin: 0,
				fontFamily: "'JetBrains Mono', 'Fira Code', monospace",
			}}
		>
			{lines.map((ln, i) => (
				<div key={i} style={{ paddingLeft: ln.indent * 7 }}>
					{ln.isKeyValue ? (
						<>
							<span style={{ color: "#7ee787" }}>{`"${ln.key}"`}</span>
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

export default function EventMemoryPage() {
	const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
	const [wsId, setWsId] = usePersistedState("brainiak:em:wsId", "");
	const [events, setEvents] = useState<EventMemory[]>([]);
	const [eventType, setEventType] = useState("");
	const [query, setQuery] = useState("");
	const [loading, setLoading] = useState(false);
	const [selected, setSelected] = useState<EventMemory | null>(null);
	const [error, setError] = useState("");
	const jsonModalRef = useRef<HTMLDivElement>(null);
	useFocusTrap(jsonModalRef, selected !== null);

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
		<div className="page">
			<PageHead prefix="sys.14" title="Event Memory" />

			{/* Filters */}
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
						style={{ width: "auto", minWidth: 160 }}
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
					<select
						className="field"
						style={{ width: "auto", minWidth: 150 }}
						value={eventType}
						onChange={(e) => {
							setEventType(e.target.value);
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
						className="field"
						style={{ flex: 1, minWidth: 140 }}
						placeholder="Search payload…"
						value={query}
						onChange={(e) => setQuery(e.target.value)}
						onKeyDown={(e) => e.key === "Enter" && load()}
					/>
					<button
						type="button"
						className="btn"
						onClick={() => load()}
						disabled={loading}
					>
						{loading ? "⟳" : "Load"}
					</button>
				</div>
				{events.length > 0 && (
					<div style={{ fontSize: "0.7rem", color: "var(--t3)", marginTop: 8 }}>
						{events.length} events{eventType ? ` · type: ${eventType}` : ""}
					</div>
				)}
			</div>

			{/* Table */}
			{events.length > 0 ? (
				<div className="card" style={{ padding: 0, overflow: "auto" }}>
					<table className="tbl" style={{ margin: 0 }}>
						<thead>
							<tr>
								<th scope="col">Type</th>
								<th scope="col">Source</th>
								<th scope="col">Project</th>
								<th scope="col" style={{ minWidth: 220 }}>Payload</th>
								<th scope="col">Sens.</th>
								<th scope="col">Created</th>
							</tr>
						</thead>
						<tbody>
							{events.map((e) => (
								<tr
									key={e.id}
									style={{ cursor: "pointer" }}
									onClick={() => setSelected(e)}
								>
									<td>
										<Bdg c="a">{e.event_type}</Bdg>
									</td>
									<td
										style={{
											color: "var(--t3)",
											fontSize: "0.72rem",
											whiteSpace: "nowrap" as const,
										}}
									>
										{e.source}
									</td>
									<td style={{ color: "var(--t3)", fontSize: "0.72rem" }}>
										{e.project_id?.slice(0, 14) ?? "—"}
									</td>
									<td
										style={{
											maxWidth: 280,
											overflow: "hidden",
											textOverflow: "ellipsis",
											whiteSpace: "nowrap" as const,
										}}
									>
										<code style={{ fontSize: "0.72rem", color: "var(--t2)" }}>
											{payloadPreview(e.payload_json)}
										</code>
									</td>
									<td>
										<Bdg c={e.sensitivity === "sensitive" ? "r" : "m"}>
											{e.sensitivity}
										</Bdg>
									</td>
									<td
										style={{
											color: "var(--t3)",
											fontSize: "0.72rem",
											whiteSpace: "nowrap" as const,
										}}
									>
										{e.created_at?.slice(0, 16)}
									</td>
								</tr>
							))}
						</tbody>
					</table>
				</div>
			) : (
				<div
					style={{
						color: "var(--t3)",
						fontSize: "0.82rem",
						padding: "40px 20px",
						textAlign: "center" as const,
					}}
				>
					{wsId ? (
						<>
							<div style={{ fontSize: "2rem", marginBottom: 10 }}>📭</div>
							<div>No events found.</div>
							<div style={{ fontSize: "0.72rem", marginTop: 4 }}>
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
					tabIndex={-1}
					style={{
						position: "fixed",
						inset: 0,
						background: "oklch(0% 0 0 / 0.7)",
						zIndex: 1000,
						display: "flex",
						alignItems: "center",
						justifyContent: "center",
						padding: 20,
					}}
					onClick={() => setSelected(null)}
					onKeyDown={(e) => { if (e.key === "Escape") setSelected(null); }}
				>
					<div
						ref={jsonModalRef}
						role="dialog"
						aria-modal="true"
						aria-label="Event detail"
						style={{
							background: "var(--surface)",
							border: "1px solid var(--border)",
							borderRadius: 10,
							maxWidth: 720,
							width: "100%",
							maxHeight: "85vh",
							overflow: "auto",
							padding: 24,
						}}
						onClick={(e) => e.stopPropagation()}
						onKeyDown={(e) => e.stopPropagation()}
					>
						<div
							style={{
								display: "flex",
								justifyContent: "space-between",
								marginBottom: 14,
							}}
						>
							<Bdg c="a">{selected.event_type}</Bdg>
							<button
								type="button"
								className="btn-ghost"
								style={{ padding: "2px 10px" }}
								onClick={() => setSelected(null)}
							>
								✕
							</button>
						</div>
						<div
							style={{
								display: "grid",
								gridTemplateColumns: "120px 1fr",
								gap: "5px 12px",
								fontSize: "0.78rem",
								marginBottom: 14,
							}}
						>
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
									<span
										style={{
											color: "var(--t3)",
											fontFamily: "'JetBrains Mono', monospace",
										}}
									>
										{k}
									</span>
									<span style={{ color: "var(--t1)" }}>{v}</span>
								</>
							))}
						</div>
						<div
							style={{
								fontSize: "0.72rem",
								color: "var(--t3)",
								marginBottom: 5,
							}}
						>
							Payload JSON
						</div>
						<SyntaxHighlightedJson json={selected.payload_json} />
					</div>
				</div>
			)}
			{error && (
				<div className="msg-err" style={{ marginTop: 8 }}>
					{error}
					<button onClick={() => setError("")} style={{ float: "right", background: "none", border: "none", color: "inherit", cursor: "pointer" }}>×</button>
				</div>
			)}
		</div>
	);
}
