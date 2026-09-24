import { useEffect, useState } from "react";
import { cn } from "@/lib/utils";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";

function passwordStrength(pw: string): { score: number; label: string; color: string } {
	if (!pw) return { score: 0, label: "", color: "var(--border)" };
	let score = 0;
	if (pw.length >= 8) score++;
	if (pw.length >= 12) score++;
	if (/[A-Z]/.test(pw)) score++;
	if (/[0-9]/.test(pw)) score++;
	if (/[^A-Za-z0-9]/.test(pw)) score++;
	const labels = ["Very Weak", "Weak", "Fair", "Good", "Strong"];
	const colors = ["var(--err)", "var(--err)", "var(--warn)", "var(--warn)", "var(--ok)"];
	return { score, label: labels[score - 1] || "Very Weak", color: colors[score - 1] || "var(--err)" };
}

export default function SecurityPage() {
	const [curPwd, setCurPwd] = useState("");
	const [newPwd, setNewPwd] = useState("");
	const [pwdMsg, setPwdMsg] = useState("");
	const [loading, setLoading] = useState(false);
	const [pwdSet, setPwdSet] = useState(false);
	const [showPassword, setShowPassword] = useState(false);

	useEffect(() => {
		api.settings
			.get()
			.then((s) => {
				setPwdSet((s as { password_set?: boolean }).password_set ?? false);
			})
			.catch(() => {});
	}, []);

	const savePassword = async () => {
		if (!newPwd) {
			setPwdMsg("New password cannot be empty.");
			return;
		}
		setLoading(true);
		try {
			await api.settings.save({
				new_password: newPwd,
				current_password: curPwd,
			});
			setPwdMsg("Password updated ✓");
			setCurPwd("");
			setNewPwd("");
			setPwdSet(true);
			setTimeout(() => setPwdMsg(""), 3000);
		} catch (e) {
			setPwdMsg(`Error: ${e}`);
		} finally {
			setLoading(false);
		}
	};

	return (
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.10" title="Security" />
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">
					API Password {pwdSet && <Bdg c="g">Set</Bdg>}
				</div>
				<p className="text-[var(--t3)] text-[0.82rem] mb-3">
					Protects the API server with a password. Required on startup when set.
				</p>
				<div className="grid grid-cols-2 gap-[9px] mb-2.5" >
					{pwdSet && (
						<input
							className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
							type="password"
							placeholder="Current password"
							value={curPwd}
							onChange={(e) => setCurPwd(e.target.value)}
						/>
					)}
					<div className="flex gap-1">
						<input
							className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
							type={showPassword ? "text" : "password"}
							placeholder="New password"
							value={newPwd}
							onChange={(e) => setNewPwd(e.target.value)}
						/>
						<button
type="button"
onClick={() => setShowPassword(!showPassword)} className="bg-transparent border rounded text-muted-foreground cursor-pointer text-[0.8rem] px-2.5 py-0 whitespace-nowrap">
							{showPassword ? "Hide" : "Show"}
						</button>
					</div>
					{newPwd && (() => {
						const strength = passwordStrength(newPwd);
						return (
							<div className="mt-1">
								<div className="h-[4px] bg-[var(--border)] rounded-sm overflow-hidden">
									<div
										style={{
											width: `${(strength.score / 5) * 100}%`,
											height: "100%",
											background: strength.color,
											borderRadius: 2,
											transition: "width 0.2s, background 0.2s",
										}}
									/>
								</div>
								<span className="text-xs text-[var(--t3)]">
									{strength.label}
								</span>
							</div>
						);
					})()}
				</div>
				<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={savePassword} disabled={loading}>
					{loading ? "Loading…" : pwdSet ? "Change Password" : "Set Password"}
				</button>
				{pwdMsg && (
					<div
className={cn(`msg-${pwdMsg.startsWith("Error") ? "err" : "ok"}`, "mt-2")}  >
						{pwdMsg}
					</div>
				)}
			</div>
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Policy Levels</div>
				<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
					<thead>
						<tr>
							<th>Level</th>
							<th>Default Action</th>
							<th>Scope</th>
						</tr>
					</thead>
					<tbody>
						{(
							[
								["0", "Allow", "Public read-only operations"],
								["1", "Allow", "Workspace read operations"],
								["2", "Ask", "File writes with preview"],
								["3", "Allowlist", "Tool calls require allowlist"],
								["4", "Ask / Deny", "Sensitive data access"],
								["5", "Deny", "Credential / secret file access"],
							] as [string, string, string][]
						).map(([lvl, action, desc]) => (
							<tr key={lvl}>
								<td>
									<Bdg c="p">{lvl}</Bdg>
								</td>
								<td>{action}</td>
								<td className="text-[var(--t3)]">{desc}</td>
							</tr>
						))}
					</tbody>
				</table>
			</div>
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Always Protected Paths</div>
				<div className="flex gap-1.5 flex-wrap mt-1">
					{[
						".env",
						".ssh",
						".aws/credentials",
						"id_rsa",
						"id_ed25519",
						"secrets/",
						"*.pem",
						"*.key",
					].map((p) => (
						<code key={p}>{p}</code>
					))}
				</div>
			</div>
		</div>
	);
}
