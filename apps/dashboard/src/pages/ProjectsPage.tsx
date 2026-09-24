import { useCallback, useRef, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { useFocusTrap } from "../hooks/useFocusTrap";
import { useDashboardStore } from "../stores/useDashboardStore";
import type { Project } from "../types";

export default function ProjectsPage() {
	const current = useDashboardStore((s) => s.currentWorkspace);
	const projects = useDashboardStore((s) => s.projects);
	const [discovering, setDiscovering] = useState(false);
	const [candidates, setCandidates] = useState<Project[]>([]);
	const [showModal, setShowModal] = useState(false);
	const [selected, setSelected] = useState<Set<string>>(new Set());
	const [confirming, setConfirming] = useState(false);
	const [error, setError] = useState("");
	const discoverRef = useRef<HTMLDivElement>(null);
	useFocusTrap(discoverRef, showModal);

	const refreshProjects = useCallback(() => {
		api.workspaces
			.list()
			.then((ws) => {
				useDashboardStore.getState().setWorkspaces(ws);
			})
			.catch(() => {});
	}, []);

	const runDiscover = async () => {
		if (!current) return;
		setDiscovering(true);
		setError("");
		try {
			const r = await api.projects.discover(current);
			const cands = r.candidates ?? [];
			setCandidates(cands);
			if (cands.length === 0) {
				setError("No new project candidates found in workspace roots.");
			} else {
				setSelected(new Set()); // reset selection
				setShowModal(true);
			}
		} catch (e) {
			setError(String(e));
		} finally {
			setDiscovering(false);
		}
	};

	const toggleCandidate = (id: string) => {
		setSelected((prev) => {
			const next = new Set(prev);
			if (next.has(id)) next.delete(id);
			else next.add(id);
			return next;
		});
	};

	const toggleAll = () => {
		if (selected.size === candidates.length) {
			setSelected(new Set());
		} else {
			setSelected(new Set(candidates.map((c) => c.id)));
		}
	};

	const confirmSelection = async () => {
		if (!current || selected.size === 0) return;
		setConfirming(true);
		setError("");
		try {
			const ids = Array.from(selected);
			await api.projects.confirm(current, ids);
			setShowModal(false);
			setCandidates([]);
			refreshProjects();
		} catch (e) {
			setError(String(e));
		} finally {
			setConfirming(false);
		}
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.12" title="Projects" />
			{error && (
				<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-3" >
					{error}
				</div>
			)}

			{!current && (
				<div className="text-[var(--t3)] text-[0.82rem] px-0 py-5">
					Select a workspace in the sidebar to view projects.
				</div>
			)}

			{current && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-4" >
					<div className="flex flex-wrap items-center gap-2 justify-between" >
						<span className="text-[0.82rem] text-muted-foreground">
							{projects.length} project{projects.length !== 1 ? "s" : ""}{" "}
							registered
						</span>
						<button
							type="button"
							className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
							onClick={runDiscover}
							disabled={discovering}
						>
							{discovering ? "⟳ Scanning…" : "🔍 Discover Projects"}
						</button>
					</div>
				</div>
			)}

			{current && projects.length > 0 ? (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">
						Projects in {current} ({projects.length})
					</div>
					<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
						<thead>
							<tr>
								<th>ID</th>
								<th>Name</th>
								<th>Root</th>
								<th>Role</th>
							</tr>
						</thead>
						<tbody>
							{projects.map((p) => (
								<tr key={p.id}>
									<td>
										<code>{p.id}</code>
									</td>
									<td>{p.name}</td>
									<td>
										<code className="text-[0.72rem]">{p.root_path}</code>
									</td>
									<td>
										<Bdg color="m">{p.role}</Bdg>
									</td>
								</tr>
							))}
						</tbody>
					</table>
				</div>
			) : current ? (
				<div className="text-[var(--t3)] text-[0.82rem] px-0 py-5">
					No projects found for workspace {current}. Click "Discover Projects"
					to scan.
				</div>
			) : null}

			{/* ── Discovery Modal ── */}
			{showModal && (
				<div
					ref={discoverRef}
					role="dialog"
					aria-modal="true"
					aria-label="Discover projects"
					className="fixed inset-0 z-[10000] flex items-center justify-center bg-[oklch(0%_0_0_/_0.65)] backdrop-blur-[6px] [animation:fadein_0.15s_ease-out]"
					onKeyDown={(e) => { if (e.key === "Escape") setShowModal(false); }}
				>
					<div className="flex max-h-[80vh] w-[560px] flex-col rounded-xl border border-[var(--border-hi)] bg-[oklch(14%_0.009_210)] shadow-[0_16px_60px_oklch(0%_0_0_/_0.7)]">
						{/* Header */}
						<div className="px-[22px] py-[18px] border-b flex items-center justify-between">
							<div>
								<div className="text-[0.95rem] font-bold text-foreground">
									Discover Projects
								</div>
								<div className="text-[0.72rem] text-[var(--t3)] mt-[3px]">
									Found {candidates.length} candidate
									{candidates.length !== 1 ? "s" : ""} in workspace roots
								</div>
							</div>
							<button
type="button"
className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed px-2.5 py-1 text-[0.8rem]"
onClick={() => setShowModal(false)}  >
								✕
							</button>
						</div>

						{/* Candidate list */}
						<div className="flex-1 overflow-y-auto px-[22px] py-[12px]">
							<label
className="flex items-center gap-2 text-[0.82rem] text-[var(--t2)] cursor-pointer [&_input]:cursor-pointer [&_input]:size-3.5 [&_input]:accent-[var(--accent)] mb-2.5 px-0 py-1.5 border-b"  >
								<input
									type="checkbox"
									checked={
										selected.size === candidates.length && candidates.length > 0
									}
									onChange={toggleAll}
								/>
								<span className="font-semibold text-muted-foreground">
									Select all ({candidates.length})
								</span>
							</label>

							{candidates.map((c) => (
								<label
									key={c.id}
									className={`flex items-center gap-2 text-[0.82rem] text-[var(--t2)] cursor-pointer [&_input]:cursor-pointer [&_input]:size-3.5 [&_input]:accent-[var(--accent)] mb-1 rounded-md border px-3 py-2.5 transition-[background,border-color] duration-150${selected.has(c.id)
											? "border-[oklch(68%_0.11_152_/_0.2)] bg-[oklch(68%_0.11_152_/_0.06)]"
											: "border-transparent bg-transparent"}`}
								>
									<input
										type="checkbox"
										checked={selected.has(c.id)}
										onChange={() => toggleCandidate(c.id)}
									/>
									<div className="flex-1">
										<div className="font-semibold text-foreground text-[0.84rem]">
											{c.name}
										</div>
										<div className="text-[0.7rem] text-[var(--t3)] font-mono mt-0.5">
											{c.root_path}
										</div>
									</div>
								</label>
							))}
						</div>

						{/* Footer */}
						<div className="px-[22px] py-[14px] border-t flex gap-2.5 justify-end">
							<button
								type="button"
								className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
								onClick={() => setShowModal(false)}
							>
								Cancel
							</button>
							<button
								type="button"
								className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
								onClick={confirmSelection}
								disabled={confirming || selected.size === 0}
							>
								{confirming
									? "Registering…"
									: `Register ${selected.size} project${selected.size !== 1 ? "s" : ""}`}
							</button>
						</div>
					</div>
				</div>
			)}
		</div>
	);
}
