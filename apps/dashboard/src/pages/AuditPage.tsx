import { useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import type { AuditEvent } from "../types";

export default function AuditPage() {
	const [events, setEvents] = useState<AuditEvent[]>([]);
	const [doctor, setDoctor] = useState<{
		status: string;
		checks: Array<{ check: string; ok: boolean; detail: string }>;
		workspace_count: number;
	} | null>(null);
	const [doctorBusy, setDoctorBusy] = useState(false);
	const [error, setError] = useState("");

	useEffect(() => {
		api.audit
			.list()
			.then((d) => setEvents(d.events ?? []))
			.catch((e) => setError(String(e)));
	}, []);

	const runDoctor = async () => {
		setDoctorBusy(true);
		try {
			setDoctor(await api.ops.doctor());
		} catch (e) {
			setError(String(e));
		} finally {
			setDoctorBusy(false);
		}
	};

	return (
		<div className="page">
			<PageHead prefix="sys.09" title="Audit & Diagnostics" />
			{error && <div className="msg-err">{error}</div>}

			{/* Doctor */}
			<div className="card">
				<div
					style={{
						display: "flex",
						alignItems: "center",
						justifyContent: "space-between",
						marginBottom: doctor ? 14 : 0,
					}}
				>
					<div className="card-title" style={{ marginBottom: 0 }}>
						System Doctor
					</div>
					<button
						type="button"
						className="btn-ghost"
						onClick={runDoctor}
						disabled={doctorBusy}
					>
						{doctorBusy ? "⟳ Running…" : "🩺 Run Diagnostics"}
					</button>
				</div>
				{doctor && (
					<>
						<div
							style={{
								marginBottom: 10,
								display: "flex",
								gap: 8,
								alignItems: "center",
							}}
						>
							<Bdg c={doctor.status === "ok" ? "g" : "r"}>{doctor.status}</Bdg>
							<span style={{ color: "var(--t3)", fontSize: "0.78rem" }}>
								{doctor.workspace_count} workspace
								{doctor.workspace_count !== 1 ? "s" : ""}
							</span>
						</div>
						<div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
							{doctor.checks.map((c, i) => (
								<div
									// biome-ignore lint/suspicious/noArrayIndexKey: checks are stable
									key={i}
									style={{
										display: "flex",
										alignItems: "flex-start",
										gap: 10,
										padding: "7px 12px",
										borderRadius: 5,
										background: c.ok
											? "oklch(68% 0.11 152 / 0.05)"
											: "oklch(58% 0.16 22 / 0.07)",
										border: `1px solid ${c.ok ? "oklch(68% 0.11 152 / 0.2)" : "oklch(58% 0.16 22 / 0.2)"}`,
									}}
								>
									<span
										style={{
											color: c.ok ? "var(--accent)" : "var(--danger)",
											fontWeight: 700,
											fontSize: "0.9rem",
											flexShrink: 0,
										}}
									>
										{c.ok ? "✓" : "✗"}
									</span>
									<div>
										<div
											style={{
												fontSize: "0.79rem",
												color: "var(--t1)",
												fontWeight: 600,
											}}
										>
											{c.check}
										</div>
										<div
											style={{
												fontSize: "0.74rem",
												color: "var(--t3)",
												marginTop: 2,
											}}
										>
											{c.detail}
										</div>
									</div>
								</div>
							))}
						</div>
					</>
				)}
			</div>

			{/* Audit log */}
			{events.length === 0 ? (
				<div
					style={{ color: "var(--t3)", fontSize: "0.82rem", padding: "20px 0" }}
				>
					No audit events recorded.
				</div>
			) : (
				<table className="tbl">
					<thead>
						<tr>
							<th>Workspace</th>
							<th>Event Type</th>
							<th>Detail</th>
							<th>Timestamp</th>
						</tr>
					</thead>
					<tbody>
						{events.map((e, i) => (
							<tr key={e.id ?? i}>
								<td>
									<code>{e.workspace_id}</code>
								</td>
								<td>
									<Bdg c="a">{e.event_type}</Bdg>
								</td>
								<td style={{ color: "var(--t2)" }}>{e.detail}</td>
								<td
									style={{
										color: "var(--t3)",
										fontFamily: "'JetBrains Mono', monospace",
										fontSize: "0.74rem",
									}}
								>
									{e.created_at ?? "—"}
								</td>
							</tr>
						))}
					</tbody>
				</table>
			)}
		</div>
	);
}
