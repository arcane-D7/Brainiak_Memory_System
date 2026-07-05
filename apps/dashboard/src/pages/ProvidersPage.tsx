import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import type { Provider } from "../types";

export default function ProvidersPage() {
	const [providers, setProviders] = useState<Provider[]>([]);
	const [loading, setLoading] = useState(false);
	const [error, setError] = useState("");
	const [showDelete, setShowDelete] = useState<string | null>(null);
	const [form, setForm] = useState({
		id: "",
		kind: "open_ai_compatible",
		base_url: "",
		api_key_env: "",
		default_model: "",
	});
	const [testing, setTesting] = useState<Record<string, string>>({});

	const load = useCallback(() => {
		setLoading(true);
		api.providers
			.list()
			.then((d: unknown) => setProviders(d as Provider[]))
			.catch((e) => setError(String(e)))
			.finally(() => setLoading(false));
	}, []);
	useEffect(() => {
		load();
	}, [load]);

	const add = async () => {
		try {
			const body: Record<string, unknown> = {
				id: form.id,
				kind: form.kind,
				base_url: form.base_url,
				chat_path: "",
				models_path: null,
				supports_tool_calls: true,
				supports_streaming: false,
				supports_json_mode: false,
				extra_headers: [],
				created_at: new Date().toISOString(),
			};
			if (form.api_key_env) body.api_key_secret_ref = `env:${form.api_key_env}`;
			if (form.default_model) body.default_model = form.default_model;
			await api.providers.add(body);
			setForm({
				id: "",
				kind: "open_ai_compatible",
				base_url: "",
				api_key_env: "",
				default_model: "",
			});
			load();
		} catch (e) {
			setError(String(e));
		}
	};

	const test = async (id: string) => {
		setTesting((t) => ({ ...t, [id]: "testing..." }));
		try {
			const result = await api.providers.test(id);
			setTesting((t) => ({
				...t,
				[id]: result.ok ? "online" : `${result.message}`,
			}));
		} catch (e) {
			setTesting((t) => ({ ...t, [id]: `error: ${e}` }));
		}
	};

	const remove = async (id: string) => {
		try {
			await api.providers.delete(id);
			load();
		} catch (e) {
			setError(String(e));
		}
	};

	return (
		<div className="page">
			<PageHead prefix="sys.03" title="Model Providers" />
			{error && <div className="msg-err">{error}</div>}
			<div className="card">
				<div className="card-title">Register Provider</div>
				<div className="fg2" style={{ marginBottom: 10 }}>
					<input
						className="field"
						placeholder="Provider ID"
						value={form.id}
						onChange={(e) => setForm({ ...form, id: e.target.value })}
					/>
					<select
						className="field"
						value={form.kind}
						onChange={(e) => setForm({ ...form, kind: e.target.value })}
					>
						<option value="open_ai_compatible">OpenAI Compatible</option>
						<option value="nvidia_nim">NVIDIA NIM</option>
						<option value="open_router">OpenRouter</option>
						<option value="ollama_http">Ollama HTTP</option>
						<option value="vllm">vLLM</option>
						<option value="tgi">TGI</option>
						<option value="custom_http">Custom HTTP</option>
					</select>
					<input
						className="field"
						placeholder="Base URL"
						value={form.base_url}
						onChange={(e) => setForm({ ...form, base_url: e.target.value })}
					/>
					<input
						className="field"
						placeholder="API key env var (e.g. OPENAI_API_KEY)"
						value={form.api_key_env}
						onChange={(e) => setForm({ ...form, api_key_env: e.target.value })}
					/>
					<input
						className="field"
						placeholder="Default model (optional)"
						value={form.default_model}
						onChange={(e) =>
							setForm({ ...form, default_model: e.target.value })
						}
					/>
				</div>
				<button type="button" className="btn" onClick={add}>
					Add Provider
				</button>
			</div>
			{loading && <div className="msg-info">Loading providers…</div>}
			{providers.length > 0 && (
				<table className="tbl">
					<thead>
						<tr>
							<th scope="col">ID</th>
							<th scope="col">Kind</th>
							<th scope="col">Base URL</th>
							<th scope="col">Model</th>
							<th scope="col"></th>
						</tr>
					</thead>
					<tbody>
						{providers.map((p) => (
							<tr key={p.id}>
								<td>
									<code>{p.id}</code>
								</td>
								<td>
									<Bdg color="a">{String(p.kind ?? "")}</Bdg>
								</td>
								<td
									style={{
										color: "var(--t3)",
										fontFamily: "'JetBrains Mono', monospace",
										fontSize: "0.76rem",
									}}
								>
									{p.base_url}
								</td>
								<td style={{ color: "var(--t3)" }}>{p.default_model ?? "—"}</td>
								<td style={{ textAlign: "right" }}>
									<div
										style={{
											display: "flex",
											gap: 8,
											justifyContent: "flex-end",
											alignItems: "center",
										}}
									>
										{testing[p.id] && (
											<span
												style={{
													fontSize: "0.75rem",
													fontFamily: "'JetBrains Mono', monospace",
													color: testing[p.id].startsWith("online")
														? "var(--accent)"
														: "var(--danger)",
												}}
											>
												{testing[p.id]}
											</span>
										)}
										<button
											type="button"
											className="btn-ghost"
											onClick={() => test(p.id)}
										>
											Test
										</button>
										<button
											type="button"
											className="btn-danger"
											onClick={() => remove(p.id)}
										>
											Delete
										</button>
									</div>
								</td>
							</tr>
						))}
					</tbody>
				</table>
			)}
			{showDelete && (
				<ConfirmDialog
					title="Delete Provider"
					message={`Permanently delete provider "${providers.find((p) => p.id === showDelete)?.id ?? showDelete}"? This cannot be undone.`}
					confirmLabel="Delete"
					variant="danger"
					onConfirm={() => {
						remove(showDelete);
						setShowDelete(null);
					}}
					onCancel={() => setShowDelete(null)}
				/>
			)}
		</div>
	);
}
