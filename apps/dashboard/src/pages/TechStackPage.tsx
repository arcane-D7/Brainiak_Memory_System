import React, { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { TechStackWorkspace, TechStackProject, TechStackDependency } from "../types";

export default function TechStackPage() {
	const current = useDashboardStore((s) => s.currentWorkspace);
	const [stack, setStack] = useState<TechStackWorkspace | null>(null);
	const [loading, setLoading] = useState(false);
	const [detecting, setDetecting] = useState(false);
	const [saving, setSaving] = useState(false);
	const [error, setError] = useState("");
	const [expanded, setExpanded] = useState<Set<string>>(new Set());

	const fetchStack = useCallback(async () => {
		if (!current) return;
		setLoading(true);
		setError("");
		try {
			const r = await api.techstack.get(current);
			setStack({
				workspace_id: r.workspace_id,
				updated_at: new Date().toISOString(),
				projects: r.projects,
				global: r.global,
			});
		} catch {
			setStack(null);
		} finally {
			setLoading(false);
		}
	}, [current]);

	const runDetect = async () => {
		if (!current) return;
		setDetecting(true);
		setError("");
		try {
			const r = await api.techstack.detect(current);
			setStack({
				workspace_id: r.workspace_id,
				updated_at: new Date().toISOString(),
				projects: r.projects,
				global: r.global,
			});
		} catch (e) {
			setError(String(e));
		} finally {
			setDetecting(false);
		}
	};

	const runSave = async () => {
		if (!current) return;
		setSaving(true);
		setError("");
		try {
			await api.techstack.save(current);
		} catch (e) {
			setError(String(e));
		} finally {
			setSaving(false);
		}
	};

	const toggleProject = (name: string) => {
		setExpanded((prev) => {
			const next = new Set(prev);
			if (next.has(name)) next.delete(name);
			else next.add(name);
			return next;
		});
	};

	useEffect(() => {
		fetchStack();
	}, [fetchStack]);

	// Summary badges for global stack
	const languages = stack?.global?.languages ?? [];
	const buildTools = stack?.global?.build_tools ?? [];
	const frameworks = stack?.global?.frameworks ?? [];
	const allDeps = stack?.global?.all_dependencies ?? [];

	return (
		<div>
			<PageHead prefix="INTELLIGENCE" title="Tech Stack" />

			{error && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-4 border-[oklch(55% 0.18 22)]" >
					<span className="text-[oklch(70% 0.15 22)] text-[0.82rem]">
						⚠️ {error}
					</span>
				</div>
			)}

			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-4" >
				<div className="flex flex-wrap items-center gap-2 justify-between" >
					<span className="text-[0.82rem] text-muted-foreground">
						{stack ? "Stack loaded — refresh or detect to update" : "No stack detected yet"}
					</span>
					<div className="flex flex-wrap items-center gap-2 gap-2" >
						<button
							type="button"
							className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
							onClick={runDetect}
							disabled={detecting || !current}
						>
							{detecting ? "⟳ Analyzing…" : "🔍 Detect Stack"}
						</button>
						{stack && (
							<button
								type="button"
								className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
								onClick={runSave}
								disabled={saving}
							>
								{saving ? "⟳ Saving…" : "💾 Save Stack"}
							</button>
						)}
					</div>
				</div>
			</div>

			{loading && (
				<div className="text-[var(--t3)] text-[0.82rem] px-0 py-5">
					Loading…
				</div>
			)}

			{/* ── Global Summary ── */}
			{stack && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-4" >
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Global Summary</div>
					<div className="flex flex-wrap items-center gap-2 gap-2 flex-wrap mb-2" >
						{languages.map((l) => (
							<Bdg key={l} color="b">{l}</Bdg>
						))}
						{frameworks.map((f) => (
							<Bdg key={f} color="g">{f}</Bdg>
						))}
						{buildTools.map((b) => (
							<Bdg key={b} color="p">{b}</Bdg>
						))}
					</div>
					<div className="text-[0.72rem] text-[var(--t3)]">
						{stack.projects.length} project{stack.projects.length !== 1 ? "s" : ""} ·{" "}
						{allDeps.length} total dependencies
					</div>
				</div>
			)}

			{/* ── Project Panels ── */}
			{stack?.projects.length ? (
				<div className="flex flex-col gap-3">
					{stack.projects.map((p) => (
						<ProjectPanel
							key={p.name}
							project={p}
							expanded={expanded.has(p.name)}
							onToggle={() => toggleProject(p.name)}
						/>
					))}
				</div>
			) : stack && !loading ? (
				<div className="text-[var(--t3)] text-[0.82rem] px-0 py-5">
					No projects found in this workspace.
				</div>
			) : null}
		</div>
	);
}

function ProjectPanel({
	project,
	expanded,
	onToggle,
}: {
	project: TechStackProject;
	expanded: boolean;
	onToggle: () => void;
}) {
	return (
		<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] p-3.5" >
			<div onClick={onToggle} className="flex items-center justify-between cursor-pointer">
				<div>
					<div className="font-bold text-[0.92rem]">{project.name}</div>
					<code className="text-[0.68rem] text-[var(--t3)] block mt-0.5">
						{project.root_path}
					</code>
				</div>
				<div className="flex flex-wrap items-center gap-2 gap-1.5" >
					{project.language && <Bdg color="b">{project.language}</Bdg>}
					{project.framework && <Bdg color="g">{project.framework}</Bdg>}
						{project.build_tool && <Bdg color="p">{project.build_tool}</Bdg>}
					<span className="text-xs text-[var(--t3)] ml-1">
						{expanded ? "▾" : "▸"}
					</span>
				</div>
			</div>

			{expanded && (
				<div className="mt-3 border-t pt-3">
					{project.test_framework && (
						<div className="mb-2">
							<span className="text-[0.72rem] text-[var(--t3)]">Test:</span>{" "}
							<Bdg color="p">{project.test_framework}</Bdg>
						</div>
					)}
					<DependencyTable deps={project.dependencies} />
				</div>
			)}
		</div>
	);
}

function DependencyTable({ deps }: { deps: TechStackDependency[] }) {
	if (!deps.length) {
		return (
			<div className="text-[0.72rem] text-[var(--t3)] px-0 py-1">
				No dependencies detected.
			</div>
		);
	}
	return (
		<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0 text-xs" >
			<thead>
				<tr>
					<th>Name</th>
					<th>Version</th>
					<th>Source</th>
				</tr>
			</thead>
			<tbody>
				{deps.map((d) => (
					<tr key={d.name}>
						<td>{d.name}</td>
						<td><code>{d.version}</code></td>
						<td>
							<code className="text-[0.68rem]">{d.source_file}</code>
						</td>
					</tr>
				))}
			</tbody>
		</table>
	);
}
