import React, { useState, useEffect, useCallback, useRef } from "react";
import { type ApprovalRequest, api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import type { Workspace } from "../types";

export function ApprovalQueue() {
	const [requests, setRequests] = useState<ApprovalRequest[]>([]);
	const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");
	const [successMsg, setSuccessMsg] = useState("");
	const [lastUpdated, setLastUpdated] = useState<Date | null>(null);
	const [denyTarget, setDenyTarget] = useState<string | null>(null);
	const [busyIds, setBusyIds] = useState<Set<string>>(new Set());
	// UX-2702: running agents (cancellable)
	const [running, setRunning] = useState<
		Array<{
			agent_id: string;
			workspace_id: string;
			task: string;
			started_at: string;
		}>
	>([]);
	const [cancelBusy, setCancelBusy] = useState(false);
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

	const fetchRunning = useCallback(async () => {
		try {
			const data = await api.approvals.running();
			setRunning(data.agents ?? []);
		} catch {
			// Running-agent view is best-effort; approvals stay authoritative.
			setRunning([]);
		}
	}, []);

	// UX-2702: cancel a running agent (idempotent — a no-op if it already
	// finished, so double-clicks are harmless).
	const cancelAgent = async (agentId: string) => {
		if (cancelBusy) return;
		setCancelBusy(true);
		setSuccessMsg("");
		try {
			const resp = await api.approvals.cancel(agentId);
			setSuccessMsg(
				resp.status === "cancelled"
					? `Agent ${agentId} cancelled.`
					: `Agent ${agentId} was not running (no-op).`,
			);
			fetchRunning();
			setTimeout(() => setSuccessMsg(""), 3000);
		} catch (e) {
			setError(`Cancel failed: ${String(e)}`);
		} finally {
			setCancelBusy(false);
		}
	};

	// Load workspaces for name resolution
	useEffect(() => {
		api.workspaces
			.list()
			.then((ws) => setWorkspaces(ws))
			.catch(() => {});
	}, []);

	// Auto-polling: approvals + running agents
	useEffect(() => {
		if (isPolling) {
			fetchRequests();
			fetchRunning();
			pollRef.current = setInterval(() => {
				fetchRequests();
				fetchRunning();
			}, 2000);
		}
		return () => {
			if (pollRef.current) clearInterval(pollRef.current);
		};
	}, [isPolling, fetchRequests, fetchRunning]);

	const handleApproval = async (id: string, approved: boolean) => {
		setBusyIds((prev) => new Set(prev).add(id));
		setError("");
		setSuccessMsg("");
		try {
			await api.approvals.resolve(id, approved);
			setRequests((prev) => prev.filter((r) => r.id !== id));
			setSuccessMsg(approved ? "Request approved." : "Request denied.");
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
			<div className="animate-[fadein_0.22s_ease-out]">
				<PageHead prefix="sys.16" title="Approval Queue" />
				<div className="msg-info">Loading approval queue…</div>
			</div>
		);
	}

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.16" title="Approval Queue" />

			{/* Toolbar */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] flex items-center justify-between mb-4">
				<div className="flex items-center gap-3">
					{isPolling && (
						<span
							title="Auto-polling active"
							className="inline-flex items-center gap-1.5 text-[0.78rem] text-primary"
						>
							<span className="w-[8px] h-[8px] rounded-[50px] bg-primary animate-pulse" />
							Live
						</span>
					)}
					{lastUpdated && (
						<span className="text-[0.7rem] text-[var(--t3)]">
							Updated {lastUpdated.toLocaleTimeString()}
						</span>
					)}
				</div>
				<div className="flex gap-2">
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
						onClick={() => {
							setIsPolling((p) => !p);
						}}
					>
						{isPolling ? "Pause" : "Resume Polling"}
					</button>
					<button
						type="button"
						className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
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
			{error && (
				<div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>
			)}

			{/* UX-2702 — running agents, each with a Cancel button */}
			{running.length > 0 && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
					<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">
						Running Agents ({running.length})
					</div>
					<ul className="pl-[1.1rempx]">
						{running.map((a) => {
							const ws = wsMap.get(a.workspace_id);
							return (
								<li
									key={a.agent_id}
									className="flex items-center justify-between gap-3 text-[0.81rem] mb-[5px]"
								>
									<span className="text-[var(--t1)] font-mono text-[0.78rem]">
										{a.agent_id}
										{ws && (
											<span className="text-[var(--t3)]">
												{" "}
												· {ws.name || ws.id}
											</span>
										)}
										<span className="text-[var(--t3)]"> · {a.task}</span>
									</span>
									<button
										type="button"
										className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--danger)] border border-[color-mix(in_oklch,var(--danger)_35%,transparent)] transition-colors duration-150 hover:bg-[color-mix(in_oklch,var(--danger)_10%,transparent)] hover:border-[var(--danger)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
										disabled={cancelBusy}
										onClick={() => cancelAgent(a.agent_id)}
									>
										{cancelBusy ? "…" : "Cancel Agent"}
									</button>
								</li>
							);
						})}
					</ul>
				</div>
			)}

			{requests.length === 0 ? (
				<div className="msg-info">No pending approval requests.</div>
			) : (
				requests.map((req) => {
					const ws = wsMap.get(req.workspace_id);
					const isBusy = busyIds.has(req.id);
					return (
						<div
							key={req.id}
							className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mb-3"
						>
							<div className="flex flex-wrap items-center gap-2 justify-between">
								<div className="flex flex-wrap items-center gap-2 gap-2 flex-wrap">
									<strong className="text-sm">{req.tool_name}</strong>
									<Bdg color="c">{req.agent_id}</Bdg>
									{ws && <Bdg color="p">{ws.name || ws.id}</Bdg>}
								</div>
								<span className="text-[0.7rem] text-[var(--t3)] font-mono whitespace-nowrap">
									{new Date(req.created_at).toLocaleTimeString()}
								</span>
							</div>
							<p className="mt-[0.5rem] mb-[0.5rem] mr-0 ml-0 text-[0.83rem] text-muted-foreground">
								{req.reason}
							</p>
							<pre className="text-xs bg-card p-[0.5rem] rounded overflow-auto">
								{JSON.stringify(req.arguments, null, 2)}
							</pre>
							<div className="flex flex-wrap items-center gap-2 gap-2 mt-2">
								<button
									type="button"
									className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--danger)] border border-[color-mix(in_oklch,var(--danger)_35%,transparent)] transition-colors duration-150 hover:bg-[color-mix(in_oklch,var(--danger)_10%,transparent)] hover:border-[var(--danger)]"
									disabled={isBusy}
									onClick={() => setDenyTarget(req.id)}
								>
									{isBusy ? "…" : "Deny"}
								</button>
								<button
									type="button"
									className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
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
