import { useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";

export default function SecurityPage() {
	const [curPwd, setCurPwd] = useState("");
	const [newPwd, setNewPwd] = useState("");
	const [pwdMsg, setPwdMsg] = useState("");
	const [pwdSet, setPwdSet] = useState(false);

import { useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";

export default function SecurityPage() {
	const [curPwd, setCurPwd] = useState("");
	const [newPwd, setNewPwd] = useState("");
	const [pwdMsg, setPwdMsg] = useState("");
	const [pwdSet, setPwdSet] = useState(false);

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
					<input
						className="field"
						type="password"
						placeholder="New password"
						value={newPwd}
						onChange={(e) => setNewPwd(e.target.value)}
					/>
				</div>
				<button type="button" className="btn" onClick={savePassword}>
					{pwdSet ? "Change Password" : "Set Password"}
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
