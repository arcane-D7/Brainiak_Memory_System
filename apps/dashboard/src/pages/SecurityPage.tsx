import { useEffect, useState } from "react";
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
		<div className="page">
			<PageHead prefix="sys.10" title="Security" />
			<div className="card">
				<div className="card-title">
					API Password {pwdSet && <Bdg c="g">Set</Bdg>}
				</div>
				<p
					style={{ color: "var(--t3)", fontSize: "0.82rem", marginBottom: 12 }}
				>
					Protects the API server with a password. Required on startup when set.
				</p>
				<div className="fg2" style={{ marginBottom: 10 }}>
					{pwdSet && (
						<input
							className="field"
							type="password"
							placeholder="Current password"
							value={curPwd}
							onChange={(e) => setCurPwd(e.target.value)}
						/>
					)}
					<div style={{ display: "flex", gap: 4 }}>
						<input
							className="field"
							type={showPassword ? "text" : "password"}
							placeholder="New password"
							value={newPwd}
							onChange={(e) => setNewPwd(e.target.value)}
						/>
						<button
							type="button"
							onClick={() => setShowPassword(!showPassword)}
							style={{
								background: "none",
								border: "1px solid var(--border)",
								borderRadius: 4,
								color: "var(--t2)",
								cursor: "pointer",
								fontSize: "0.8rem",
								padding: "0 10px",
								whiteSpace: "nowrap",
							}}
						>
							{showPassword ? "Hide" : "Show"}
						</button>
					</div>
					{newPwd && (() => {
						const strength = passwordStrength(newPwd);
						return (
							<div style={{ marginTop: 4 }}>
								<div
									style={{
										height: 4,
										background: "var(--border)",
										borderRadius: 2,
										overflow: "hidden",
									}}
								>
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
								<span style={{ fontSize: "0.75rem", color: "var(--t3)" }}>
									{strength.label}
								</span>
							</div>
						);
					})()}
				</div>
				<button type="button" className="btn" onClick={savePassword} disabled={loading}>
					{loading ? "Loading…" : pwdSet ? "Change Password" : "Set Password"}
				</button>
				{pwdMsg && (
					<div
						className={`msg-${pwdMsg.startsWith("Error") ? "err" : "ok"}`}
						style={{ marginTop: 8 }}
					>
						{pwdMsg}
					</div>
				)}
			</div>
			<div className="card">
				<div className="card-title">Policy Levels</div>
				<table className="tbl">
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
								<td style={{ color: "var(--t3)" }}>{desc}</td>
							</tr>
						))}
					</tbody>
				</table>
			</div>
			<div className="card">
				<div className="card-title">Always Protected Paths</div>
				<div
					style={{
						display: "flex",
						gap: "6px 10px",
						flexWrap: "wrap",
						marginTop: 4,
					}}
				>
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
