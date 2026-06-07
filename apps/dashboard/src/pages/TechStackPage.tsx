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
				<div className="card" style={{ marginBottom: 16, borderColor: "oklch(55% 0.18 22)" }}>
					<span style={{ color: "oklch(70% 0.15 22)", fontSize: "0.82rem" }}>
						⚠️ {error}
					</span>
				</div>
			)}

			<div className="card" style={{ marginBottom: 16 }}>
				<div className="frow" style={{ justifyContent: "space-between" }}>
					<span style={{ fontSize: "0.82rem", color: "var(--t2)" }}>
						{stack ? "Stack loaded — refresh or detect to update" : "No stack detected yet"}
					</span>
					<div className="frow" style={{ gap: 8 }}>
						<button
							type="button"
							className="btn"
							onClick={runDetect}
							disabled={detecting || !current}
						>
							{detecting ? "⟳ Analyzing…" : "🔍 Detect Stack"}
						</button>
						{stack && (
							<button
								type="button"
								className="btn"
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
				<div style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}>
					Loading…
				</div>
			)}

			{/* ── Global Summary ── */}
			{stack && (
				<div className="card" style={{ marginBottom: 16 }}>
					<div className="card-title">Global Summary</div>
					<div className="frow" style={{ gap: 8, flexWrap: "wrap", marginBottom: 8 }}>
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
					<div style={{ fontSize: "0.72rem", color: "var(--t3)" }}>
						{stack.projects.length} project{stack.projects.length !== 1 ? "s" : ""} ·{" "}
						{allDeps.length} total dependencies
					</div>
				</div>
			)}

			{/* ── Project Panels ── */}
			{stack?.projects.length ? (
				<div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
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
				<div style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}>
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
		<div className="card" style={{ padding: 14 }}>
			<div
				style={{
					display: "flex",
					alignItems: "center",
					justifyContent: "space-between",
					cursor: "pointer",
				}}
				onClick={onToggle}
			>
				<div>
					<div style={{ fontWeight: 700, fontSize: "0.92rem" }}>{project.name}</div>
					<code style={{ fontSize: "0.68rem", color: "var(--t3)", display: "block", marginTop: 2 }}>
						{project.root_path}
					</code>
				</div>
				<div className="frow" style={{ gap: 6 }}>
					{project.language && <Bdg color="b">{project.language}</Bdg>}
					{project.framework && <Bdg color="g">{project.framework}</Bdg>}
						{project.build_tool && <Bdg color="p">{project.build_tool}</Bdg>}
					<span style={{ fontSize: "0.75rem", color: "var(--t3)", marginLeft: 4 }}>
						{expanded ? "▾" : "▸"}
					</span>
				</div>
			</div>

			{expanded && (
				<div style={{ marginTop: 12, borderTop: "1px solid var(--border)", paddingTop: 12 }}>
					{project.test_framework && (
						<div style={{ marginBottom: 8 }}>
							<span style={{ fontSize: "0.72rem", color: "var(--t3)" }}>Test:</span>{" "}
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
			<div style={{ fontSize: "0.72rem", color: "var(--t3)", padding: "4px 0" }}>
				No dependencies detected.
			</div>
		);
	}
	return (
		<table className="tbl" style={{ fontSize: "0.75rem" }}>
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
							<code style={{ fontSize: "0.68rem" }}>{d.source_file}</code>
						</td>
					</tr>
				))}
			</tbody>
		</table>
	);
}
