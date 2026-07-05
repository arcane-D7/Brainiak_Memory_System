import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import type { IdeAgentFile, SubagentProfile } from "../types";

type BdgColor = "g" | "b" | "p" | "a" | "r" | "m" | "c" | "v";

export default function SubagentsPage() {
	const [tab, setTab] = useState<"brainiak" | "ide">("brainiak");
	// -- Brainiak agents --
	const [agents, setAgents] = useState<SubagentProfile[]>([]);
	const [error, setError] = useState("");
	const [form, setForm] = useState({
		profile: "context-librarian",
		provider: "copilot",
		workspace: "",
		install: false,
	});
	// -- IDE agents --
	const [ideFiles, setIdeFiles] = useState<IdeAgentFile[]>([]);
	const [ideLoading, setIdeLoading] = useState(false);
	const [ideFilter, setIdeFilter] = useState("");
	const [selectedFile, setSelectedFile] = useState<{
		path: string;
		content: string;
	} | null>(null);
	const [fileContent, setFileContent] = useState("");
	const [fileSaving, setFileSaving] = useState(false);
	const [fileSaveMsg, setFileSaveMsg] = useState("");

	const loadAgents = useCallback(() => {
		api.subagents
			.list()
			.then(setAgents)
			.catch((e) => setError(String(e)));
	}, []);

	const loadIdeFiles = useCallback(() => {
		setIdeLoading(true);
		api.subagents
			.ideFiles()
			.then((d) => setIdeFiles(d.files ?? []))
			.catch((e) => setError(String(e)))
			.finally(() => setIdeLoading(false));
	}, []);

	useEffect(() => {
		loadAgents();
	}, [loadAgents]);

	const create = async () => {
		try {
			await api.subagents.create(form);
			setForm({
				profile: "context-librarian",
				provider: "copilot",
				workspace: "",
				install: false,
			});
			loadAgents();
		} catch (e) {
			setError(String(e));
		}
	};

	const openFile = async (path: string) => {
		try {
			const r = await api.subagents.readFile(path);
			setSelectedFile(r);
			setFileContent(r.content);
			setFileSaveMsg("");
		} catch (e) {
			setError(String(e));
		}
	};

	const saveFile = async () => {
		if (!selectedFile) return;
		setFileSaving(true);
		try {
			await api.subagents.writeFile(selectedFile.path, fileContent);
			setFileSaveMsg("Saved ✓");
			setTimeout(() => setFileSaveMsg(""), 2500);
		} catch (e) {
			setFileSaveMsg(`Error: ${e}`);
		} finally {
			setFileSaving(false);
		}
	};

	// Group IDE files by ide field
	const byIde: Record<string, IdeAgentFile[]> = {};
	for (const f of ideFiles) {
		if (
			ideFilter &&
			!f.name.toLowerCase().includes(ideFilter.toLowerCase()) &&
			!f.ide.toLowerCase().includes(ideFilter.toLowerCase())
		)
			continue;
		const list = byIde[f.ide] ?? [];
		byIde[f.ide] = list;
		list.push(f);
	}

	const IDE_COLOR: Record<string, BdgColor> = {
		"vscode-insiders": "b",
		vscode: "g",
		cursor: "p",
		windsurf: "a",
		local: "m",
	};

	const Tab = ({ id, label }: { id: "brainiak" | "ide"; label: string }) => (
		<button
			type="button"
			onClick={() => {
				setTab(id);
				if (id === "ide" && ideFiles.length === 0) loadIdeFiles();
			}}
			style={{
				padding: "6px 18px",
				background: "transparent",
				border: "none",
				borderBottom: `2px solid ${tab === id ? "var(--gold)" : "transparent"}`,
				color: tab === id ? "var(--t1)" : "var(--t3)",
				cursor: "pointer",
				fontSize: "0.78rem",
				fontWeight: 600,
				letterSpacing: "0.05em",
				textTransform: "uppercase",
				fontFamily: "inherit",
				transition: "color 0.15s",
			}}
		>
			{label}
		</button>
	);

	return (
		<div className="page">
			<PageHead prefix="sys.04" title="Subagents" />
			{error && <div className="msg-err">{error}</div>}

			{/* Tab bar */}
			<div
				style={{
					display: "flex",
					borderBottom: "1px solid var(--border)",
					marginBottom: 16,
				}}
			>
				<Tab id="brainiak" label="Brainiak Agents" />
				<Tab id="ide" label="IDE Agents" />
			</div>

			{tab === "brainiak" && (
				<>
					<div className="card">
						<div className="card-title">New Subagent Profile</div>
						<div className="fg2" style={{ marginBottom: 10 }}>
							<select
								className="field"
								value={form.profile}
								onChange={(e) => setForm({ ...form, profile: e.target.value })}
							>
								<option value="context-librarian">Context Librarian</option>
								<option value="safe-coder">Safe Coder</option>
							</select>
							<select
								className="field"
								value={form.provider}
								onChange={(e) => setForm({ ...form, provider: e.target.value })}
							>
								{[
									"copilot",
									"claude-code",
									"cursor",
									"cline",
									"opencode",
									"codex-cli",
								].map((p) => (
									<option key={p} value={p}>
										{p}
									</option>
								))}
							</select>
							<input
								className="field"
								placeholder="Workspace ID"
								value={form.workspace}
								onChange={(e) =>
									setForm({ ...form, workspace: e.target.value })
								}
							/>
							<label className="check-row">
								<input
									type="checkbox"
									checked={form.install}
									onChange={(e) =>
										setForm({ ...form, install: e.target.checked })
									}
								/>
								Install config files now
							</label>
						</div>
						<button type="button" className="btn" onClick={create}>
							Create
						</button>
					</div>
					{agents.length > 0 && (
						<table className="tbl">
							<thead>
								<tr>
									<th scope="col">ID</th>
									<th scope="col">Profile</th>
									<th scope="col">Provider</th>
									<th scope="col">Workspace</th>
									<th scope="col">Kind</th>
								</tr>
							</thead>
							<tbody>
								{agents.map((a) => (
									<tr key={a.id}>
										<td>
											<code style={{ fontSize: "0.74rem" }}>
												{a.id.slice(0, 8)}…
											</code>
										</td>
										<td>{a.profile}</td>
										<td>
											<Bdg color="b">{a.provider}</Bdg>
										</td>
										<td style={{ color: "var(--t3)" }}>{a.workspace}</td>
										<td>
											<Bdg color="p">{String(a.provider_kind ?? "")}</Bdg>
										</td>
									</tr>
								))}
							</tbody>
						</table>
					)}
				</>
			)}

			{tab === "ide" && (
				<div style={{ display: "flex", gap: 14, height: 600 }}>
					{/* File list panel */}
					<div
						style={{
							width: 280,
							flexShrink: 0,
							display: "flex",
							flexDirection: "column",
							gap: 8,
						}}
					>
						<div className="frow" style={{ gap: 6 }}>
							<input
								className="field"
								style={{ flex: 1 }}
								placeholder="Filter files…"
								value={ideFilter}
								onChange={(e) => setIdeFilter(e.target.value)}
							/>
							<button
								type="button"
								className="btn-ghost"
								onClick={loadIdeFiles}
								disabled={ideLoading}
								style={{ padding: "6px 10px" }}
								aria-label="Refresh IDE agent files"
							>
								{ideLoading ? "⟳" : "↻"}
							</button>
						</div>
						<div
							style={{
								flex: 1,
								overflowY: "auto",
								display: "flex",
								flexDirection: "column",
								gap: 10,
							}}
						>
							{Object.entries(byIde).map(([ide, files]) => (
								<div key={ide}>
									<div
										style={{
											fontSize: "0.66rem",
											fontWeight: 700,
											letterSpacing: "0.12em",
											textTransform: "uppercase",
											color: "var(--t3)",
											marginBottom: 5,
											paddingLeft: 4,
										}}
									>
										<Bdg color={IDE_COLOR[ide] ?? "m"}>{ide}</Bdg>
										<span style={{ marginLeft: 6 }}>{files.length} files</span>
									</div>
									{files.map((f) => (
										<button
											key={f.path}
											type="button"
											onClick={() => openFile(f.path)}
											style={{
												padding: "7px 10px",
												borderRadius: 5,
												cursor: "pointer",
												background:
													selectedFile?.path === f.path
														? "oklch(20% 0.01 210)"
														: "transparent",
												border: `1px solid ${selectedFile?.path === f.path ? "var(--accent-dim)" : "transparent"}`,
												transition: "background 0.12s, border-color 0.12s",
												textAlign: "left",
												width: "100%",
												fontFamily: "inherit",
												fontSize: "inherit",
												color: "inherit",
											}}
											onMouseEnter={(e) => {
												if (selectedFile?.path !== f.path)
													(e.currentTarget as HTMLElement).style.background =
														"var(--surface-hi)";
											}}
											onMouseLeave={(e) => {
												if (selectedFile?.path !== f.path)
													(e.currentTarget as HTMLElement).style.background =
														"transparent";
											}}
										>
											<div
												style={{
													fontSize: "0.78rem",
													color: "var(--t1)",
													fontFamily: "'JetBrains Mono', monospace",
													overflow: "hidden",
													textOverflow: "ellipsis",
													whiteSpace: "nowrap",
												}}
											>
												{f.name}
											</div>
											<div
												style={{
													fontSize: "0.66rem",
													color: "var(--t3)",
													marginTop: 2,
												}}
											>
												{(f.size / 1024).toFixed(1)} KB
											</div>
										</button>
									))}
								</div>
							))}
							{Object.keys(byIde).length === 0 && !ideLoading && (
								<div
									style={{
										color: "var(--t3)",
										fontSize: "0.81rem",
										padding: "12px 4px",
									}}
								>
									No agent files found. Check that VS Code / Cursor is
									installed.
								</div>
							)}
							{ideLoading && (
								<div
									style={{
										color: "var(--t3)",
										fontSize: "0.81rem",
										padding: "12px 4px",
									}}
								>
									Loading…
								</div>
							)}
						</div>
					</div>

					{/* File editor panel */}
					<div
						style={{
							flex: 1,
							display: "flex",
							flexDirection: "column",
							gap: 8,
							minWidth: 0,
						}}
					>
						{selectedFile ? (
							<>
								<div
									style={{
										display: "flex",
										alignItems: "center",
										justifyContent: "space-between",
										flexWrap: "wrap",
										gap: 8,
									}}
								>
									<code
										style={{
											fontSize: "0.72rem",
											color: "var(--t2)",
											wordBreak: "break-all",
										}}
									>
										{selectedFile.path}
									</code>
									<div className="frow" style={{ gap: 6 }}>
										{fileSaveMsg && (
											<span
												style={{
													fontSize: "0.75rem",
													color: fileSaveMsg.startsWith("Error")
														? "var(--danger)"
														: "var(--accent)",
												}}
											>
												{fileSaveMsg}
											</span>
										)}
										<button
											type="button"
											className="btn"
											onClick={saveFile}
											disabled={fileSaving}
										>
											{fileSaving ? "Saving…" : "Save"}
										</button>
									</div>
								</div>
								<textarea
									value={fileContent}
									onChange={(e) => setFileContent(e.target.value)}
									spellCheck={false}
									style={{
										flex: 1,
										width: "100%",
										resize: "none",
										background: "oklch(10% 0.007 210)",
										border: "1px solid var(--border)",
										borderRadius: 6,
										color: "var(--t1)",
										fontFamily: "'JetBrains Mono', monospace",
										fontSize: "0.78rem",
										lineHeight: 1.7,
										padding: "12px 14px",
										outline: "none",
									}}
								/>
							</>
						) : (
							<div
								style={{
									display: "flex",
									alignItems: "center",
									justifyContent: "center",
									height: "100%",
									color: "var(--t3)",
									fontSize: "0.83rem",
								}}
							>
								Select a file to view or edit
							</div>
						)}
					</div>
				</div>
			)}
		</div>
	);
}
