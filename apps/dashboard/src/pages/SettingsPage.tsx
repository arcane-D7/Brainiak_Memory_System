import { useEffect, useState } from "react";
import { _apiKey, api, setApiKey } from "../api";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";

export default function SettingsPage({ onSaved }: { onSaved?: () => void }) {
	const [key, setKey] = useState(_apiKey);
	const [keySaved, setKeySaved] = useState(false);
	const [settings, setSettings] = useState({
		startup_mode: "manual",
		terminal_app: "",
		tray_enabled: false,
		backup_schedule: "none",
		theme: "dark",
	});
	const [saving, setSaving] = useState(false);
	const [settingsSaved, setSettingsSaved] = useState(false);
	const [settingsErr, setSettingsErr] = useState("");
	const [pwForm, setPwForm] = useState({ current: "", new: "", confirm: "" });
	const [pwSaved, setPwSaved] = useState(false);
	const [pwErr, setPwErr] = useState("");
	const [telemetryEnabled, setTelemetryEnabled] = useState(false);
	const [telemetrySaved, setTelemetrySaved] = useState(false);
	const [telemetryErr, setTelemetryErr] = useState("");

	useEffect(() => {
		api.settings
			.get()
			.then((s) => {
				setSettings((prev) => ({
					...prev,
					startup_mode: String(
						(s as Record<string, unknown>).startup_mode ?? prev.startup_mode,
					),
					terminal_app: String(s.terminal_app ?? ""),
					tray_enabled: String(s.tray_enabled) === "true",
					backup_schedule: String(s.backup_schedule ?? "none"),
					theme: String(s.theme ?? "dark"),
				}));
			})
			.catch(() => {});
		api.telemetry
			.status()
			.then((t) => setTelemetryEnabled(t.enabled))
			.catch(() => {});
	}, []);

	const toggleTelemetry = async (enabled: boolean) => {
		setTelemetryErr("");
		try {
			const res = await api.telemetry.set(enabled);
			setTelemetryEnabled(res.enabled);
			setTelemetrySaved(true);
			setTimeout(() => setTelemetrySaved(false), 2500);
		} catch (e) {
			setTelemetryErr(String(e));
		}
	};

	const saveKey = () => {
		setApiKey(key.trim());
		setKeySaved(true);
		onSaved?.();
		useDashboardStore.getState().setHasKey(true);
		setTimeout(() => setKeySaved(false), 2000);
	};

	const saveSettings = async () => {
		setSettingsErr("");
		setSaving(true);
		try {
			await api.settings.save({
				startup_mode: settings.startup_mode,
				terminal_app: settings.terminal_app,
				tray_enabled: settings.tray_enabled,
				backup_schedule: settings.backup_schedule,
			});
			setSettingsSaved(true);
			setTimeout(() => setSettingsSaved(false), 2500);
		} catch (e) {
			setSettingsErr(String(e));
		} finally {
			setSaving(false);
		}
	};

	const savePassword = async () => {
		setPwErr("");
		if (pwForm.new !== pwForm.confirm) {
			setPwErr("New passwords do not match.");
			return;
		}
		if (!pwForm.new) {
			setPwErr("Enter a new password.");
			return;
		}
		try {
			await api.settings.save({
				current_password: pwForm.current,
				new_password: pwForm.new,
			});
			setPwSaved(true);
			setPwForm({ current: "", new: "", confirm: "" });
			setTimeout(() => setPwSaved(false), 2500);
		} catch (e) {
			setPwErr(String(e));
		}
	};

	return (
		<div className="page">
			<PageHead prefix="sys.11" title="Settings" />

			{/* API Key */}
			<div className="card">
				<div className="card-title">API Authentication</div>
				<p
					style={{ color: "var(--t3)", fontSize: "0.82rem", marginBottom: 12 }}
				>
					Paste the key printed by <code>brainiak api</code> on startup, or run{" "}
					<code>brainiak api-key</code>.
				</p>
				<div className="frow" style={{ marginBottom: 8 }}>
					<input
						className="field"
						style={{
							flex: 1,
							minWidth: 220,
							fontFamily: "'JetBrains Mono', monospace",
						}}
						type="password"
						placeholder="Bearer token…"
						value={key}
						onChange={(e) => setKey(e.target.value)}
						onKeyDown={(e) => e.key === "Enter" && saveKey()}
					/>
					<button type="button" className="btn" onClick={saveKey}>
						Save
					</button>
				</div>
				{keySaved && <div className="msg-ok">Saved — key active.</div>}
			</div>

			{/* App settings */}
			<div className="card">
				<div className="card-title">Application</div>
				<div className="fg2" style={{ marginBottom: 14 }}>
					<div>
						<div className="sub-label">Startup Mode</div>
						<select
							className="field"
							value={settings.startup_mode}
							onChange={(e) =>
								setSettings((s) => ({ ...s, startup_mode: e.target.value }))
							}
						>
							<option value="manual">Manual (start from CLI)</option>
							<option value="os_startup">OS Startup (auto-launch)</option>
							<option value="vscode_startup">VS Code Extension</option>
						</select>
					</div>
					<div>
						<div className="sub-label">Terminal App</div>
						<input
							className="field"
							placeholder="e.g. wt, cmd, bash, iterm"
							value={settings.terminal_app}
							onChange={(e) =>
								setSettings((s) => ({ ...s, terminal_app: e.target.value }))
							}
						/>
					</div>
					<div>
						<div className="sub-label">Backup Schedule</div>
						<select
							className="field"
							value={settings.backup_schedule}
							onChange={(e) =>
								setSettings((s) => ({ ...s, backup_schedule: e.target.value }))
							}
						>
							<option value="none">Disabled</option>
							<option value="hourly">Every Hour</option>
							<option value="daily">Daily</option>
							<option value="weekly">Weekly</option>
						</select>
					</div>
					<div>
						<div className="sub-label" style={{ marginBottom: 10 }}>
							System Tray
						</div>
						<label className="check-row">
							<input
								type="checkbox"
								checked={settings.tray_enabled}
								onChange={(e) =>
									setSettings((s) => ({ ...s, tray_enabled: e.target.checked }))
								}
							/>
							Enable system tray icon
						</label>
					</div>
				</div>
				{settingsErr && (
					<div className="msg-err" style={{ marginBottom: 8 }}>
						{settingsErr}
					</div>
				)}
				<div className="frow">
					<button type="button" className="btn" onClick={saveSettings} disabled={saving}>
						{saving ? "Loading…" : "Save Settings"}
					</button>
					{settingsSaved && (
						<span style={{ color: "var(--accent)", fontSize: "0.78rem" }}>
							Saved ✓
						</span>
					)}
				</div>
			</div>

			{/* Password */}
			<div className="card">
				<div className="card-title">Password</div>
				<div className="fg2" style={{ marginBottom: 14 }}>
					<input
						className="field"
						type="password"
						placeholder="Current password (if set)"
						value={pwForm.current}
						onChange={(e) => setPwForm((f) => ({ ...f, current: e.target.value }))}
					/>
					<input
						className="field"
						type="password"
						placeholder="New password"
						value={pwForm.new}
						onChange={(e) => setPwForm((f) => ({ ...f, new: e.target.value }))}
					/>
					<input
						className="field"
						type="password"
						placeholder="Confirm new password"
						value={pwForm.confirm}
						onChange={(e) => setPwForm((f) => ({ ...f, confirm: e.target.value }))}
					/>
				</div>
				{pwErr && <div className="msg-err" style={{ marginBottom: 8 }}>{pwErr}</div>}
				<div className="frow">
					<button type="button" className="btn" onClick={savePassword}>
						Save Password
					</button>
					{pwSaved && (
						<span style={{ color: "var(--accent)", fontSize: "0.78rem" }}>
							Saved ✓
						</span>
					)}
				</div>
			</div>

			{/* Privacy & Telemetry */}
			<div className="card">
				<div className="card-title">Privacy & Telemetry</div>

				<div
					className="privacy-notice"
					style={{
						background: "var(--surface)",
						padding: "1rem",
						borderRadius: "8px",
						marginBottom: "1rem",
						fontSize: "0.85rem",
						lineHeight: "1.5",
					}}
				>
					<h3 style={{ margin: "0 0 0.5rem 0", fontSize: "1rem" }}>Privacy Notice</h3>
					<p style={{ margin: 0 }}>
						Brainiak Memory System operates entirely locally. Your code, API keys,
						and workspace data never leave your machine unless you explicitly
						configure a remote provider.
					</p>
					<ul style={{ margin: "0.5rem 0 0 0", paddingLeft: "1.2rem" }}>
						<li>
							<strong>Local Storage:</strong> All data is stored in SQLite
							databases under <code>~/.brainiak/</code>
						</li>
						<li>
							<strong>API Keys:</strong> Encrypted at rest using AES-256-GCM
							with Argon2id key derivation
						</li>
						<li>
							<strong>LLM Providers:</strong> Only the content you explicitly
							send to a model provider leaves your machine
						</li>
						<li>
							<strong>Telemetry:</strong> Anonymous usage statistics collected
							only with your consent (see below)
						</li>
						<li>
							<strong>Data Deletion:</strong> Delete individual records or entire
							workspaces from the respective pages
						</li>
					</ul>
				</div>

				<div className="check-row" style={{ marginBottom: 12 }}>
					<input
						id="telemetry-toggle"
						type="checkbox"
						checked={telemetryEnabled}
						onChange={(e) => toggleTelemetry(e.target.checked)}
					/>
					<label htmlFor="telemetry-toggle" style={{ fontSize: "0.82rem" }}>
						Collect anonymous usage telemetry
					</label>
					{telemetrySaved && (
						<span style={{ color: "var(--accent)", fontSize: "0.78rem", marginLeft: 8 }}>
							Saved ✓
						</span>
					)}
				</div>
				{telemetryErr && (
					<div className="msg-err" style={{ marginBottom: 8 }}>
						{telemetryErr}
					</div>
				)}

				<button type="button" className="btn btn-ghost" onClick={() => toggleTelemetry(false)}>
					Clear telemetry data
				</button>
			</div>

			<div className="card">
				<div className="card-title">CLI Reference</div>
				<div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
					{(
						[
							["Initialize", "brainiak init --password <pass>"],
							["Start API server", "brainiak api --addr 127.0.0.1:7747"],
							[
								"Set storage mode",
								"brainiak workspace set-mode --mode local_only",
							],
						] as [string, string][]
					).map(([label, cmd]) => (
						<div
							key={label}
							style={{ display: "flex", gap: 14, alignItems: "baseline" }}
						>
							<span
								style={{
									fontSize: "0.81rem",
									color: "var(--t3)",
									width: 140,
									flexShrink: 0,
								}}
							>
								{label}
							</span>
							<code>{cmd}</code>
						</div>
					))}
				</div>
			</div>
		</div>
	);
}
