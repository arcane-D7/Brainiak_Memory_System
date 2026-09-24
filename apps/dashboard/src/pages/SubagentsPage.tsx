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
			className={`cursor-pointer border-0 bg-transparent px-[18px] py-1.5 font-inherit text-[0.78rem] font-semibold tracking-[0.05em] uppercase transition-colors${tab === id ? "text-foreground" : "text-[var(--t3)]"}`}
			style={{ borderBottom: `2px solid ${tab === id ? "var(--gold)" : "transparent"}` }}
		>
			{label}
		</button>
	);

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.04" title="Subagents" />
			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}

			{/* Tab bar */}
			<div className="flex border-b mb-4">
				<Tab id="brainiak" label="Brainiak Agents" />
				<Tab id="ide" label="IDE Agents" />
			</div>

			{tab === "brainiak" && (
				<>
					<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
						<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">New Subagent Profile</div>
						<div className="grid grid-cols-2 gap-[9px] mb-2.5" >
							<select
								className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
								value={form.profile}
								onChange={(e) => setForm({ ...form, profile: e.target.value })}
							>
								<option value="context-librarian">Context Librarian</option>
								<option value="safe-coder">Safe Coder</option>
							</select>
							<select
								className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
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
								className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
								placeholder="Workspace ID"
								value={form.workspace}
								onChange={(e) =>
									setForm({ ...form, workspace: e.target.value })
								}
							/>
							<label className="flex items-center gap-2 text-[0.82rem] text-[var(--t2)] cursor-pointer [&_input]:cursor-pointer [&_input]:size-3.5 [&_input]:accent-[var(--accent)]">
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
						<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={create}>
							Create
						</button>
					</div>
					{agents.length > 0 && (
						<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
											<code className="text-[0.74rem]">
												{a.id.slice(0, 8)}…
											</code>
										</td>
										<td>{a.profile}</td>
										<td>
											<Bdg color="b">{a.provider}</Bdg>
										</td>
										<td className="text-[var(--t3)]">{a.workspace}</td>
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
				<div className="flex gap-3.5 h-[600px]">
					{/* File list panel */}
					<div className="w-[280px] shrink-0 flex flex-col gap-2">
						<div className="flex flex-wrap items-center gap-2 gap-1.5" >
							<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1" placeholder="Filter files…"
value={ideFilter}
onChange={(e) => setIdeFilter(e.target.value)}
/>
							<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-2.5 py-1.5"
onClick={loadIdeFiles}
disabled={ideLoading} aria-label="Refresh IDE agent files"
							>
								{ideLoading ? "⟳" : "↻"}
							</button>
						</div>
						<div className="flex-1 overflow-y-auto flex flex-col gap-2.5">
							{Object.entries(byIde).map(([ide, files]) => (
								<div key={ide}>
									<div className="text-[0.66rem] font-bold tracking-[0.12em] uppercase text-[var(--t3)] mb-[5px] pl-1">
										<Bdg color={IDE_COLOR[ide] ?? "m"}>{ide}</Bdg>
										<span className="ml-1.5">{files.length} files</span>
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
											<div className="text-[0.78rem] text-foreground font-mono overflow-hidden text-ellipsis whitespace-nowrap">
												{f.name}
											</div>
											<div className="text-[0.66rem] text-[var(--t3)] mt-0.5">
												{(f.size / 1024).toFixed(1)} KB
											</div>
										</button>
									))}
								</div>
							))}
							{Object.keys(byIde).length === 0 && !ideLoading && (
								<div className="text-[var(--t3)] text-[0.81rem] px-1 py-3">
									No agent files found. Check that VS Code / Cursor is
									installed.
								</div>
							)}
							{ideLoading && (
								<div className="text-[var(--t3)] text-[0.81rem] px-1 py-3">
									Loading…
								</div>
							)}
						</div>
					</div>

					{/* File editor panel */}
					<div className="flex-1 flex flex-col gap-2 min-w-[0px]">
						{selectedFile ? (
							<>
								<div className="flex items-center justify-between flex-wrap gap-2">
									<code className="text-[0.72rem] text-muted-foreground break-all">
										{selectedFile.path}
									</code>
									<div className="flex flex-wrap items-center gap-2 gap-1.5" >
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
											className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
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
spellCheck={false} className="flex-1 w-full resize-none bg-[oklch(10% 0.007 210)] border rounded-md text-foreground font-mono text-[0.78rem] leading-relaxed px-3.5 py-3 outline-none"/>
							</>
						) : (
							<div className="flex items-center justify-center h-full text-[var(--t3)] text-[0.83rem]">
								Select a file to view or edit
							</div>
						)}
					</div>
				</div>
			)}
		</div>
	);
}
