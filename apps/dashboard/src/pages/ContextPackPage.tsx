import { useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { usePersistedState } from "../hooks/usePersistedState";
import type { ContextPack, Workspace } from "../types";

export default function ContextPackPage() {
	const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
	const [wsId, setWsId] = usePersistedState("brainiak:cp:wsId", "");
	const [task, setTask] = usePersistedState("brainiak:cp:task", "");
	const [result, setResult] = useState<ContextPack | null>(null);
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState("");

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
			<div style={{ marginTop: 14 }}>
				<div className="sub-label">{title}</div>
				{items.length === 0 ? (
					<div style={{ color: "var(--t3)", fontSize: "0.8rem" }}>{empty}</div>
				) : (
					<ul style={{ paddingLeft: "1.1rem" }}>
						{items.map((it) => (
							<li
								key={it}
								style={{
									color: "var(--t2)",
									fontSize: "0.81rem",
									marginBottom: 3,
								}}
							>
								{it}
							</li>
						))}
					</ul>
				)}
			</div>
		);
	};

	return (
		<div className="page">
			<PageHead prefix="sys.05" title="Context Pack Explorer" />
			<div className="card">
				<div className="frow">
					<select
						className="field"
						style={{ width: "auto", minWidth: 160 }}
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
						className="field"
						style={{ flex: 1, minWidth: 200 }}
						placeholder="Describe your coding task…"
						value={task}
						onChange={(e) => setTask(e.target.value)}
						onKeyDown={(e) => e.key === "Enter" && prepare()}
					/>
					<button
						type="button"
						className="btn"
						onClick={prepare}
						disabled={loading}
					>
						{loading ? "Preparing…" : "Prepare Pack"}
					</button>
				</div>
				{error && (
					<div className="msg-err" style={{ marginTop: 8 }}>
						{error}
					</div>
				)}
			</div>

			{result && (
				<div className="card">
					<div
						style={{
							display: "flex",
							gap: 8,
							flexWrap: "wrap",
							marginBottom: 12,
							alignItems: "center",
						}}
					>
						<span
							style={{
								fontFamily: "'JetBrains Mono', monospace",
								fontSize: "0.72rem",
								color: "var(--t3)",
							}}
						>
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
						<div
							style={{
								marginBottom: 12,
								fontSize: "0.83rem",
								color: "var(--t2)",
							}}
						>
							<span style={{ color: "var(--t3)" }}>intent — </span>
							{result.intent}
						</div>
					)}
					<div>
						<div className="sub-label">Files ({result.files.length})</div>
						{result.files.length === 0 ? (
							<div style={{ color: "var(--t3)", fontSize: "0.8rem" }}>
								No files indexed. Run{" "}
								<code>brainiak index rebuild --workspace {wsId}</code> first.
							</div>
						) : (
							result.files.map((f, _i) => {
								const snips = result.snippets.filter((s) => s.file === f);
								return (
									<div key={f} className="card" style={{ marginBottom: 4 }}>
										<code style={{ fontSize: "0.8rem", color: "var(--blue)" }}>
											{f}
										</code>
										{snips.length === 0 && (
											<div
												style={{
													color: "var(--t3)",
													fontSize: "0.76rem",
													marginTop: 3,
												}}
											>
												no snippets extracted
											</div>
										)}
										{snips.map((s) => (
											<div
												key={`${s.file}-${s.reason}`}
												style={{ marginTop: 6 }}
											>
												<div
													style={{ color: "var(--t3)", fontSize: "0.73rem" }}
												>
													{s.reason}
												</div>
												<pre className="snippet">{s.content}</pre>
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
						<div style={{ marginTop: 14 }}>
							<div className="sub-label">
								Excluded ({result.excluded.length})
							</div>
							<ul style={{ paddingLeft: "1.1rem" }}>
								{result.excluded.map((ex) => (
									<li
										key={ex.path}
										style={{
											color: "var(--t3)",
											fontSize: "0.8rem",
											marginBottom: 3,
										}}
									>
										<code style={{ color: "var(--t2)" }}>{ex.path}</code> —{" "}
										{ex.reason}
									</li>
								))}
							</ul>
						</div>
					)}
				</div>
			)}
		</div>
	);
}
