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
		<div className="page">
			<PageHead prefix="sys.12" title="Projects" />
			{error && (
				<div className="msg-err" style={{ marginBottom: 12 }}>
					{error}
				</div>
			)}

			{!current && (
				<div
					style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}
				>
					Select a workspace in the sidebar to view projects.
				</div>
			)}

			{current && (
				<div className="card" style={{ marginBottom: 16 }}>
					<div className="frow" style={{ justifyContent: "space-between" }}>
						<span style={{ fontSize: "0.82rem", color: "var(--t2)" }}>
							{projects.length} project{projects.length !== 1 ? "s" : ""}{" "}
							registered
						</span>
						<button
							type="button"
							className="btn"
							onClick={runDiscover}
							disabled={discovering}
						>
							{discovering ? "⟳ Scanning…" : "🔍 Discover Projects"}
						</button>
					</div>
				</div>
			)}

			{current && projects.length > 0 ? (
				<div className="card">
					<div className="card-title">
						Projects in {current} ({projects.length})
					</div>
					<table className="tbl">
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
										<code style={{ fontSize: "0.72rem" }}>{p.root_path}</code>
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
				<div
					style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}
				>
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
					style={{
						position: "fixed",
						inset: 0,
						zIndex: 10000,
						display: "flex",
						alignItems: "center",
						justifyContent: "center",
						background: "oklch(0% 0 0 / 0.65)",
						backdropFilter: "blur(6px)",
						animation: "fadein 0.15s ease-out",
					}}
					onKeyDown={(e) => { if (e.key === "Escape") setShowModal(false); }}
				>
					<div
						style={{
							background: "oklch(14% 0.009 210)",
							border: "1px solid var(--border-hi)",
							borderRadius: 12,
							width: 560,
							maxHeight: "80vh",
							display: "flex",
							flexDirection: "column",
							boxShadow: "0 16px 60px oklch(0% 0 0 / 0.7)",
						}}
					>
						{/* Header */}
						<div
							style={{
								padding: "18px 22px",
								borderBottom: "1px solid var(--border)",
								display: "flex",
								alignItems: "center",
								justifyContent: "space-between",
							}}
						>
							<div>
								<div
									style={{
										fontSize: "0.95rem",
										fontWeight: 700,
										color: "var(--t1)",
									}}
								>
									Discover Projects
								</div>
								<div
									style={{
										fontSize: "0.72rem",
										color: "var(--t3)",
										marginTop: 3,
									}}
								>
									Found {candidates.length} candidate
									{candidates.length !== 1 ? "s" : ""} in workspace roots
								</div>
							</div>
							<button
								type="button"
								className="btn-ghost"
								onClick={() => setShowModal(false)}
								style={{ padding: "4px 10px", fontSize: "0.8rem" }}
							>
								✕
							</button>
						</div>

						{/* Candidate list */}
						<div style={{ flex: 1, overflowY: "auto", padding: "12px 22px" }}>
							<label
								className="check-row"
								style={{
									marginBottom: 10,
									padding: "6px 0",
									borderBottom: "1px solid var(--border)",
								}}
							>
								<input
									type="checkbox"
									checked={
										selected.size === candidates.length && candidates.length > 0
									}
									onChange={toggleAll}
								/>
								<span style={{ fontWeight: 600, color: "var(--t2)" }}>
									Select all ({candidates.length})
								</span>
							</label>

							{candidates.map((c) => (
								<label
									key={c.id}
									className="check-row"
									style={{
										padding: "10px 12px",
										borderRadius: 6,
										marginBottom: 4,
										background: selected.has(c.id)
											? "oklch(68% 0.11 152 / 0.06)"
											: "transparent",
										border: `1px solid ${selected.has(c.id) ? "oklch(68% 0.11 152 / 0.2)" : "transparent"}`,
										transition: "background 0.12s, border-color 0.12s",
									}}
								>
									<input
										type="checkbox"
										checked={selected.has(c.id)}
										onChange={() => toggleCandidate(c.id)}
									/>
									<div style={{ flex: 1 }}>
										<div
											style={{
												fontWeight: 600,
												color: "var(--t1)",
												fontSize: "0.84rem",
											}}
										>
											{c.name}
										</div>
										<div
											style={{
												fontSize: "0.7rem",
												color: "var(--t3)",
												fontFamily: "'JetBrains Mono', monospace",
												marginTop: 2,
											}}
										>
											{c.root_path}
										</div>
									</div>
								</label>
							))}
						</div>

						{/* Footer */}
						<div
							style={{
								padding: "14px 22px",
								borderTop: "1px solid var(--border)",
								display: "flex",
								gap: 10,
								justifyContent: "flex-end",
							}}
						>
							<button
								type="button"
								className="btn-ghost"
								onClick={() => setShowModal(false)}
							>
								Cancel
							</button>
							<button
								type="button"
								className="btn"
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
