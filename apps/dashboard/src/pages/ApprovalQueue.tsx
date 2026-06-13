import React, { useState, useEffect, useCallback } from "react";

interface ApprovalRequest {
	id: string;
	agent_id: string;
	tool_name: string;
	arguments: unknown;
	reason: string;
	workspace_id: string;
	created_at: string;
	status: "Pending" | "Approved" | "Denied" | "Expired";
}

export function ApprovalQueue() {
	const [requests, setRequests] = useState<ApprovalRequest[]>([]);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");

	const fetchRequests = useCallback(async () => {
		try {
			const res = await fetch("/api/v1/approvals/pending");
			if (!res.ok) throw new Error(`HTTP ${res.status}`);
			const data = await res.json();
			setRequests(data.requests || []);
			setError("");
		} catch (e) {
			setError((e as Error).message);
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		fetchRequests();
		const interval = setInterval(fetchRequests, 2000);
		return () => clearInterval(interval);
	}, [fetchRequests]);

	const handleApproval = async (id: string, approved: boolean) => {
		try {
			const res = await fetch(`/api/v1/approvals/${id}`, {
				method: "POST",
				headers: { "Content-Type": "application/json" },
				body: JSON.stringify({ approved }),
			});
			if (!res.ok) throw new Error(`HTTP ${res.status}`);
			setRequests((prev) => prev.filter((r) => r.id !== id));
		} catch (e) {
			setError((e as Error).message);
		}
	};

	if (loading) {
		return (
			<div className="page">
				<p style={{ color: "var(--t3)" }}>Loading approval queue…</p>
			</div>
		);
	}

	return (
		<div className="page">
			<h1>Approval Queue</h1>
			{error && (
				<p style={{ color: "var(--danger)", fontSize: "0.85rem" }}>{error}</p>
			)}
			{requests.length === 0 ? (
				<p style={{ color: "var(--t3)" }}>No pending approval requests.</p>
			) : (
				requests.map((req) => (
					<div
						key={req.id}
						className="card"
						style={{ marginBottom: "1rem", padding: "1rem" }}
					>
						<div
							style={{
								display: "flex",
								justifyContent: "space-between",
								alignItems: "center",
							}}
						>
							<div>
								<strong>{req.tool_name}</strong>
								<span
									className="bdg bdg-y"
									style={{ marginLeft: "0.5rem" }}
								>
									{req.agent_id}
								</span>
							</div>
							<span style={{ fontSize: "0.8rem", color: "var(--t3)" }}>
								{new Date(req.created_at).toLocaleTimeString()}
							</span>
						</div>
						<p style={{ margin: "0.5rem 0", fontSize: "0.85rem" }}>
							{req.reason}
						</p>
						<pre
							style={{
								fontSize: "0.75rem",
								background: "var(--surface)",
								padding: "0.5rem",
								borderRadius: "4px",
								overflow: "auto",
							}}
						>
							{JSON.stringify(req.arguments, null, 2)}
						</pre>
						<div
							style={{
								display: "flex",
								gap: "0.5rem",
								marginTop: "0.5rem",
							}}
						>
							<button
								className="btn btn-danger"
								onClick={() => handleApproval(req.id, false)}
							>
								Deny
							</button>
							<button
								className="btn"
								onClick={() => handleApproval(req.id, true)}
							>
								Approve
							</button>
						</div>
					</div>
				))
			)}
		</div>
	);
}

export default ApprovalQueue;