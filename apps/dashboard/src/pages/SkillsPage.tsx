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
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.15" title="Workflow Skills" />
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="flex flex-wrap items-center gap-2">
					<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[140px]" value={statusFilter}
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
						className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
						onClick={load}
						disabled={loading}
					>
						{loading ? "⟳ Refreshing…" : "Refresh"}
					</button>
				</div>
			</div>
			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}
			{skills.length > 0 ? (
				skills.map((s) => (
					<div
						key={s.id}
						className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]"
						style={{
							borderLeft: `3px solid ${STATUS_COLOR[s.status] ? "var(--accent)" : "var(--border)"}`,
						}}
					>
						<button
type="button" onClick={() => toggle(s.id)} className="flex justify-between items-center cursor-pointer w-full bg-transparent border-0 font-inherit text-inherit text-left p-0">
							<div className="flex gap-2.5 items-center">
								<Bdg c={STATUS_COLOR[s.status] ?? "m"}>{s.status}</Bdg>
								<span className="font-semibold text-[0.9rem]">
									{s.name}
								</span>
								<span className="text-[var(--t3)] text-[0.72rem]">
									confidence {Math.round(s.confidence * 100)}%
								</span>
							</div>
							<span className="text-[var(--t3)] text-[0.72rem]">
								{expanded[s.id] ? "▲" : "▼"}
							</span>
						</button>
						{expanded[s.id] && (
							<div className="mt-3 pt-3 border-t">
								<p className="text-muted-foreground text-[0.83rem] mb-2.5">
									{s.description}
								</p>
								{s.instructions && (
									<pre className="mt-[7px] px-3 py-2.5 rounded-[5px] border border-border bg-background font-mono text-[0.74rem] leading-[1.6] text-[var(--t2)] whitespace-pre-wrap [overflow-wrap:break-word]">{s.instructions}</pre>
								)}
								{s.trigger_conditions.length > 0 && (
									<div className="mt-2.5">
										<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Triggers</div>
										<div className="mt-1.5 flex flex-wrap gap-[5px]">
											{s.trigger_conditions.map((t) => (
												<Bdg key={t} c="b">
													{t}
												</Bdg>
											))}
										</div>
									</div>
								)}
								{s.recommended_tools.length > 0 && (
									<div className="mt-2.5">
										<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Tools</div>
										<div className="mt-1.5 flex flex-wrap gap-[5px]">
											{s.recommended_tools.map((t) => (
												<code key={t}>{t}</code>
											))}
										</div>
									</div>
								)}
								<div className="mt-2.5 text-[var(--t3)] text-[0.72rem]">
									updated: {s.updated_at?.slice(0, 16)}
								</div>
							</div>
						)}
					</div>
				))
			) : (
				<div className="text-[var(--t3)] text-[0.82rem] px-0 py-5">
					No skills found.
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
