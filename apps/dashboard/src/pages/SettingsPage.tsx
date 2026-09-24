import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { _apiKey, api, setApiKey } from "../api";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";
import { SUPPORTED_LANGS, type SupportedLang, setLanguage } from "../i18n";

export default function SettingsPage({ onSaved }: { onSaved?: () => void }) {
	const { t, i18n } = useTranslation();
	const [lang, setLang] = useState<SupportedLang>(() => {
		const cur = i18n.resolvedLanguage?.slice(0, 2) ?? "en";
		return (SUPPORTED_LANGS as readonly string[]).includes(cur)
			? (cur as SupportedLang)
			: "en";
	});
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
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.11" title="Settings" />

			{/* API Key */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">API Authentication</div>
				<p className="text-[var(--t3)] text-[0.82rem] mb-3">
					Paste the key printed by <code>brainiak api</code> on startup, or run{" "}
					<code>brainiak api-key</code>.
				</p>
				<div className="flex flex-wrap items-center gap-2 mb-2" >
					<input
className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1 min-w-[220px] font-mono" type="password"
placeholder="Bearer token…"
value={key}
onChange={(e) => setKey(e.target.value)}
onKeyDown={(e) => e.key === "Enter" && saveKey()}
/>
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={saveKey}>
						Save
					</button>
				</div>
				{keySaved && <div className="text-[var(--accent)] text-[0.8rem] py-1.5">Saved — key active.</div>}
			</div>

			{/* App settings */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Application</div>
				<div className="grid grid-cols-2 gap-[9px] mb-3.5" >
					<div>
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">{t("settings.language")}</div>
						<select
							className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
							value={lang}
							onChange={(e) => {
								const next = e.target.value as SupportedLang;
								setLang(next);
								setLanguage(next);
							}}
						>
							<option value="en">English</option>
							<option value="pt">Português (BR)</option>
							<option value="es">Español</option>
						</select>
						<p className="text-[var(--t3)] text-[0.72rem] mt-1 mb-0">
							{t("settings.languageHint")}
						</p>
					</div>
					<div>
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Startup Mode</div>
						<select
							className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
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
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Terminal App</div>
						<input
							className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
							placeholder="e.g. wt, cmd, bash, iterm"
							value={settings.terminal_app}
							onChange={(e) =>
								setSettings((s) => ({ ...s, terminal_app: e.target.value }))
							}
						/>
					</div>
					<div>
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Backup Schedule</div>
						<select
							className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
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
						<div className="mb-1.5 text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-2.5" >
							System Tray
						</div>
						<label className="flex items-center gap-2 text-[0.82rem] text-[var(--t2)] cursor-pointer [&_input]:cursor-pointer [&_input]:size-3.5 [&_input]:accent-[var(--accent)]">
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
					<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-2" >
						{settingsErr}
					</div>
				)}
				<div className="flex flex-wrap items-center gap-2">
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={saveSettings} disabled={saving}>
						{saving ? "Loading…" : "Save Settings"}
					</button>
					{settingsSaved && (
						<span className="text-primary text-[0.78rem]">
							Saved ✓
						</span>
					)}
				</div>
			</div>

			{/* Password */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Password</div>
				<div className="grid grid-cols-2 gap-[9px] mb-3.5" >
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						type="password"
						placeholder="Current password (if set)"
						value={pwForm.current}
						onChange={(e) => setPwForm((f) => ({ ...f, current: e.target.value }))}
					/>
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						type="password"
						placeholder="New password"
						value={pwForm.new}
						onChange={(e) => setPwForm((f) => ({ ...f, new: e.target.value }))}
					/>
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						type="password"
						placeholder="Confirm new password"
						value={pwForm.confirm}
						onChange={(e) => setPwForm((f) => ({ ...f, confirm: e.target.value }))}
					/>
				</div>
				{pwErr && <div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-2" >{pwErr}</div>}
				<div className="flex flex-wrap items-center gap-2">
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={savePassword}>
						Save Password
					</button>
					{pwSaved && (
						<span className="text-primary text-[0.78rem]">
							Saved ✓
						</span>
					)}
				</div>
			</div>

			{/* Privacy & Telemetry */}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Privacy & Telemetry</div>

				<div
className="privacy-notice bg-card p-[1rem] rounded-lg mb-[1rem] text-sm leading-normal"  >
					<h3 className="mt-0 mr-0 mb-[0.5rem] ml-0 text-base">Privacy Notice</h3>
					<p className="m-0">
						Brainiak Memory System operates entirely locally. Your code, API keys,
						and workspace data never leave your machine unless you explicitly
						configure a remote provider.
					</p>
					<ul className="mt-[0.5rem] mr-0 mb-0 ml-0 pl-[1.2rempx]">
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

				<div className="flex items-center gap-2 text-[0.82rem] text-[var(--t2)] cursor-pointer [&_input]:cursor-pointer [&_input]:size-3.5 [&_input]:accent-[var(--accent)] mb-3" >
					<input
						id="telemetry-toggle"
						type="checkbox"
						checked={telemetryEnabled}
						onChange={(e) => toggleTelemetry(e.target.checked)}
					/>
					<label htmlFor="telemetry-toggle" className="text-[0.82rem]">
						Collect anonymous usage telemetry
					</label>
					{telemetrySaved && (
						<span className="text-primary text-[0.78rem] ml-2">
							Saved ✓
						</span>
					)}
				</div>
				{telemetryErr && (
					<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-2" >
						{telemetryErr}
					</div>
				)}

				<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" onClick={() => toggleTelemetry(false)}>
					Clear telemetry data
				</button>
			</div>

			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">CLI Reference</div>
				<div className="flex flex-col gap-2">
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
key={label} className="flex gap-3.5 items-baseline">
							<span className="text-[0.81rem] text-[var(--t3)] w-[140px] shrink-0">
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
