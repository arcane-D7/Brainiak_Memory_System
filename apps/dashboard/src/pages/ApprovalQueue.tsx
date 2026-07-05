import React, { useState, useEffect, useCallback, useRef } from "react";
import { api, type ApprovalRequest } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import type { Workspace } from "../types";

export function ApprovalQueue() {
	const [requests, setRequests] = useState<ApprovalRequest[]>(
		[],
	);
	const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");
	const [successMsg, setSuccessMsg] = useState("");
	const [lastUpdated, setLastUpdated] = useState<Date | null>(null);
	const [denyTarget, setDenyTarget] = useState<string | null>(null);
	const [busyIds, setBusyIds] = useState<Set<string>>(new Set());
	const pollRef = useRef<ReturnType<typeof setInterval> | null>(null);
	const [isPolling, setIsPolling] = useState(true);

	// Build workspace lookup
	const wsMap = new Map(workspaces.map((w) => [w.id, w]));

	const fetchRequests = useCallback(async () => {
		try {
			const data = await api.approvals.pending();
			setRequests(data.requests ?? []);
			setError("");
		} catch (e) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
		setLastUpdated(new Date());
	}, []);

	// Load workspaces for name resolution
	useEffect(() => {
		api.workspaces
			.list()
			.then((ws) => setWorkspaces(ws))
			.catch(() => {});
	}, []);

	// Auto-polling
	useEffect(() => {
		if (isPolling) {
			fetchRequests();
			pollRef.current = setInterval(fetchRequests, 2000);
		}
		return () => {
			if (pollRef.current) clearInterval(pollRef.current);
		};
	}, [isPolling, fetchRequests]);

	const handleApproval = async (id: string, approved: boolean) => {
		setBusyIds((prev) => new Set(prev).add(id));
		setError("");
		setSuccessMsg("");
		try {
			await api.approvals.resolve(id, approved);
			setRequests((prev) => prev.filter((r) => r.id !== id));
			setSuccessMsg(
				approved ? "Request approved." : "Request denied.",
			);
			setTimeout(() => setSuccessMsg(""), 3000);
		} catch (e) {
			setError(String(e));
		} finally {
			setBusyIds((prev) => {
				const next = new Set(prev);
				next.delete(id);
				return next;
			});
			setDenyTarget(null);
		}
	};

	if (loading) {
		return (
			<div className="page">
				<PageHead prefix="sys.16" title="Approval Queue" />
				<div className="msg-info">Loading approval queue…</div>
			</div>
		);
	}

	return (
		<div className="page">
			<PageHead prefix="sys.16" title="Approval Queue" />

			{/* Toolbar */}
			<div
				className="card"
				style={{
					display: "flex",
					alignItems: "center",
					justifyContent: "space-between",
					marginBottom: 16,
				}}
			>
				<div style={{ display: "flex", alignItems: "center", gap: 12 }}>
					{isPolling && (
						<span
							style={{
								display: "inline-flex",
								alignItems: "center",
								gap: 6,
								fontSize: "0.78rem",
								color: "var(--accent)",
							}}
							title="Auto-polling active"
						>
							<span
								style={{
									width: 8,
									height: 8,
									borderRadius: "50%",
									background: "var(--accent)",
									animation: "pulse 2s ease-in-out infinite",
								}}
							/>
							Live
						</span>
					)}
					{lastUpdated && (
						<span style={{ fontSize: "0.7rem", color: "var(--t3)" }}>
							Updated {lastUpdated.toLocaleTimeString()}
						</span>
					)}
				</div>
				<div style={{ display: "flex", gap: 8 }}>
					<button
						type="button"
						className="btn-ghost"
						onClick={() => {
							setIsPolling((p) => !p);
						}}
					>
						{isPolling ? "Pause" : "Resume Polling"}
					</button>
					<button
						type="button"
						className="btn"
						onClick={() => {
							fetchRequests();
						}}
					>
						Refresh
					</button>
				</div>
			</div>

			{/* Feedback */}
			{successMsg && <div className="msg-info">{successMsg}</div>}
			{error && <div className="msg-err">{error}</div>}

			{requests.length === 0 ? (
				<div className="msg-info">No pending approval requests.</div>
			) : (
				requests.map((req) => {
					const ws = wsMap.get(req.workspace_id);
					const isBusy = busyIds.has(req.id);
					return (
						<div key={req.id} className="card" style={{ marginBottom: 12 }}>
							<div className="frow" style={{ justifyContent: "space-between" }}>
								<div className="frow" style={{ gap: 8, flexWrap: "wrap" }}>
									<strong style={{ fontSize: "0.85rem" }}>
										{req.tool_name}
									</strong>
									<Bdg color="c">{req.agent_id}</Bdg>
									{ws && <Bdg color="p">{ws.name || ws.id}</Bdg>}
								</div>
								<span
									style={{
										fontSize: "0.7rem",
										color: "var(--t3)",
										fontFamily: "'JetBrains Mono', monospace",
										whiteSpace: "nowrap",
									}}
								>
									{new Date(req.created_at).toLocaleTimeString()}
								</span>
							</div>
							<p
								style={{
									margin: "0.5rem 0",
									fontSize: "0.83rem",
									color: "var(--t2)",
								}}
							>
								{req.reason}
							</p>
							<pre
								style={{
									fontSize: "0.75rem",
									background: "var(--surface)",
									padding: "0.5rem",
									borderRadius: 4,
									overflow: "auto",
								}}
							>
								{JSON.stringify(req.arguments, null, 2)}
							</pre>
							<div className="frow" style={{ gap: 8, marginTop: 8 }}>
								<button
									type="button"
									className="btn btn-danger"
									disabled={isBusy}
									onClick={() => setDenyTarget(req.id)}
								>
									{isBusy ? "…" : "Deny"}
								</button>
								<button
									type="button"
									className="btn"
									disabled={isBusy}
									onClick={() => handleApproval(req.id, true)}
								>
									{isBusy ? "…" : "Approve"}
								</button>
							</div>
						</div>
					);
				})
			)}

			{/* Deny confirmation */}
			{denyTarget && (
				<ConfirmDialog
					title="Deny Request"
					message="Are you sure you want to deny this approval request?"
					confirmLabel="Deny"
					variant="danger"
					onConfirm={() => handleApproval(denyTarget, false)}
					onCancel={() => setDenyTarget(null)}
				/>
			)}
		</div>
	);
}

export default ApprovalQueue;