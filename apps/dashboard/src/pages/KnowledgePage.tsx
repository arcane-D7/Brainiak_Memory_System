import React, { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { useFocusTrap } from "../hooks/useFocusTrap";

type Fact = {
	id: string;
	workspace_id: string;
	project_id?: string | null;
	fact: string;
	themes: string[];
	category: string;
	language?: string | null;
	tags: string[];
	confidence: number;
	sensitivity: string;
	created_at: string;
	source?: string | null;
	is_template?: boolean | null;
	source_url?: string | null;
};

type WorkspaceInfo = { id: string; name: string };
type ProjectInfo = { id: string; name: string; root_path: string };

const CATEGORIES = [
	{ key: "", label: "All", icon: "📚", color: "var(--t2)" },
	{
		key: "documentation",
		label: "Docs",
		icon: "📄",
		color: "oklch(65% 0.12 230)",
	},
	{
		key: "snippet",
		label: "Snippets",
		icon: "📋",
		color: "oklch(70% 0.14 180)",
	},
	{
		key: "architecture",
		label: "Arch",
		icon: "🏗️",
		color: "oklch(68% 0.10 260)",
	},
	{
		key: "dependency",
		label: "Deps",
		icon: "🔗",
		color: "oklch(68% 0.11 152)",
	},
	{ key: "known_bug", label: "Bugs", icon: "🐛", color: "oklch(58% 0.16 22)" },
	{
		key: "breaking_change",
		label: "Breaking",
		icon: "⚠️",
		color: "oklch(65% 0.17 40)",
	},
	{
		key: "security",
		label: "Security",
		icon: "🔒",
		color: "oklch(60% 0.15 0)",
	},
	{
		key: "performance",
		label: "Perf",
		icon: "⚡",
		color: "oklch(72% 0.15 100)",
	},
	{
		key: "best_practice",
		label: "Practices",
		icon: "✅",
		color: "oklch(65% 0.13 140)",
	},
	{ key: "general", label: "General", icon: "💡", color: "var(--t3)" },
];

type TemplateKey = keyof typeof TEMPLATES;
const TEMPLATES = {
	freeform:   { icon: "📝", label: "Freeform",    cat: "general",       placeholder: "Enter any fact...", themes: "" },
	bug:        { icon: "🐛", label: "Known Bug",   cat: "known_bug",     placeholder: "Bug: ...\nImpact: ...\nFix/Workaround: ...", themes: "bug,issue" },
	snippet:    { icon: "📋", label: "Snippet",     cat: "snippet",       placeholder: "```lang\nyour code here\n```", themes: "snippet,code" },
	best_practice: { icon: "✅", label: "Best Practice", cat: "best_practice", placeholder: "Rule: ...\nWhy: ...\nWhen to apply: ...", themes: "practice,guide" },
	architecture:   { icon: "🏗️", label: "Architecture", cat: "architecture", placeholder: "Decision: ...\nContext: ...\nConsequences: ...", themes: "architecture,decision" },
	security:   { icon: "🔒", label: "Security",    cat: "security",      placeholder: "Risk: ...\nMitigation: ...\nAffected assets: ...", themes: "security,risk" },
	dependency: { icon: "🔗", label: "Dependency",  cat: "dependency",    placeholder: "Package: ...\nVersion: ...\nCompatibility: ...", themes: "dependency,lib" },
	howto:      { icon: "🧭", label: "How-To",      cat: "documentation", placeholder: "Goal: ...\nPrerequisites: ...\nSteps:\n1. ...", themes: "howto,guide" },
	checklist:  { icon: "☑️", label: "Checklist",  cat: "documentation", placeholder: "Title: ...\nItems:\n- [ ] ...", themes: "checklist,guide" },
} as const;

// ── Lightweight markdown renderer ─────────────────────────────────────────────
function _mdInline(text: string): React.ReactNode[] {
	const tokens: React.ReactNode[] = [];
	let s = text,
		k = 0;
	while (s.length > 0) {
		// **bold**
		const bm = s.match(/^\*\*(.+?)\*\*/);
		if (bm) {
			tokens.push(
				<strong key={k++} style={{ color: "var(--t1)", fontWeight: 700 }}>
					{bm[1]}
				</strong>,
			);
			s = s.slice(bm[0].length);
			continue;
		}
		// *italic*
		const im = s.match(/^\*([^*\n]+)\*/);
		if (im) {
			tokens.push(
				<em key={k++} style={{ color: "var(--t2)" }}>
					{im[1]}
				</em>,
			);
			s = s.slice(im[0].length);
			continue;
		}
		// `code`
		const cm = s.match(/^`([^`\n]+)`/);
		if (cm) {
			tokens.push(
				<code
					key={k++}
					style={{
						background: "oklch(14% 0.01 220)",
						padding: "0 4px",
						borderRadius: 3,
						fontSize: "0.88em",
						color: "oklch(76% 0.14 250)",
						fontFamily: "'JetBrains Mono',monospace",
					}}
				>
					{cm[1]}
				</code>,
			);
			s = s.slice(cm[0].length);
			continue;
		}
		// [text](url)
		const lm = s.match(/^\[([^\]]+)\]\((https?:\/\/[^)]+)\)/);
		if (lm) {
			tokens.push(
				<a
					key={k++}
					href={lm[2]}
					target="_blank"
					rel="noopener noreferrer"
					style={{ color: "var(--accent)" }}
				>
					{lm[1]}
				</a>,
			);
			s = s.slice(lm[0].length);
			continue;
		}
		// bare https://
		const um = s.match(/^(https?:\/\/[^\s)>\]]+)/);
		if (um) {
			const url = um[1].replace(/[.,;!?:]+$/, "");
			tokens.push(
				<a
					key={k++}
					href={url}
					target="_blank"
					rel="noopener noreferrer"
					style={{ color: "var(--accent)", wordBreak: "break-all" }}
				>
					{url}
				</a>,
			);
			s = s.slice(url.length);
			continue;
		}
		// accumulate plain char
		if (typeof tokens[tokens.length - 1] === "string") {
			tokens[tokens.length - 1] = (tokens[tokens.length - 1] as string) + s[0];
		} else {
			tokens.push(s[0]);
		}
		s = s.slice(1);
	}
	return tokens;
}

function renderMarkdown(text: string): React.ReactNode {
	if (!text) return null;
	const segments: Array<{
		type: "text" | "code";
		content: string;
		lang: string;
	}> = [];
	const fenceRe = /```(\w*)\n([\s\S]*?)```/g;
	let last = 0;
	let m: RegExpExecArray | null;
	// biome-ignore lint/suspicious/noAssignInExpressions: regex exec loop pattern
	while ((m = fenceRe.exec(text))) {
		if (m.index > last)
			segments.push({
				type: "text",
				content: text.slice(last, m.index),
				lang: "",
			});
		segments.push({ type: "code", content: m[2], lang: m[1] });
		last = m.index + m[0].length;
	}
	if (last < text.length)
		segments.push({ type: "text", content: text.slice(last), lang: "" });

	return (
		<>
			{segments.map((seg, si) => {
				if (seg.type === "code")
					return (
						<pre
							// biome-ignore lint/suspicious/noArrayIndexKey: segments are derived from parsed markdown, order is stable
							key={si}
							style={{
								background: "oklch(10% 0.008 220)",
								border: "1px solid oklch(22% 0.01 220)",
								borderRadius: 6,
								padding: "8px 12px",
								fontSize: "0.75rem",
								overflowX: "auto",
								color: "oklch(80% 0.06 220)",
								fontFamily: "'JetBrains Mono',monospace",
								marginTop: 8,
								marginBottom: 8,
							}}
						>
							{seg.lang && (
								<span
									style={{
										fontSize: "0.6rem",
										color: "var(--t3)",
										display: "block",
										marginBottom: 4,
									}}
								>
									{seg.lang}
								</span>
							)}
							{seg.content.trimEnd()}
						</pre>
					);
				const lines = seg.content.split("\n");
				return (
					// biome-ignore lint/suspicious/noArrayIndexKey: segments are derived from parsed markdown, order is stable
					<div key={si}>
						{lines.map((line, li) => {
							if (line.trim() === "")
								// biome-ignore lint/suspicious/noArrayIndexKey: line positions are stable within a segment
								return <div key={li} style={{ height: 6 }} />;
							// headings
							const hm = line.match(/^(#{1,3})\s+(.+)/);
							if (hm) {
								const sizes = ["1rem", "0.9rem", "0.82rem"];
								return (
									<div
										// biome-ignore lint/suspicious/noArrayIndexKey: line positions are stable within a segment
										key={li}
										style={{
											fontWeight: 700,
											fontSize: sizes[hm[1].length - 1],
											color: "var(--t1)",
											marginTop: 10,
											marginBottom: 4,
										}}
									>
										{_mdInline(hm[2])}
									</div>
								);
							}
							// list items
							const listm =
								line.match(/^\s*[-*+]\s+(.+)/) ||
								line.match(/^\s*\d+\.\s+(.+)/);
							if (listm)
								return (
									<div
										// biome-ignore lint/suspicious/noArrayIndexKey: line positions are stable within a segment
										key={li}
										style={{
											display: "flex",
											gap: 6,
											paddingLeft: 10,
											marginBottom: 2,
											lineHeight: 1.6,
										}}
									>
										<span
											style={{ color: "var(--t3)", minWidth: 10, marginTop: 1 }}
										>
											·
										</span>
										<span>{_mdInline(listm[1])}</span>
									</div>
								);
							return (
								// biome-ignore lint/suspicious/noArrayIndexKey: line positions are stable within a segment
								<div key={li} style={{ marginBottom: 2, lineHeight: 1.65 }}>
									{_mdInline(line)}
								</div>
							);
						})}
					</div>
				);
			})}
		</>
	);
}
// ─────────────────────────────────────────────────────────────────────────────

export default function KnowledgePage() {
	const [facts, setFacts] = useState<Fact[]>([]);
	const [total, setTotal] = useState(0);
	const [query, setQuery] = useState("");
	const [workspaceId, setWorkspaceId] = useState("global");
	const [projectId, setProjectId] = useState("");
	const [category, setCategory] = useState("");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState("");
	const [page, setPage] = useState(0);
	const [expandedId, setExpandedId] = useState<string | null>(null);
	const [modalFact, setModalFact] = useState<Fact | null>(null);
	const [showDelete, setShowDelete] = useState<string | null>(null);
	const [workspaces, setWorkspaces] = useState<WorkspaceInfo[]>([]);
	const [projects, setProjects] = useState<ProjectInfo[]>([]);
	// Manual fact creation
	const [showAdd, setShowAdd] = useState(false);
	const [newFact, setNewFact] = useState("");
	const [newCat, setNewCat] = useState("general");
	const [newThemes, setNewThemes] = useState("");
	const [newSource, setNewSource] = useState("");
	const [newSourceUrl, setNewSourceUrl] = useState("");
	const [selectedTemplate, setSelectedTemplate] = useState<TemplateKey | "">("");
	const [isTemplate, setIsTemplate] = useState(false);
	const [addingFact, setAddingFact] = useState(false);
	const pageSize = 25;

	// Sessions
	const [sessions, setSessions] = useState<
		Array<{ session_id: string; updated_at: string; fact_count: number }>
	>([]);
	const [selectedSession, setSelectedSession] = useState<string | null>(null);
	const [sessionFacts, setSessionFacts] = useState<Fact[]>([]);
	const [sessionBusy, setSessionBusy] = useState(false);
	const [sessionError, setSessionError] = useState("");
	const modalRef = useRef<HTMLDivElement>(null);
	useFocusTrap(modalRef, modalFact !== null);

	const loadSessions = useCallback(async () => {
		setSessionBusy(true);
		try {
			const r = await api.knowledge.sessions(
				workspaceId === "global" ? undefined : workspaceId,
			);
			setSessions(r.sessions ?? []);
		} catch (e: unknown) {
			setSessionError(String(e));
		} finally {
			setSessionBusy(false);
		}
	}, [workspaceId]);

	const openSession = async (sid: string) => {
		setSessionBusy(true);
		setSessionError("");
		try {
			const r = await api.knowledge.sessionFacts(
				sid,
				workspaceId === "global" ? undefined : workspaceId,
			);
			setSessionFacts(
				r.facts.map((f) => ({
					id: f.id,
					workspace_id: r.workspace_id,
					fact: f.fact,
					themes: f.themes,
					category: f.category,
					confidence: f.confidence,
					created_at: "",
					tags: [],
					sensitivity: "internal",
				})) as unknown as Fact[],
			);
			setSelectedSession(sid);
		} catch (e: unknown) {
			setSessionError(String(e));
		} finally {
			setSessionBusy(false);
		}
	};

	useEffect(() => {
		loadSessions();
		setSelectedSession(null);
		setSessionFacts([]);
	}, [loadSessions]);

	// Load workspaces
	useEffect(() => {
		(async () => {
			try {
				// biome-ignore lint/suspicious/noExplicitAny: api workspaces method has dynamic typing
				const ws = (await (api as any).workspaces?.list()) as
					| WorkspaceInfo[]
					| undefined;
				if (ws && ws.length > 0) setWorkspaces(ws);
			} catch {
				/* ok */
			}
		})();
	}, []);

	// Load projects when workspace changes
	useEffect(() => {
		if (workspaceId === "global") {
			setProjects([]);
			setProjectId("");
			return;
		}
		(async () => {
			try {
				// biome-ignore lint/suspicious/noExplicitAny: api projects method has dynamic typing
				const r = await (api as any).projects?.list(workspaceId);
				if (r?.projects) setProjects(r.projects);
			} catch {
				setProjects([]);
			}
		})();
	}, [workspaceId]);

	const load = useCallback(
		async (pageNum: number) => {
			setBusy(true);
			setError("");
			try {
				// biome-ignore lint/suspicious/noExplicitAny: api knowledge method has dynamic typing
				const r = await (api as any).knowledge?.list?.({
					query: query || undefined,
					workspace_id: workspaceId || "global",
					project_id: projectId || undefined,
					category: category || undefined,
					limit: pageSize,
					offset: pageNum * pageSize,
				});
				if (r) {
					setFacts(r.facts ?? []);
					setTotal(r.total ?? 0);
				}
			} catch (e: unknown) {
				const msg = e instanceof Error ? e.message : String(e);
				setError(msg || "Failed to load facts");
			} finally {
				setBusy(false);
			}
		},
		[query, workspaceId, projectId, category],
	);

	useEffect(() => {
		load(0);
		setPage(0);
	}, [load]);

	const goPage = (n: number) => {
		setPage(n);
		load(n);
	};

	const totalPages = Math.ceil(total / pageSize);
	const pages: number[] = [];
	const start = Math.max(0, page - 3);
	const end = Math.min(totalPages, page + 4);
	for (let i = start; i < end; i++) pages.push(i);
	if (start > 0) pages.unshift(-1);
	if (end < totalPages) pages.push(-1);

	const trunc = (s: string, n: number) =>
		s.length > n ? `${s.slice(0, n)}…` : s;
	const ts = (ts: string) => {
		try {
			return new Date(ts).toLocaleString();
		} catch {
			return ts.slice(0, 19);
		}
	};

	const handleAddFact = async () => {
		if (!newFact.trim()) return;
		setAddingFact(true);
		try {
			const themes = newThemes
				? newThemes
						.split(",")
						.map((t) => t.trim())
						.filter(Boolean)
				: [];
			// biome-ignore lint/suspicious/noExplicitAny: api knowledge method has dynamic typing
			await (api as any).knowledge?.create?.({
				fact: newFact.trim(),
				category: newCat,
				themes,
				workspace_id: workspaceId || "global",
				project_id: projectId || undefined,
				source: newSource.trim() || undefined,
				source_url: newSourceUrl.trim() || undefined,
				is_template: isTemplate || undefined,
			});
			setNewFact("");
			setNewThemes("");
			setNewSource("");
			setNewSourceUrl("");
			setSelectedTemplate("");
			setIsTemplate(false);
			setShowAdd(false);
			load(page);
		} catch (e: unknown) {
			const msg = e instanceof Error ? e.message : String(e);
			setError(msg || "Failed to add fact");
		} finally {
			setAddingFact(false);
		}
	};

	// ----- category badge render -----
	const catInfo = (cat: string) =>
		CATEGORIES.find((c) => c.key === cat) ?? CATEGORIES[0];

	const categoryBadge = (cat: string, size: "sm" | "md" = "sm") => {
		const ci = catInfo(cat);
		return (
			<span
				style={{
					display: "inline-flex",
					alignItems: "center",
					gap: 3,
					padding: size === "sm" ? "1px 7px" : "3px 10px",
					borderRadius: 4,
					fontSize: size === "sm" ? "0.62rem" : "0.7rem",
					fontWeight: 600,
					letterSpacing: "0.04em",
					background: `${ci.color}18`,
					color: ci.color,
					border: `1px solid ${ci.color}40`,
					fontFamily: "'JetBrains Mono', monospace",
				}}
			>
				{ci.icon} {ci.label}
			</span>
		);
	};

	const tagChip = (t: string) => (
		<span
			key={t}
			style={{
				display: "inline-flex",
				padding: "0px 6px",
				borderRadius: 3,
				fontSize: "0.6rem",
				background: "var(--border)",
				color: "var(--t3)",
				fontFamily: "'JetBrains Mono', monospace",
			}}
		>
			{t}
		</span>
	);

	const renderFact = (f: Fact) => {
		const isExpanded = expandedId === f.id;
		const ci = catInfo(f.category);

		return (
			<button
				key={f.id}
				type="button"
				style={{
					background: "var(--surface)",
					border: "1px solid var(--border)",
					borderRadius: 8,
					padding: "12px 16px",
					marginBottom: 8,
					cursor: "pointer",
					transition: "border-color 0.18s, background 0.18s",
					borderLeft: `3px solid ${ci.color}`,
					textAlign: "left",
					width: "100%",
					fontFamily: "inherit",
					fontSize: "inherit",
					color: "inherit",
					...(isExpanded
						? {
								borderColor: "var(--accent-dim)",
								background: "var(--surface-hi)",
							}
						: {}),
				}}
				onClick={() => setExpandedId(isExpanded ? null : f.id)}
			>
				{/* Top row: icon + category + project + language */}
				<div
					style={{
						display: "flex",
						alignItems: "center",
						gap: 8,
						marginBottom: 8,
						flexWrap: "wrap" as const,
					}}
				>
					<span style={{ fontSize: "1.1rem" }}>{ci.icon}</span>
					{categoryBadge(f.category, "sm")}
					{f.source && (
						<span
							style={{
								fontSize: "0.62rem",
								color: "oklch(72% 0.11 280)",
								background: "oklch(72% 0.11 280 / 0.12)",
								padding: "1px 7px",
								borderRadius: 4,
							}}
						>
							📎 {f.source}
						</span>
					)}
					{f.source_url && (
						<a
							href={f.source_url}
							target="_blank"
							rel="noopener noreferrer"
							style={{
								fontSize: "0.62rem",
								color: "var(--accent)",
								background: "oklch(60% 0.15 250 / 0.12)",
								padding: "1px 7px",
								borderRadius: 4,
								textDecoration: "none",
							}}
							onClick={(e) => e.stopPropagation()}
						>
							🔗 Link
						</a>
					)}
					{f.is_template && (
						<span
							style={{
								fontSize: "0.62rem",
								color: "oklch(70% 0.12 300)",
								background: "oklch(70% 0.12 300 / 0.12)",
								padding: "1px 7px",
								borderRadius: 4,
							}}
						>
							📌 Template
						</span>
					)}
					{f.project_id && (
						<span
							style={{
								fontSize: "0.62rem",
								fontWeight: 600,
								color: "oklch(73% 0.13 72)",
								background: "oklch(73% 0.13 72 / 0.12)",
								padding: "1px 7px",
								borderRadius: 4,
							}}
						>
							📦 {f.project_id}
						</span>
					)}
					{f.language && (
						<span
							style={{
								fontSize: "0.62rem",
								color: "oklch(72% 0.12 198)",
								background: "oklch(72% 0.12 198 / 0.12)",
								padding: "1px 7px",
								borderRadius: 4,
							}}
						>
							🔤 {f.language}
						</span>
					)}
					<div style={{ flex: 1 }} />
					<span
						title="Confidence"
						style={{
							fontSize: "0.62rem",
							color: "var(--t3)",
							display: "flex",
							alignItems: "center",
							gap: 3,
						}}
					>
						<span
							style={{
								background:
									f.confidence > 0.7 ? "var(--accent)" : "var(--amber)",
								width: 6,
								height: 6,
								borderRadius: "50%",
								display: "inline-block",
							}}
						/>
						{Math.round(f.confidence * 100)}%
					</span>
					<button
						type="button"
						className="btn-ghost"
						style={{ fontSize: "0.62rem", padding: "1px 7px" }}
						onClick={(e) => {
							e.stopPropagation();
							setModalFact(f);
						}}
					>
						View Full ↗
					</button>
					<button
						type="button"
						className="btn-ghost"
						style={{ fontSize: "0.62rem", padding: "1px 7px", color: "var(--danger)" }}
						onClick={(e) => {
							e.stopPropagation();
							setShowDelete(f.id);
						}}
						aria-label="Delete fact"
						title="Delete fact"
					>
						🗑️
					</button>
				</div>

				{/* Fact text */}
				<div
					style={{
						fontSize: "0.82rem",
						color: "var(--t1)",
						lineHeight: 1.55,
						wordBreak: "break-word",
						paddingLeft: 4,
					}}
				>
					{isExpanded
						? renderMarkdown(f.fact)
						: renderMarkdown(trunc(f.fact, 240))}
				</div>

				{/* Tags row */}
				{f.tags && f.tags.length > 0 && (
					<div
						style={{
							display: "flex",
							gap: 4,
							marginTop: 8,
							flexWrap: "wrap" as const,
						}}
					>
						{f.tags.map(tagChip)}
					</div>
				)}

				{/* Timestamp */}
				<div
					style={{
						display: "flex",
						justifyContent: "space-between",
						marginTop: 6,
						fontSize: "0.62rem",
						color: "var(--t3)",
					}}
				>
					<span>{ts(f.created_at)}</span>
					<span>{f.sensitivity}</span>
				</div>

				{/* Expanded details */}
				{isExpanded && (
					<div
						style={{
							marginTop: 12,
							padding: "10px 14px",
							background: "oklch(11% 0.008 210)",
							borderRadius: 6,
							fontSize: "0.7rem",
							color: "var(--t3)",
							fontFamily: "'JetBrains Mono', monospace",
						}}
					>
						<div>
							<b>ID:</b> {f.id}
						</div>
						<div>
							<b>Workspace:</b> {f.workspace_id}
						</div>
						<div>
							<b>Category:</b> {f.category} · <b>Sensitivity:</b>{" "}
							{f.sensitivity}
						</div>
						<div>
							<b>Themes:</b> {(f.themes ?? []).join(", ") || "—"}
						</div>
						<div style={{ marginTop: 6, color: "var(--t2)" }}>
							{renderMarkdown(f.fact)}
						</div>
					</div>
				)}
			</button>
		);
	};

	return (
		<div className="page">
			<PageHead prefix="sys.08" title="Global Knowledge" />

			{/* ── Selectors row ── */}
			<div
				style={{
					display: "flex",
					gap: 10,
					alignItems: "flex-end",
					flexWrap: "wrap",
					marginBottom: 10,
				}}
			>
				{/* Workspace */}
				<div style={{ minWidth: 160 }}>
					<div className="sub-label">Workspace</div>
					<select
						className="field"
						style={{ width: "100%", padding: "6px 8px" }}
						value={workspaceId}
						onChange={(e) => {
							setWorkspaceId(e.target.value);
							setProjectId("");
						}}
					>
						<option value="global">🌐 Global</option>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name}
							</option>
						))}
					</select>
				</div>

				{/* Project (when workspace is not global) */}
				{workspaceId !== "global" && projects.length > 0 && (
					<div style={{ minWidth: 160 }}>
						<div className="sub-label">Project</div>
						<select
							className="field"
							style={{ width: "100%", padding: "6px 8px" }}
							value={projectId}
							onChange={(e) => setProjectId(e.target.value)}
						>
							<option value="">All Projects</option>
							{projects.map((p) => (
								<option key={p.id} value={p.id}>
									{p.name}
								</option>
							))}
						</select>
					</div>
				)}

				{/* Search */}
				<div style={{ flex: 1, minWidth: 160 }}>
					<div className="sub-label">Search</div>
					<input
						className="field"
						style={{ width: "100%" }}
						placeholder="Search facts…"
						value={query}
						onChange={(e) => setQuery(e.target.value)}
						onKeyDown={(e) => {
							if (e.key === "Enter") {
								setExpandedId(null);
								load(0);
							}
						}}
					/>
				</div>

				<div style={{ display: "flex", alignItems: "flex-end" }}>
					<button
						type="button"
						className="btn"
						style={{ height: 34 }}
						onClick={() => {
							setExpandedId(null);
							load(0);
						}}
						disabled={busy}
						aria-label="Search facts"
					>
						{busy ? "⟳" : "🔍"}
					</button>
				</div>
			</div>

			{/* ── Category filter chips ── */}
			<div
				style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 12 }}
			>
				{CATEGORIES.map((c) => (
					<button
						type="button"
						key={c.key}
						onClick={() => {
							setCategory(c.key === category ? "" : c.key);
							setExpandedId(null);
						}}
						style={{
							display: "inline-flex",
							alignItems: "center",
							gap: 4,
							padding: "3px 10px",
							borderRadius: 14,
							border: "1px solid var(--border)",
							background: c.key === category ? `${c.color}20` : "transparent",
							color: c.key === category ? c.color : "var(--t3)",
							borderColor:
								c.key === category ? `${c.color}60` : "var(--border)",
							fontSize: "0.68rem",
							cursor: "pointer",
							fontWeight: c.key === category ? 600 : 400,
							transition: "all 0.15s",
						}}
					>
						{c.icon} {c.label}
					</button>
				))}
				<button
					type="button"
					className="btn-ghost"
					style={{ fontSize: "0.68rem", padding: "3px 10px", borderRadius: 14 }}
					onClick={() => setShowAdd(!showAdd)}
				>
					{showAdd ? "✕ Cancel" : "+ Add Fact"}
				</button>
			</div>

			{/* ── Sessions panel ── */}
			{!showAdd && (
				<div className="card" style={{ marginBottom: 14 }}>
					<div
						style={{
							display: "flex",
							alignItems: "center",
							justifyContent: "space-between",
							marginBottom: sessions.length > 0 ? 12 : 0,
						}}
					>
						<div className="card-title" style={{ marginBottom: 0 }}>
							Analysis Sessions · {sessions.length}
						</div>
						<button
							type="button"
							className="btn-ghost"
							onClick={loadSessions}
							disabled={sessionBusy}
						>
							{sessionBusy ? "⟳" : "↻ Refresh"}
						</button>
					</div>
					{sessionError && (
						<div className="msg-err" style={{ marginTop: 8 }}>
							{sessionError}
						</div>
					)}
					{sessions.length === 0 && !sessionBusy && !sessionError && (
						<div
							style={{
								padding: "28px 12px",
								textAlign: "center",
								color: "var(--t3)",
								fontSize: "0.76rem",
							}}
						>
							No analysis sessions found.
						</div>
					)}
					<div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
						{sessions.map((s) => (
							<button
								type="button"
								key={s.session_id}
								onClick={() =>
									openSession(s.session_id === selectedSession ? "" : s.session_id)
								}
								style={{
									display: "flex",
									alignItems: "center",
									justifyContent: "space-between",
									padding: "8px 12px",
									borderRadius: 6,
									border: "1px solid var(--border)",
									background:
										s.session_id === selectedSession
											? "var(--surface-hi)"
											: "var(--surface)",
									cursor: "pointer",
									color: "var(--t2)",
									fontSize: "0.76rem",
									textAlign: "left",
									fontFamily: "inherit",
								}}
							>
								<span
									style={{
										fontFamily: "'JetBrains Mono',monospace",
										fontSize: "0.68rem",
									}}
								>
									📂 {s.session_id.slice(0, 16)}…
								</span>
								<div style={{ display: "flex", alignItems: "center", gap: 8 }}>
									<Bdg c="b">{s.fact_count} facts</Bdg>
									<span style={{ fontSize: "0.6rem", color: "var(--t3)" }}>
										{new Date(s.updated_at).toLocaleDateString()}
									</span>
									<span style={{ fontSize: "0.6rem", color: "var(--t3)" }}>
										{s.session_id === selectedSession ? "▲" : "▼"}
									</span>
								</div>
							</button>
						))}
					</div>

					{/* Expanded session facts */}
					{selectedSession && sessionFacts.length > 0 && (
						<div
							style={{
								marginTop: 10,
								padding: "12px 14px",
								background: "var(--surface)",
								borderRadius: 6,
								border: "1px solid var(--border)",
								display: "flex",
								flexDirection: "column",
								gap: 8,
							}}
						>
							<div
								style={{
									fontSize: "0.72rem",
									color: "var(--t3)",
									fontWeight: 600,
									marginBottom: 4,
								}}
							>
								Facts in session
							</div>
							{sessionFacts.map(renderFact)}
						</div>
					)}
				</div>
			)}

			{/* ── Add Fact form ── */}
			{showAdd && (
				<div
					style={{
						background: "var(--surface-hi)",
						border: "1px solid var(--accent-dim)",
						borderRadius: 8,
						padding: 14,
						marginBottom: 14,
					}}
				>
					<div
						style={{
							fontSize: "0.78rem",
							fontWeight: 600,
							marginBottom: 10,
							color: "var(--t1)",
						}}
					>
						✏️ Add Knowledge Fact
					</div>

					{/* Template picker */}
					<div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 10 }}>
						{(Object.keys(TEMPLATES) as TemplateKey[]).map((tk) => {
							const t = TEMPLATES[tk];
							const active = selectedTemplate === tk;
							return (
								<button
									type="button"
									key={tk}
									onClick={() => {
										setSelectedTemplate(active ? "" : tk);
										setNewCat(t.cat);
										setNewThemes(t.themes);
										setNewFact("");
									}}
									style={{
										display: "inline-flex",
										alignItems: "center",
										gap: 4,
										padding: "3px 10px",
										borderRadius: 14,
										border: `1px solid ${active ? "var(--accent)" : "var(--border)"}`,
										background: active ? "var(--accent-dim)" : "transparent",
										color: active ? "var(--accent)" : "var(--t3)",
										fontSize: "0.68rem",
										cursor: "pointer",
										fontWeight: active ? 600 : 400,
										transition: "all 0.15s",
									}}
								>
									{t.icon} {t.label}
								</button>
							);
						})}
					</div>

					<textarea
						className="field"
						style={{ width: "100%", minHeight: 90, marginBottom: 8 }}
						placeholder={
							selectedTemplate
								? TEMPLATES[selectedTemplate].placeholder
								: "Enter a fact, tip, snippet, or known issue…"
						}
						value={newFact}
						onChange={(e) => setNewFact(e.target.value)}
					/>
					<div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
						<div style={{ minWidth: 120 }}>
							<div className="sub-label">Category</div>
							<select
								className="field"
								style={{
									width: "100%",
									padding: "4px 6px",
									fontSize: "0.7rem",
								}}
								value={newCat}
								onChange={(e) => setNewCat(e.target.value)}
							>
								{CATEGORIES.filter((c) => c.key !== "").map((c) => (
									<option key={c.key} value={c.key}>
										{c.label}
									</option>
								))}
							</select>
						</div>
						<div style={{ flex: 1, minWidth: 120 }}>
							<div className="sub-label">Themes</div>
							<input
								className="field"
								style={{ width: "100%" }}
								placeholder="e.g. rust, axum, testing"
								value={newThemes}
								onChange={(e) => setNewThemes(e.target.value)}
							/>
						</div>
						<div style={{ flex: 1, minWidth: 120 }}>
							<div className="sub-label">Source</div>
							<input
								className="field"
								style={{ width: "100%" }}
								placeholder="e.g. VS Code conversation, GitHub"
								value={newSource}
								onChange={(e) => setNewSource(e.target.value)}
							/>
						</div>
						<div style={{ flex: 1, minWidth: 120 }}>
							<div className="sub-label">Source URL</div>
							<input
								className="field"
								style={{ width: "100%" }}
								placeholder="https://..."
								value={newSourceUrl}
								onChange={(e) => setNewSourceUrl(e.target.value)}
							/>
						</div>
						<div style={{ display: "flex", alignItems: "flex-end", gap: 10 }}>
							<label
								style={{
									display: "inline-flex",
									alignItems: "center",
									gap: 4,
									fontSize: "0.7rem",
									color: "var(--t2)",
									cursor: "pointer",
									userSelect: "none",
								}}
							>
								<input
									type="checkbox"
									checked={isTemplate}
									onChange={(e) => setIsTemplate(e.target.checked)}
									style={{ accentColor: "var(--accent)" }}
								/>
								Template
							</label>
							<button
								type="button"
								className="btn"
								style={{ height: 30, fontSize: "0.72rem" }}
								onClick={handleAddFact}
								disabled={addingFact || !newFact.trim()}
							>
								{addingFact ? "Saving…" : "Save Fact"}
							</button>
						</div>
					</div>
				</div>
			)}

			{error && <div className="msg-err">{error}</div>}

			{/* ── Stats bar ── */}
			<div
				style={{
					marginBottom: 8,
					fontSize: "0.7rem",
					color: "var(--t3)",
					display: "flex",
					justifyContent: "space-between",
					alignItems: "center",
				}}
			>
				<span>
					{total} facts {query || category || projectId ? "· filtered" : ""}
				</span>
				{totalPages > 1 && (
					<span>
						Page {page + 1} of {totalPages}
					</span>
				)}
			</div>

			{/* ── Facts list ── */}
			<div>
				{facts.length === 0 && !busy && (
					<div
						style={{
							padding: "60px 20px",
							textAlign: "center",
							color: "var(--t3)",
						}}
					>
						<div style={{ fontSize: "2.5rem", marginBottom: 12 }}>📚</div>
						<div style={{ fontSize: "0.9rem", marginBottom: 6 }}>
							No facts yet
						</div>
						<div style={{ fontSize: "0.72rem" }}>
							Run <code>brainiak api</code> then{" "}
							<code>POST /api/v1/ops/knowledge/populate/projects</code>
						</div>
						<div
							style={{ fontSize: "0.72rem", marginTop: 4, color: "var(--t3)" }}
						>
							or click <b>+ Add Fact</b> to manually contribute knowledge.
						</div>
					</div>
				)}
				{facts.map(renderFact)}
			</div>

			{/* ── Pagination ── */}
			{totalPages > 1 && (
				<div
					style={{
						display: "flex",
						justifyContent: "center",
						gap: 6,
						marginTop: 20,
						marginBottom: 10,
					}}
				>
					<button
						type="button"
						className="btn-ghost"
						style={{ width: 32, justifyContent: "center", padding: "4px 0" }}
						disabled={page === 0}
						onClick={() => goPage(page - 1)}
						aria-label="Previous page"
					>
						◀
					</button>
					{pages.map((pg, i) =>
						pg === -1 ? (
							<span
								// biome-ignore lint/suspicious/noArrayIndexKey: pagination ellipsis has no stable id
								key={`el-${i}`}
								style={{
									width: 32,
									textAlign: "center",
									color: "var(--t3)",
									paddingTop: 4,
								}}
							>
								…
							</span>
						) : (
							<button
								type="button"
								key={pg}
								className={pg === page ? "btn" : "btn-ghost"}
								style={{
									width: 32,
									justifyContent: "center",
									padding: "4px 0",
								}}
								onClick={() => goPage(pg)}
							>
								{pg + 1}
							</button>
						),
					)}
					<button
						type="button"
						className="btn-ghost"
						style={{ width: 32, justifyContent: "center", padding: "4px 0" }}
						disabled={page >= totalPages - 1}
						onClick={() => goPage(page + 1)}
						aria-label="Next page"
					>
						▶
					</button>
				</div>
			)}

			{showDelete && workspaceId && (
				<ConfirmDialog
					title="Delete Fact"
					message="Permanently delete this knowledge fact? This cannot be undone."
					confirmLabel="Delete"
					variant="danger"
					onConfirm={async () => {
						try {
							// biome-ignore lint/suspicious/noExplicitAny: api knowledge method has dynamic typing
							await (api as any).knowledge?.delete?.(workspaceId, showDelete);
							setFacts((prev) => prev.filter((f) => f.id !== showDelete));
						} catch (e: unknown) {
							setError(String(e));
						}
						setShowDelete(null);
					}}
					onCancel={() => setShowDelete(null)}
				/>
			)}

			{/* ── Fact detail modal ── */}
			{modalFact && (
				// biome-ignore lint/a11y/noStaticElementInteractions: modal overlay needs click-to-close
				<div
					role="presentation"
					tabIndex={-1}
					style={{
						position: "fixed",
						inset: 0,
						background: "oklch(0% 0 0 / 0.78)",
						zIndex: 1100,
						display: "flex",
						alignItems: "center",
						justifyContent: "center",
						padding: 20,
					}}
					onClick={() => setModalFact(null)}
					onKeyDown={(e) => {
						if (e.key === "Escape") setModalFact(null);
					}}
				>
					<div
						ref={modalRef}
						role="dialog"
						aria-modal="true"
						aria-label="Fact detail"
						style={{
							background: "var(--surface)",
							border: "1px solid var(--border)",
							borderRadius: 12,
							maxWidth: 760,
							width: "100%",
							maxHeight: "88vh",
							overflow: "auto",
							padding: 28,
							display: "flex",
							flexDirection: "column" as const,
							gap: 16,
						}}
						onClick={(e) => e.stopPropagation()}
						onKeyDown={(e) => e.stopPropagation()}
					>
						{/* Modal header */}
						<div
							style={{
								display: "flex",
								justifyContent: "space-between",
								alignItems: "flex-start",
							}}
						>
							<div
								style={{
									display: "flex",
									gap: 8,
									flexWrap: "wrap" as const,
									alignItems: "center",
								}}
							>
								{categoryBadge(modalFact.category, "md")}
								{modalFact.language && <Bdg c="b">{modalFact.language}</Bdg>}
								{modalFact.sensitivity !== "internal" && (
									<Bdg c="r">{modalFact.sensitivity}</Bdg>
								)}
							</div>
							<button
								type="button"
								className="btn-ghost"
								style={{ padding: "2px 10px" }}
								onClick={() => setModalFact(null)}
							>
								✕
							</button>
						</div>

						{/* Fact content — try to parse as JSON structured fact */}
						{(() => {
							let structured: {
								title?: string;
								summary?: string;
								description?: string;
								examples?: string[];
								links?: string[];
							} | null = null;
							try {
								structured = JSON.parse(modalFact.fact);
							} catch {
								/* plain text */
							}
							if (
								structured &&
								typeof structured === "object" &&
								(structured.title ||
									structured.summary ||
									structured.description)
							) {
								return (
									<div>
										{structured.title && (
											<div
												style={{
													fontSize: "1.1rem",
													fontWeight: 700,
													color: "var(--t1)",
													marginBottom: 8,
												}}
											>
												{structured.title}
											</div>
										)}
										{structured.summary && (
											<div
												style={{
													fontSize: "0.88rem",
													color: "var(--t2)",
													lineHeight: 1.65,
													marginBottom: 12,
												}}
											>
												{structured.summary}
											</div>
										)}
										{structured.description && (
											<div
												style={{
													fontSize: "0.83rem",
													color: "var(--t2)",
													lineHeight: 1.7,
													whiteSpace: "pre-wrap" as const,
												}}
											>
												{structured.description}
											</div>
										)}
										{structured.examples && structured.examples.length > 0 && (
											<div style={{ marginTop: 14 }}>
												<div
													style={{
														fontSize: "0.72rem",
														color: "var(--t3)",
														marginBottom: 6,
														fontWeight: 600,
													}}
												>
													EXAMPLES
												</div>
												{structured.examples.map((ex, i) => (
													<pre
														// biome-ignore lint/suspicious/noArrayIndexKey: examples are append-only
														key={i}
														style={{
															background: "oklch(10% 0.008 210)",
															borderRadius: 6,
															padding: "8px 12px",
															fontSize: "0.75rem",
															overflowX: "auto",
															color: "var(--t2)",
															marginBottom: 8,
														}}
													>
														{ex}
													</pre>
												))}
											</div>
										)}
										{structured.links && structured.links.length > 0 && (
											<div style={{ marginTop: 12 }}>
												<div
													style={{
														fontSize: "0.72rem",
														color: "var(--t3)",
														marginBottom: 6,
														fontWeight: 600,
													}}
												>
													LINKS
												</div>
												{structured.links.map((l, i) => (
													// biome-ignore lint/suspicious/noArrayIndexKey: links are append-only
													<div key={i}>
														<a
															href={l}
															target="_blank"
															rel="noopener noreferrer"
															style={{
																color: "var(--accent)",
																fontSize: "0.8rem",
															}}
														>
															{l}
														</a>
													</div>
												))}
											</div>
										)}
									</div>
								);
							}
							// Render plain markdown-ish text
							return (
								<div
									style={{
										fontSize: "0.85rem",
										color: "var(--t1)",
										lineHeight: 1.75,
									}}
								>
									{renderMarkdown(modalFact.fact)}
								</div>
							);
						})()}

						{/* Metadata footer */}
						<div
							style={{
								borderTop: "1px solid var(--border)",
								paddingTop: 12,
								display: "grid",
								gridTemplateColumns: "100px 1fr",
								gap: "4px 10px",
								fontSize: "0.72rem",
							}}
						>
							{[
								["ID", modalFact.id],
								["Workspace", modalFact.workspace_id],
								["Category", modalFact.category],
								["Themes", (modalFact.themes ?? []).join(", ") || "—"],
								["Created", ts(modalFact.created_at)],
							].map(([k, v]) => (
								<React.Fragment key={k}>
									<span style={{ color: "var(--t3)" }}>{k}</span>
									<span
										style={{
											color: "var(--t2)",
											fontFamily: "'JetBrains Mono', monospace",
											fontSize: "0.69rem",
										}}
									>
										{v}
									</span>
								</React.Fragment>
							))}
						</div>
					</div>
				</div>
			)}
		</div>
	);
}
