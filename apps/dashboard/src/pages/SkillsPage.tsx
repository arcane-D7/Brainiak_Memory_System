import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { WorkflowSkill } from "../types";

type BdgColor = "g" | "b" | "p" | "a" | "r" | "m" | "c" | "v";

const STATUS_COLOR: Record<string, BdgColor> = {
	candidate: "a",
	approved: "b",
	installed: "g",
	rejected: "r",
};

export default function SkillsPage() {
	const current = useDashboardStore((s) => s.currentWorkspace);

	const ws = current;
	const [skills, setSkills] = useState<WorkflowSkill[]>([]);
	const [statusFilter, setStatusFilter] = useState("");
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState("");
	const [expanded, setExpanded] = useState<Record<string, boolean>>({});

	// Auto-load skills on mount / when workspace changes
	useEffect(() => {
		if (ws) {
			setLoading(true);
			setError("");
			api.skills.list(ws, statusFilter || undefined)
				.then((res) => setSkills(res.skills ?? []))
				.catch((e: unknown) => setError(String(e)))
				.finally(() => setLoading(false));
		}
	}, [ws]);

	const load = useCallback(async () => {
		if (!ws) return;
		setLoading(true);
		setError("");
		try {
			const res = await api.skills.list(ws, statusFilter || undefined);
			setSkills(res.skills ?? []);
		} catch (e: unknown) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	}, [ws, statusFilter]);

	const toggle = (id: string) =>
		setExpanded((prev) => ({ ...prev, [id]: !prev[id] }));

	return (
		<div className="page">
			<PageHead prefix="sys.15" title="Workflow Skills" />
			<div className="card">
				<div className="frow">
					<select
						className="field"
						style={{ width: "auto", minWidth: 140 }}
						value={statusFilter}
						onChange={(e) => {
							setStatusFilter(e.target.value);
						}}
					>
						<option value="">All Statuses</option>
						<option value="candidate">Candidate</option>
						<option value="approved">Approved</option>
						<option value="installed">Installed</option>
						<option value="rejected">Rejected</option>
					</select>
					<button
						type="button"
						className="btn"
						onClick={load}
						disabled={loading}
					>
						{loading ? "⟳ Refreshing…" : "Refresh"}
					</button>
				</div>
			</div>
			{error && <div className="msg-err">{error}</div>}
			{skills.length > 0 ? (
				skills.map((s) => (
					<div
						key={s.id}
						className="card"
						style={{
							borderLeft: `3px solid ${STATUS_COLOR[s.status] ? "var(--accent)" : "var(--border)"}`,
						}}
					>
						<button
							type="button"
							style={{
								display: "flex",
								justifyContent: "space-between",
								alignItems: "center",
								cursor: "pointer",
								width: "100%",
								background: "none",
								border: "none",
								fontFamily: "inherit",
								fontSize: "inherit",
								color: "inherit",
								textAlign: "left",
								padding: 0,
							}}
							onClick={() => toggle(s.id)}
						>
							<div style={{ display: "flex", gap: 10, alignItems: "center" }}>
								<Bdg c={STATUS_COLOR[s.status] ?? "m"}>{s.status}</Bdg>
								<span style={{ fontWeight: 600, fontSize: "0.9rem" }}>
									{s.name}
								</span>
								<span style={{ color: "var(--t3)", fontSize: "0.72rem" }}>
									confidence {Math.round(s.confidence * 100)}%
								</span>
							</div>
							<span style={{ color: "var(--t3)", fontSize: "0.72rem" }}>
								{expanded[s.id] ? "▲" : "▼"}
							</span>
						</button>
						{expanded[s.id] && (
							<div
								style={{
									marginTop: 12,
									paddingTop: 12,
									borderTop: "1px solid var(--border)",
								}}
							>
								<p
									style={{
										color: "var(--t2)",
										fontSize: "0.83rem",
										marginBottom: 10,
									}}
								>
									{s.description}
								</p>
								{s.instructions && (
									<pre className="snippet">{s.instructions}</pre>
								)}
								{s.trigger_conditions.length > 0 && (
									<div style={{ marginTop: 10 }}>
										<div className="sub-label">Triggers</div>
										<div className="tag-row">
											{s.trigger_conditions.map((t) => (
												<Bdg key={t} c="b">
													{t}
												</Bdg>
											))}
										</div>
									</div>
								)}
								{s.recommended_tools.length > 0 && (
									<div style={{ marginTop: 10 }}>
										<div className="sub-label">Tools</div>
										<div className="tag-row">
											{s.recommended_tools.map((t) => (
												<code key={t}>{t}</code>
											))}
										</div>
									</div>
								)}
								<div
									style={{
										marginTop: 10,
										color: "var(--t3)",
										fontSize: "0.72rem",
									}}
								>
									updated: {s.updated_at?.slice(0, 16)}
								</div>
							</div>
						)}
					</div>
				))
			) : (
				<div
					style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}
				>
					No skills found.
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
