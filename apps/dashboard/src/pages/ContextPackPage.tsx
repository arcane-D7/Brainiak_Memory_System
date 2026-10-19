import { useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { usePersistedState } from "../hooks/usePersistedState";
import { useWorkspaceSelector } from "../hooks/useWorkspaceSelector";
import type { ContextPack, PIIScanResult } from "../types";

export default function ContextPackPage() {
	const { workspaces, wsId, setWsId } =
		useWorkspaceSelector("brainiak:cp:wsId");
	const [task, setTask] = usePersistedState("brainiak:cp:task", "");
	const [result, setResult] = useState<ContextPack | null>(null);
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState("");

	const prepare = async () => {
		if (!wsId || !task.trim()) {
			setError("Select a workspace and enter a task.");
			return;
		}
		setLoading(true);
		setError("");
		setResult(null);
		try {
			setResult((await api.context.prepare(wsId, task)) as ContextPack);
		} catch (e) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	};

	const Sect = ({
		title,
		items,
		empty,
	}: {
		title: string;
		items: string[];
		empty?: string;
	}) => {
		if (items.length === 0 && !empty) return null;
		return (
			<div className="mt-3.5">
				<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">
					{title}
				</div>
				{items.length === 0 ? (
					<div className="text-[var(--t3)] text-[0.8rem]">{empty}</div>
				) : (
					<ul className="pl-[1.1rempx]">
						{items.map((it) => (
							<li
								key={it}
								className="text-muted-foreground text-[0.81rem] mb-[3px]"
							>
								{it}
							</li>
						))}
					</ul>
				)}
			</div>
		);
	};

	const [piiOverrides, setPiiOverrides] = useState<string[]>([]);
	const [overrideBusy, setOverrideBusy] = useState(false);

	// UX-2801: load persisted PII overrides so the table can mark matches
	// that the user already approved ("overridden" state).
	useEffect(() => {
		if (!result?.pii_scan_results?.length || !wsId) return;
		api.context
			.listPiiOverrides(wsId)
			.then((resp) => {
				setPiiOverrides(
					resp.overrides.map((o) => `${o.file}:${o.line}:${o.pii_type}`),
				);
			})
			.catch(() => setPiiOverrides([]));
	}, [result, wsId]);

	const overrideRedaction = async (pii: PIIScanResult) => {
		if (!wsId || overrideBusy) return;
		setOverrideBusy(true);
		try {
			await api.context.piiOverride({
				workspace: wsId,
				file: pii.file,
				line: pii.line,
				pii_type: pii.kind,
			});
			setPiiOverrides((prev) => [
				...prev,
				`${pii.file}:${pii.line}:${pii.kind}`,
			]);
			// UX-2801 acceptance: show success feedback + re-scan so the
			// next pack respects the override.
			prepare();
		} catch (e) {
			setError(`PII override failed: ${String(e)}`);
		} finally {
			setOverrideBusy(false);
		}
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.05" title="Context Pack Explorer" />
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="flex flex-wrap items-center gap-2">
					<select
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[160px]"
						value={wsId}
						onChange={(e) => setWsId(e.target.value)}
					>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>
								{w.name || w.id}
							</option>
						))}
					</select>
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1 min-w-[200px]"
						placeholder="Describe your coding task…"
						value={task}
						onChange={(e) => setTask(e.target.value)}
						onKeyDown={(e) => e.key === "Enter" && prepare()}
					/>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
						onClick={prepare}
						disabled={loading}
					>
						{loading ? "Preparing…" : "Prepare Pack"}
					</button>
				</div>
				{error && (
					<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mt-2">
						{error}
					</div>
				)}
			</div>

			{result && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
					<div className="flex gap-2 flex-wrap mb-3 items-center">
						<span className="font-mono text-[0.72rem] text-[var(--t3)]">
							id:{result.id.slice(0, 8)}
						</span>
						<Bdg color="b">~{result.estimated_tokens} tokens</Bdg>
						<Bdg color="p">
							confidence{" "}
							{typeof result.confidence === "number"
								? (result.confidence * 100).toFixed(0)
								: "?"}
							%
						</Bdg>
						{result.redacted && <Bdg color="r">redacted</Bdg>}
					</div>
					{result.intent && (
						<div className="mb-3 text-[0.83rem] text-muted-foreground">
							<span className="text-[var(--t3)]">intent — </span>
							{result.intent}
						</div>
					)}
					<div>
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">
							Files ({result.files.length})
						</div>
						{result.files.length === 0 ? (
							<div className="text-[var(--t3)] text-[0.8rem]">
								No files indexed. Run{" "}
								<code>brainiak index rebuild --workspace {wsId}</code> first.
							</div>
						) : (
							result.files.map((f, _i) => {
								const snips = result.snippets.filter((s) => s.file === f);
								return (
									<div
										key={f}
										className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-1"
									>
										<code className="text-[0.8rem] text-[var(--blue)]">
											{f}
										</code>
										{snips.length === 0 && (
											<div className="text-[var(--t3)] text-[0.76rem] mt-[3px]">
												no snippets extracted
											</div>
										)}
										{snips.map((s) => (
											<div key={`${s.file}-${s.reason}`} className="mt-1.5">
												<div className="text-[var(--t3)] text-[0.73rem]">
													{s.reason}
												</div>
												<pre className="mt-[7px] px-3 py-2.5 rounded-[5px] border border-border bg-background font-mono text-[0.74rem] leading-[1.6] text-[var(--t2)] whitespace-pre-wrap [overflow-wrap:break-word]">
													{s.content}
												</pre>
											</div>
										))}
									</div>
								);
							})
						)}
					</div>
					<Sect
						title="Tests to run"
						items={result.tests_to_run}
						empty="none identified"
					/>
					<Sect
						title="Prior decisions"
						items={result.prior_decisions}
						empty="none recorded"
					/>
					<Sect title="Risks" items={result.risks} empty="none identified" />
					<Sect title="Themes" items={result.themes} />
					<Sect title="Policy notes" items={result.policy_notes} />
					<Sect
						title="Provider constraints"
						items={result.provider_constraints}
					/>
					{result.excluded.length > 0 && (
						<div className="mt-3.5">
							<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">
								Excluded ({result.excluded.length})
							</div>
							<ul className="pl-[1.1rempx]">
								{result.excluded.map((ex) => (
									<li
										key={ex.path}
										className="text-[var(--t3)] text-[0.8rem] mb-[3px]"
									>
										<code className="text-muted-foreground">{ex.path}</code> —{" "}
										{ex.reason}
									</li>
								))}
							</ul>
						</div>
					)}

					{/* RAI-2502 – PII Scan Results */}
					{result.pii_scan_results && result.pii_scan_results.length > 0 && (
						<details className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-[1rem]">
							<summary className="cursor-pointer font-semibold">
								🔒 PII Scan Results ({result.pii_scan_results.length} items
								found)
							</summary>
							<div className="mt-[0.5rem]">
								<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
									<thead>
										<tr>
											<th scope="col">Type</th>
											<th scope="col">File</th>
											<th scope="col">Position</th>
											<th scope="col">Action</th>
										</tr>
									</thead>
									<tbody>
										{result.pii_scan_results.map((pii, i) => (
											<tr key={i}>
												<td>
													<span
														className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap bdg-${pii.severity === "high" ? "r" : "y"}`}
													>
														{pii.kind}
													</span>
												</td>
												<td className="font-mono text-[0.8rem]">{pii.file}</td>
												<td>
													L{pii.line}:{pii.col}
												</td>
												<td>
													{/* UX-2801 — redaction override action, wired to
													    POST /api/v1/context/pii-override */}
													{piiOverrides.includes(
														`${pii.file}:${pii.line}:${pii.kind}`,
													) ? (
														<span className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] bdg-ok">
															✓ Overridden
														</span>
													) : (
														<button
															type="button"
															className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] bdg-y"
															disabled={overrideBusy}
															onClick={() => overrideRedaction(pii)}
														>
															{overrideBusy ? "…" : "Override redaction"}
														</button>
													)}
												</td>
											</tr>
										))}
									</tbody>
								</table>
							</div>
						</details>
					)}

					{/* RAI-2504 — Budget Breakdown */}
					{result && (
						<details className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-[1rem]">
							<summary className="cursor-pointer font-semibold">
								📊 Budget Breakdown
							</summary>
							<div className="mt-[0.5rem] grid grid-cols-2 gap-[1rem]">
								<div>
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">
										Total Candidates
									</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
										{result.total_candidates || 0}
									</div>
								</div>
								<div>
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">
										Files Included
									</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
										{result.files?.length || 0}
									</div>
								</div>
								<div>
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">
										Tokens Used
									</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
										{result.total_tokens || 0}
									</div>
								</div>
								<div>
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">
										Tokens Dropped
									</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)] text-destructive">
										{result.tokens_dropped || 0}
									</div>
								</div>
								<div>
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">
										Effective Budget
									</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
										{result.effective_budget || 12000}
									</div>
								</div>
								<div>
									<div className="mb-2 text-[0.67rem] uppercase tracking-[0.1em] text-[var(--t3)]">
										Policy Reserve
									</div>
									<div className="flex items-center gap-1 text-[0.95rem] font-semibold text-[var(--t1)]">
										500
									</div>
								</div>
							</div>
						</details>
					)}
				</div>
			)}
		</div>
	);
}
