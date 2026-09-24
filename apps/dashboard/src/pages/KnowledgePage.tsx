import React, { useCallback, useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { useSearchParams } from "react-router-dom";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { EmptyState } from "../atoms/EmptyState";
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
				<strong key={k++} className="text-foreground font-bold">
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
				<em key={k++} className="text-muted-foreground">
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
key={k++} className="bg-[oklch(14% 0.01 220)] px-1 py-0 rounded-[3px] text-[0.88em] text-[oklch(76% 0.14 250)] font-mono">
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
rel="noopener noreferrer" className="text-primary">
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
rel="noopener noreferrer" className="text-primary break-all">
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
key={si} className="bg-[oklch(10% 0.008 220)] border border-[oklch(22%0.01220)] rounded-md px-3 py-2 text-xs overflow-x-auto text-[oklch(80% 0.06 font-mono mt-2 mb-2">
							{seg.lang && (
								<span className="text-[0.6rem] text-[var(--t3)] block mb-1">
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
								return <div key={li} className="h-[6px]"/>;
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
key={li} className="flex gap-1.5 pl-2.5 mb-0.5 leading-relaxed">
										<span className="text-[var(--t3)] min-w-[10px] mt-[1px]">
											·
										</span>
										<span>{_mdInline(listm[1])}</span>
									</div>
								);
							return (
								// biome-ignore lint/suspicious/noArrayIndexKey: line positions are stable within a segment
								<div key={li} className="mb-0.5 leading-relaxed">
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
	// Deep-link support (audit gap): /knowledge?q=<term> seeds the search.
	const [searchParams] = useSearchParams();
	const [query, setQuery] = useState(() => searchParams.get("q") ?? "");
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
				className={`inline-flex items-center gap-[3px] rounded font-mono font-semibold tracking-[0.04em]${size === "sm" ? "px-[7px] py-px text-[0.62rem]" : "px-2.5 py-[3px] text-[0.7rem]"}`}
				style={{
					background: `${ci.color}18`,
					color: ci.color,
					border: `1px solid ${ci.color}40`,
				}}
			>
				{ci.icon} {ci.label}
			</span>
		);
	};

	const tagChip = (t: string) => (
		<span
key={t} className="inline-flex px-1.5 py-0 rounded-[3px] text-[0.6rem] bg-[var(--border)] text-[var(--t3)] font-mono">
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
				className={`mb-2 w-full cursor-pointer rounded-lg border border-border px-4 py-3 text-left text-inherit transition-[border-color,background] duration-200${isExpanded
						? "border-[var(--accent-dim)] bg-muted"
						: "bg-card"}`}
				style={{ borderLeft: `3px solid ${ci.color}` }}
				onClick={() => setExpandedId(isExpanded ? null : f.id)}
			>
				{/* Top row: icon + category + project + language */}
				<div className="mb-2 flex flex-wrap items-center gap-2">
					<span className="text-lg">{ci.icon}</span>
					{categoryBadge(f.category, "sm")}
					{f.source && (
						<span className="text-[0.62rem] text-[oklch(72% 0.11 280)] bg-[oklch(72% 280 / 0.12)] px-[7px] py-[1px] rounded">
							📎 {f.source}
						</span>
					)}
					{f.source_url && (
						<a
href={f.source_url}
target="_blank"
rel="noopener noreferrer" onClick={(e) => e.stopPropagation()} className="text-[0.62rem] text-primary bg-[oklch(60% 0.15 250 / 0.12)] px-[7px] py-[1px] rounded no-underline">
							🔗 Link
						</a>
					)}
					{f.is_template && (
						<span className="text-[0.62rem] text-[oklch(70% 0.12 300)] bg-[oklch(70% 300 / 0.12)] px-[7px] py-[1px] rounded">
							📌 Template
						</span>
					)}
					{f.project_id && (
						<span className="text-[0.62rem] font-semibold text-[oklch(73% 0.13 72)] bg-[oklch(73% 72 / 0.12)] px-[7px] py-[1px] rounded">
							📦 {f.project_id}
						</span>
					)}
					{f.language && (
						<span className="text-[0.62rem] text-[oklch(72% 0.12 198)] bg-[oklch(72% 198 / 0.12)] px-[7px] py-[1px] rounded">
							🔤 {f.language}
						</span>
					)}
					<div className="flex-1"/>
					<span
title="Confidence" className="text-[0.62rem] text-[var(--t3)] flex items-center gap-[3px]">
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
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.62rem] px-[7px] py-[1px]" onClick={(e) => {
e.stopPropagation();
setModalFact(f);
						}}
					>
						View Full ↗
					</button>
					<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.62rem] px-[7px] py-[1px] text-destructive" onClick={(e) => {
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
				<div className="text-[0.82rem] text-foreground leading-relaxed break-words pl-1">
					{isExpanded
						? renderMarkdown(f.fact)
						: renderMarkdown(trunc(f.fact, 240))}
				</div>

				{/* Tags row */}
				{f.tags && f.tags.length > 0 && (
					<div className="mt-2 flex flex-wrap gap-1">
						{f.tags.map(tagChip)}
					</div>
				)}

				{/* Timestamp */}
				<div className="flex justify-between mt-1.5 text-[0.62rem] text-[var(--t3)]">
					<span>{ts(f.created_at)}</span>
					<span>{f.sensitivity}</span>
				</div>

				{/* Expanded details */}
				{isExpanded && (
					<div className="mt-3 px-3.5 py-2.5 bg-[oklch(11% 0.008 210)] rounded-md text-[0.7rem] text-[var(--t3)] font-mono">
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
						<div className="mt-1.5 text-muted-foreground">
							{renderMarkdown(f.fact)}
						</div>
					</div>
				)}
			</button>
		);
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.08" title="Global Knowledge" />

			{/* ── Selectors row ── */}
			<div className="flex gap-2.5 items-end flex-wrap mb-2.5">
				{/* Workspace */}
				<div className="min-w-[160px]">
					<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Workspace</div>
					<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full px-2 py-1.5" value={workspaceId}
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
					<div className="min-w-[160px]">
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Project</div>
						<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full px-2 py-1.5" value={projectId}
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
				<div className="flex-1 min-w-[160px]">
					<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Search</div>
					<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full" placeholder="Search facts…"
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

				<div className="flex items-end">
					<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none h-[34px]" onClick={() => {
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
			<div className="flex gap-1.5 flex-wrap mb-3">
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
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed text-[0.68rem] px-[10px] py-[3px] rounded-[14px]" onClick={() => setShowAdd(!showAdd)}
				>
					{showAdd ? "✕ Cancel" : "+ Add Fact"}
				</button>
			</div>

			{/* ── Sessions panel ── */}
			{!showAdd && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-3.5" >
					<div
						style={{
							display: "flex",
							alignItems: "center",
							justifyContent: "space-between",
							marginBottom: sessions.length > 0 ? 12 : 0,
						}}
					>
						<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-0" >
							Analysis Sessions · {sessions.length}
						</div>
						<button
							type="button"
							className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
							onClick={loadSessions}
							disabled={sessionBusy}
						>
							{sessionBusy ? "⟳" : "↻ Refresh"}
						</button>
					</div>
					{sessionError && (
						<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mt-2" >
							{sessionError}
						</div>
					)}
					{sessions.length === 0 && !sessionBusy && !sessionError && (
						<div className="px-[12px] py-[28px] text-center text-[var(--t3)] text-[0.76rem]">
							No analysis sessions found.
						</div>
					)}
					<div className="flex flex-col gap-1.5">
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
								<span className="font-mono text-[0.68rem]">
									📂 {s.session_id.slice(0, 16)}…
								</span>
								<div className="flex items-center gap-2">
									<Bdg c="b">{s.fact_count} facts</Bdg>
									<span className="text-[0.6rem] text-[var(--t3)]">
										{new Date(s.updated_at).toLocaleDateString()}
									</span>
									<span className="text-[0.6rem] text-[var(--t3)]">
										{s.session_id === selectedSession ? "▲" : "▼"}
									</span>
								</div>
							</button>
						))}
					</div>

					{/* Expanded session facts */}
					{selectedSession && sessionFacts.length > 0 && (
						<div className="mt-2.5 px-3.5 py-3 bg-card rounded-md border flex flex-col gap-2">
							<div className="text-[0.72rem] text-[var(--t3)] font-semibold mb-1">
								Facts in session
							</div>
							{sessionFacts.map(renderFact)}
						</div>
					)}
				</div>
			)}

			{/* ── Add Fact form ── */}
			{showAdd && (
				<div className="bg-muted border rounded-lg p-3.5 mb-3.5">
					<div className="text-[0.78rem] font-semibold mb-2.5 text-foreground">
						✏️ Add Knowledge Fact
					</div>

					{/* Template picker */}
					<div className="flex gap-1.5 flex-wrap mb-2.5">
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
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full min-h-[90px] mb-2" placeholder={
selectedTemplate
								? TEMPLATES[selectedTemplate].placeholder
								: "Enter a fact, tip, snippet, or known issue…"
						}
value={newFact}
onChange={(e) => setNewFact(e.target.value)}
/>
					<div className="flex gap-2.5 flex-wrap">
						<div className="min-w-[120px]">
							<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Category</div>
							<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full px-1.5 py-1 text-[0.7rem]" value={newCat}
onChange={(e) => setNewCat(e.target.value)}
							>
								{CATEGORIES.filter((c) => c.key !== "").map((c) => (
									<option key={c.key} value={c.key}>
										{c.label}
									</option>
								))}
							</select>
						</div>
						<div className="flex-1 min-w-[120px]">
							<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Themes</div>
							<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full" placeholder="e.g. rust, axum, testing"
value={newThemes}
onChange={(e) => setNewThemes(e.target.value)}
/>
						</div>
						<div className="flex-1 min-w-[120px]">
							<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Source</div>
							<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full" placeholder="e.g. VS Code conversation, GitHub"
value={newSource}
onChange={(e) => setNewSource(e.target.value)}
/>
						</div>
						<div className="flex-1 min-w-[120px]">
							<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Source URL</div>
							<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-full" placeholder="https://..."
value={newSourceUrl}
onChange={(e) => setNewSourceUrl(e.target.value)}
/>
						</div>
						<div className="flex items-end gap-2.5">
							<label className="inline-flex items-center gap-1 text-[0.7rem] text-muted-foreground cursor-pointer select-none">
								<input
type="checkbox"
checked={isTemplate}
onChange={(e) => setIsTemplate(e.target.checked)} className="accent-[var(--accent)]"/>
								Template
							</label>
							<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none h-[30px] text-[0.72rem]" onClick={handleAddFact}
disabled={addingFact || !newFact.trim()}
							>
								{addingFact ? "Saving…" : "Save Fact"}
							</button>
						</div>
					</div>
				</div>
			)}

			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}

			{/* ── Stats bar ── */}
			<div className="mb-2 text-[0.7rem] text-[var(--t3)] flex justify-between items-center">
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
					<EmptyState
						icon="📚"
						title="No facts yet"
						hint='Run "brainiak api" then POST /api/v1/ops/knowledge/populate/projects — or click + Add Fact to contribute knowledge manually.'
					/>
				)}
				{facts.map(renderFact)}
			</div>

			{/* ── Pagination ── */}
			{totalPages > 1 && (
				<div className="flex justify-center gap-1.5 mt-5 mb-2.5">
					<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed w-[32px] justify-center px-0 py-1" disabled={page === 0}
onClick={() => goPage(page - 1)}
aria-label="Previous page"
					>
						◀
					</button>
					{pages.map((pg, i) =>
						pg === -1 ? (
							<span
// biome-ignore lint/suspicious/noArrayIndexKey: pagination ellipsis has no stable id
key={`el-${i}`} className="w-[32px] text-center text-[var(--t3)] pt-1">
								…
							</span>
						) : (
							<button
type="button"
key={pg}
className={cn(pg === page ? "btn" : "btn-ghost", "w-[32px] justify-center px-0 py-1")} onClick={() => goPage(pg)}
							>
								{pg + 1}
							</button>
						),
					)}
					<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed w-[32px] justify-center px-0 py-1" disabled={page >= totalPages - 1}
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
tabIndex={-1} onClick={() => setModalFact(null)}
onKeyDown={(e) => {
if (e.key === "Escape") setModalFact(null);
					}} className="fixed inset-0 bg-[oklch(0% 0 / 0.78)] z-[1100] flex items-center justify-center p-5">
					<div
ref={modalRef}
role="dialog"
aria-modal="true"
aria-label="Fact detail" onClick={(e) => e.stopPropagation()}
onKeyDown={(e) => e.stopPropagation()} className="bg-card border rounded-xl max-w-[760px] w-full max-h-[88vh] overflow-auto p-[28px] flex flex-col gap-4">
						{/* Modal header */}
						<div className="flex justify-between items-start">
							<div className="flex gap-2 flex-wrap items-center">
								{categoryBadge(modalFact.category, "md")}
								{modalFact.language && <Bdg c="b">{modalFact.language}</Bdg>}
								{modalFact.sensitivity !== "internal" && (
									<Bdg c="r">{modalFact.sensitivity}</Bdg>
								)}
							</div>
							<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-2.5 py-0.5" onClick={() => setModalFact(null)}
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
											<div className="text-lg font-bold text-foreground mb-2">
												{structured.title}
											</div>
										)}
										{structured.summary && (
											<div className="text-[0.88rem] text-muted-foreground leading-relaxed mb-3">
												{structured.summary}
											</div>
										)}
										{structured.description && (
											<div className="text-[0.83rem] text-muted-foreground leading-relaxed whitespace-pre-wrap">
												{structured.description}
											</div>
										)}
										{structured.examples && structured.examples.length > 0 && (
											<div className="mt-3.5">
												<div className="text-[0.72rem] text-[var(--t3)] mb-1.5 font-semibold">
													EXAMPLES
												</div>
												{structured.examples.map((ex, i) => (
													<pre
// biome-ignore lint/suspicious/noArrayIndexKey: examples are append-only
key={i} className="bg-[oklch(10% 0.008 210)] rounded-md px-3 py-2 text-xs overflow-x-auto text-muted-foreground mb-2">
														{ex}
													</pre>
												))}
											</div>
										)}
										{structured.links && structured.links.length > 0 && (
											<div className="mt-3">
												<div className="text-[0.72rem] text-[var(--t3)] mb-1.5 font-semibold">
													LINKS
												</div>
												{structured.links.map((l, i) => (
													// biome-ignore lint/suspicious/noArrayIndexKey: links are append-only
													<div key={i}>
														<a
href={l}
target="_blank"
rel="noopener noreferrer" className="text-primary text-[0.8rem]">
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
								<div className="text-sm text-foreground leading-loose">
									{renderMarkdown(modalFact.fact)}
								</div>
							);
						})()}

						{/* Metadata footer */}
						<div className="border-t pt-3 grid grid-cols-[100px_1fr] gap-1 text-[0.72rem]">
							{[
								["ID", modalFact.id],
								["Workspace", modalFact.workspace_id],
								["Category", modalFact.category],
								["Themes", (modalFact.themes ?? []).join(", ") || "—"],
								["Created", ts(modalFact.created_at)],
							].map(([k, v]) => (
								<React.Fragment key={k}>
									<span className="text-[var(--t3)]">{k}</span>
									<span className="text-muted-foreground font-mono text-[0.69rem]">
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
