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
	const fieldClass = "block min-h-10 w-full rounded-md border border-border bg-background px-3 py-2 text-sm text-foreground outline-none transition-[border-color,box-shadow] duration-150 placeholder:text-muted-foreground focus:border-ring focus:ring-2 focus:ring-ring/30";
	const sectionClass = "border-b border-border py-6 first:pt-0 last:border-b-0 last:pb-0";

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
			setPwErr(t("settings.passwordMismatch"));
			return;
		}
		if (!pwForm.new) {
			setPwErr(t("settings.passwordRequired"));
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
		<div className="animate-[fadein_0.22s_ease-out] mx-auto w-full max-w-5xl">
			<PageHead prefix="sys.11" title="Settings" />
			<nav aria-label="Settings sections" className="mb-6 flex gap-2 overflow-x-auto border-b border-border pb-2 text-sm">
				{[
					["api", t("settings.apiTitle")],
					["application", t("settings.applicationTitle")],
					["password", t("settings.passwordTitle")],
					["privacy", t("settings.privacyTitle")],
					["cli", t("settings.cliTitle")],
				].map(([id, label]) => (
					<a key={id} href={`#${id}`} className="min-h-9 shrink-0 rounded-md px-3 py-2 text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
						{label}
					</a>
				))}
			</nav>

			{/* API Key */}
			<div id="api" className={sectionClass}>
				<h2 className="mb-2 text-base font-semibold text-foreground">{t("settings.apiTitle")}</h2>
				<p className="mb-4 max-w-2xl text-sm text-muted-foreground">
					{t("settings.apiDescription", { apiCommand: "brainiak api", keyCommand: "brainiak api-key" })}
				</p>
				<div className="flex flex-col gap-2 sm:flex-row sm:items-end">
					<label htmlFor="api-key" className="sr-only">API token</label>
					<input
id="api-key"
className={`${fieldClass} flex-1 font-mono`}
placeholder="Bearer token…"
value={key}
onChange={(e) => setKey(e.target.value)}
onKeyDown={(e) => e.key === "Enter" && saveKey()}
/>
					<button type="button" className="min-h-10 rounded-md bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onClick={saveKey}>
						{t("settings.save")}
					</button>
				</div>
				{keySaved && <div className="mt-2 text-sm text-primary" role="status">{t("settings.savedKey")}</div>}
			</div>

			{/* App settings */}
			<div id="application" className={sectionClass}>
				<h2 className="mb-4 text-base font-semibold text-foreground">{t("settings.applicationTitle")}</h2>
				<div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
					<div>
						<label htmlFor="settings-language" className="mb-1.5 block text-sm font-medium text-foreground">{t("settings.language")}</label>
						<select
							id="settings-language"
							className={fieldClass}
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
						<label htmlFor="startup-mode" className="mb-1.5 block text-sm font-medium text-foreground">{t("settings.startupMode")}</label>
						<select
							id="startup-mode"
							className={fieldClass}
							value={settings.startup_mode}
							onChange={(e) =>
								setSettings((s) => ({ ...s, startup_mode: e.target.value }))
							}
						>
							<option value="manual">{t("settings.manualStartup")}</option>
							<option value="os_startup">{t("settings.osStartup")}</option>
							<option value="vscode_startup">{t("settings.extensionStartup")}</option>
						</select>
					</div>
					<div>
						<label htmlFor="terminal-app" className="mb-1.5 block text-sm font-medium text-foreground">{t("settings.terminalApp")}</label>
						<input
							id="terminal-app"
							className={fieldClass}
							placeholder={t("settings.terminalPlaceholder")}
							value={settings.terminal_app}
							onChange={(e) =>
								setSettings((s) => ({ ...s, terminal_app: e.target.value }))
							}
						/>
					</div>
					<div>
						<label htmlFor="backup-schedule" className="mb-1.5 block text-sm font-medium text-foreground">{t("settings.backupSchedule")}</label>
						<select
							id="backup-schedule"
							className={fieldClass}
							value={settings.backup_schedule}
							onChange={(e) =>
								setSettings((s) => ({ ...s, backup_schedule: e.target.value }))
							}
						>
							<option value="none">{t("settings.disabled")}</option>
							<option value="hourly">{t("settings.everyHour")}</option>
							<option value="daily">{t("settings.daily")}</option>
							<option value="weekly">{t("settings.weekly")}</option>
						</select>
					</div>
					<div>
						<div className="mb-1.5 text-sm font-medium text-foreground">{t("settings.systemTray")}</div>
						<label htmlFor="system-tray" className="flex min-h-10 items-center gap-2 text-sm text-muted-foreground cursor-pointer">
							<input
								id="system-tray"
								type="checkbox"
								checked={settings.tray_enabled}
								onChange={(e) =>
									setSettings((s) => ({ ...s, tray_enabled: e.target.checked }))
								}
							/>
							{t("settings.enableSystemTray")}
						</label>
					</div>
				</div>
				{settingsErr && (
					<div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-2" >
						{settingsErr}
					</div>
				)}
				<div className="flex flex-wrap items-center gap-2">
					<button type="button" className="min-h-10 rounded-md bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50" onClick={saveSettings} disabled={saving}>
						{saving ? t("settings.saving") : t("settings.saveSettings")}
					</button>
					{settingsSaved && (
						<span className="text-primary text-[0.78rem]">
							{t("settings.saved")}
						</span>
					)}
				</div>
			</div>

			{/* Password */}
			<div id="password" className={sectionClass}>
				<h2 className="mb-4 text-base font-semibold text-foreground">{t("settings.passwordTitle")}</h2>
				<div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
					<input
						id="current-password"
						className={fieldClass}
						type="password"
						aria-label={t("settings.currentPassword")}
						placeholder={t("settings.currentPassword")}
						value={pwForm.current}
						onChange={(e) => setPwForm((f) => ({ ...f, current: e.target.value }))}
					/>
					<input
						id="new-password"
						className={fieldClass}
						type="password"
						aria-label={t("settings.newPassword")}
						placeholder={t("settings.newPassword")}
						value={pwForm.new}
						onChange={(e) => setPwForm((f) => ({ ...f, new: e.target.value }))}
					/>
					<input
						id="confirm-password"
						className={fieldClass}
						type="password"
						aria-label={t("settings.confirmPassword")}
						placeholder={t("settings.confirmPassword")}
						value={pwForm.confirm}
						onChange={(e) => setPwForm((f) => ({ ...f, confirm: e.target.value }))}
					/>
				</div>
				{pwErr && <div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-2" >{pwErr}</div>}
				<div className="flex flex-wrap items-center gap-2">
					<button type="button" className="min-h-10 rounded-md bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onClick={savePassword}>
						{t("settings.savePassword")}
					</button>
					{pwSaved && (
						<span className="text-primary text-[0.78rem]">
							{t("settings.saved")}
						</span>
					)}
				</div>
			</div>

			{/* Privacy & Telemetry */}
			<div id="privacy" className={sectionClass}>
				<h2 className="mb-4 text-base font-semibold text-foreground">{t("settings.privacyTitle")}</h2>

				<div
className="privacy-notice bg-card p-[1rem] rounded-lg mb-[1rem] text-sm leading-normal"  >
					<h3 className="mb-2 text-base font-semibold text-foreground">{t("settings.privacyNotice")}</h3>
					<p className="m-0 text-sm leading-6 text-muted-foreground">
						{t("settings.privacyDescription")}
					</p>
					<ul className="mt-[0.5rem] mr-0 mb-0 ml-0 pl-[1.2rempx]">
						<li>
							<strong>Local Storage:</strong> {t("settings.localStorage", { path: "~/.brainiak/" })}
						</li>
						<li>
							<strong>API Keys:</strong> {t("settings.apiKeys")}
						</li>
						<li>
							<strong>LLM Providers:</strong> {t("settings.providers")}
						</li>
						<li>
							<strong>Telemetry:</strong> {t("settings.telemetry")}
						</li>
						<li>
							<strong>Data Deletion:</strong> {t("settings.dataDeletion")}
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
							{t("settings.collectTelemetry")}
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

				<button type="button" className="min-h-10 rounded-md border border-border px-4 py-2 text-sm font-semibold text-foreground transition-colors hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring" onClick={() => toggleTelemetry(false)}>
					{t("settings.clearTelemetry")}
				</button>
			</div>

			<div id="cli" className={sectionClass}>
				<h2 className="mb-4 text-base font-semibold text-foreground">{t("settings.cliTitle")}</h2>
				<div className="flex flex-col gap-2">
					{(
						[
							[t("settings.initialize"), "brainiak init --password <pass>"],
							[t("settings.startApi"), "brainiak api --addr 127.0.0.1:7747"],
							[
								t("settings.storageMode"),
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
