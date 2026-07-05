import React, { useEffect, useState } from "react";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { usePersistedState } from "../hooks/usePersistedState";

export default function BackupPage() {
	const [wsId, setWsId] = usePersistedState("brainiak:backup:wsId", "");
	const [workspaces, setWorkspaces] = useState<import("../types").Workspace[]>(
		[],
	);
	const [result, setResult] = useState("");
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(false);
	const [backups, setBackups] = useState<{ id: string; created_at?: string }[]>(
		[],
	);
	const [schedule, setSchedule] = useState("none");
	const [schedSaved, setSchedSaved] = useState(false);
	const [showRestoreConfirm, setShowRestoreConfirm] = useState(false);

	useEffect(() => {
		api.workspaces.list().then(setWorkspaces).catch(() => {});
	}, []);

	const saveSchedule = async () => {
		try {
			await api.settings.save({ backup_schedule: schedule });
			setSchedSaved(true);
			setTimeout(() => setSchedSaved(false), 2000);
		} catch (e) {
			setError(String(e));
		}
	};

	const runBackup = async () => {
		setError("");
		setResult("");
		setLoading(true);
		try {
			const res = (await api.backup.run(wsId)) as { backup_id?: string };
			setResult(`Backup created: ${res.backup_id}`);
			listBackups();
		} catch (e) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	};

	const listBackups = async () => {
		if (!wsId) return;
		try {
			const res = (await api.backup.list(wsId)) as {
				backups?: { id: string; created_at?: string }[];
			};
			setBackups(res.backups ?? []);
		} catch (_) {
			/* ignore */
		}
	};

	const restoreBackup = async (backupId?: string) => {
		setError("");
		setResult("");
		setLoading(true);
		try {
			const res = (await api.backup.restore(wsId, backupId)) as {
				bytes?: number;
				backup_id?: string;
			};
			setResult(`Restored ${res.bytes} bytes from backup ${res.backup_id}`);
		} catch (e) {
			setError(String(e));
		} finally {
			setLoading(false);
		}
	};

	return (
		<div className="page">
			<PageHead prefix="sys.08" title="Backup" />
			{error && <div className="msg-err">{error}</div>}
			{result && <div className="msg-ok">{result}</div>}
			<div className="card">
				<div className="card-title">Run Backup</div>
				<div className="frow">
					<select className="field" value={wsId} onChange={(e) => setWsId(e.target.value)}>
						<option value="">Select workspace…</option>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>{w.name || w.id}</option>
						))}
					</select>
					<button type="button" className="btn" onClick={runBackup} disabled={loading}>
						{loading ? "Loading…" : "Run Backup"}
					</button>
					<button type="button" className="btn-ghost" onClick={listBackups}>
						List
					</button>
				</div>
			</div>
			{backups.length > 0 && (
				<div className="card">
					<div className="card-title">Available Snapshots</div>
					<table className="tbl">
						<thead>
							<tr>
								<th>Backup ID</th>
								<th>Created</th>
								<th></th>
							</tr>
						</thead>
						<tbody>
							{backups.map((b) => (
								<tr key={b.id}>
									<td>
										<code style={{ fontSize: "0.74rem" }}>{b.id}</code>
									</td>
									<td
										style={{
											color: "var(--t3)",
											fontFamily: "'JetBrains Mono', monospace",
											fontSize: "0.76rem",
										}}
									>
										{b.created_at ?? "—"}
									</td>
									<td style={{ textAlign: "right" }}>
										<button
											type="button"
											className="btn-ghost"
											onClick={() => restoreBackup(b.id)}
											disabled={loading}
										>
											{loading ? "Loading…" : "Restore"}
										</button>
									</td>
								</tr>
							))}
						</tbody>
					</table>
				</div>
			)}
			<div className="card">
				<div className="card-title">Restore Latest</div>
				<p
					style={{ color: "var(--t3)", fontSize: "0.82rem", marginBottom: 12 }}
				>
					Restore the most recent snapshot. CLI:{" "}
					<code>brainiak backup restore --workspace &lt;id&gt;</code>
				</p>
				<button
					type="button"
					className="btn"
					disabled={loading}
					onClick={() => setShowRestoreConfirm(true)}
				>
					{loading ? "Loading…" : "Restore Latest"}
				</button>
			</div>
			{showRestoreConfirm && (
				<ConfirmDialog
					title="Restore Backup?"
					message="This will overwrite current data with the latest backup. This action cannot be undone."
					confirmLabel="Restore"
					onConfirm={async () => {
						setShowRestoreConfirm(false);
						await restoreBackup();
					}}
					onCancel={() => setShowRestoreConfirm(false)}
				/>
			)}
			<div className="card">
				<div className="card-title">Automatic Schedule</div>
				<div className="frow">
					<select
						className="field"
						style={{ width: "auto", minWidth: 180 }}
						value={schedule}
						onChange={(e) => setSchedule(e.target.value)}
					>
						<option value="none">Disabled</option>
						<option value="hourly">Every Hour</option>
						<option value="daily">Daily</option>
						<option value="weekly">Weekly</option>
					</select>
					<button type="button" className="btn-ghost" onClick={saveSchedule}>
						Save Schedule
					</button>
					{schedSaved && (
						<span style={{ color: "var(--accent)", fontSize: "0.78rem" }}>
							Saved ✓
						</span>
					)}
				</div>
				<p style={{ color: "var(--t3)", fontSize: "0.76rem", marginTop: 8 }}>
					Scheduled backups run via the API server daemon.
				</p>
			</div>
		</div>
	);
}
