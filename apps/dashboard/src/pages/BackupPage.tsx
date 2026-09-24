import React, { useEffect, useState } from "react";
import { api } from "../api";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { usePersistedState } from "../hooks/usePersistedState";
import { useWorkspaceSelector } from "../hooks/useWorkspaceSelector";

export default function BackupPage() {
	const { workspaces, wsId, setWsId } = useWorkspaceSelector("brainiak:backup:wsId");
	const [result, setResult] = useState("");
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(false);
	const [backups, setBackups] = useState<{ id: string; created_at?: string }[]>(
		[],
	);
	const [schedule, setSchedule] = useState("none");
	const [schedSaved, setSchedSaved] = useState(false);
	const [showRestoreConfirm, setShowRestoreConfirm] = useState(false);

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
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.08" title="Backup" />
			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}
			{result && <div className="text-[var(--accent)] text-[0.8rem] py-1.5">{result}</div>}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Run Backup</div>
				<div className="flex flex-wrap items-center gap-2">
					<select className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" value={wsId} onChange={(e) => setWsId(e.target.value)}>
						<option value="">Select workspace…</option>
						{workspaces.map((w) => (
							<option key={w.id} value={w.id}>{w.name || w.id}</option>
						))}
					</select>
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={runBackup} disabled={loading}>
						{loading ? "Loading…" : "Run Backup"}
					</button>
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" onClick={listBackups}>
						List
					</button>
				</div>
			</div>
			{backups.length > 0 && (
				<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Available Snapshots</div>
					<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
										<code className="text-[0.74rem]">{b.id}</code>
									</td>
									<td className="text-[var(--t3)] font-mono text-[0.76rem]">
										{b.created_at ?? "—"}
									</td>
									<td className="text-right">
										<button
											type="button"
											className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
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
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Restore Latest</div>
				<p className="text-[var(--t3)] text-[0.82rem] mb-3">
					Restore the most recent snapshot. CLI:{" "}
					<code>brainiak backup restore --workspace &lt;id&gt;</code>
				</p>
				<button
					type="button"
					className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none"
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
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Automatic Schedule</div>
				<div className="flex flex-wrap items-center gap-2">
					<select
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] w-auto min-w-[180px]" value={schedule}
onChange={(e) => setSchedule(e.target.value)}
					>
						<option value="none">Disabled</option>
						<option value="hourly">Every Hour</option>
						<option value="daily">Daily</option>
						<option value="weekly">Weekly</option>
					</select>
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" onClick={saveSchedule}>
						Save Schedule
					</button>
					{schedSaved && (
						<span className="text-primary text-[0.78rem]">
							Saved ✓
						</span>
					)}
				</div>
				<p className="text-[var(--t3)] text-[0.76rem] mt-2">
					Scheduled backups run via the API server daemon.
				</p>
			</div>
		</div>
	);
}
