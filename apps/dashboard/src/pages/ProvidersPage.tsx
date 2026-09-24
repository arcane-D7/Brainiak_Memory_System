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
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.03" title="Model Providers" />
			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}
			<div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
				<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Register Provider</div>
				<div className="grid grid-cols-2 gap-[9px] mb-2.5" >
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						placeholder="Provider ID"
						value={form.id}
						onChange={(e) => setForm({ ...form, id: e.target.value })}
					/>
					<select
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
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
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						placeholder="Base URL"
						value={form.base_url}
						onChange={(e) => setForm({ ...form, base_url: e.target.value })}
					/>
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						placeholder="API key env var (e.g. OPENAI_API_KEY)"
						value={form.api_key_env}
						onChange={(e) => setForm({ ...form, api_key_env: e.target.value })}
					/>
					<input
						className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
						placeholder="Default model (optional)"
						value={form.default_model}
						onChange={(e) =>
							setForm({ ...form, default_model: e.target.value })
						}
					/>
				</div>
				<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={add}>
					Add Provider
				</button>
			</div>
			{loading && <div className="msg-info">Loading providers…</div>}
			{providers.length > 0 && (
				<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
								<td className="text-[var(--t3)] font-mono text-[0.76rem]">
									{p.base_url}
								</td>
								<td className="text-[var(--t3)]">{p.default_model ?? "—"}</td>
								<td className="text-right">
									<div className="flex gap-2 justify-end items-center">
										{testing[p.id] && (
											<span
												className={`font-mono text-[0.75rem]${testing[p.id].startsWith("online") ? "text-primary" : "text-destructive"}`}
											>
												{testing[p.id]}
											</span>
										)}
										<button
											type="button"
											className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed"
											onClick={() => test(p.id)}
										>
											Test
										</button>
										<button
											type="button"
											className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--danger)] border border-[color-mix(in_oklch,var(--danger)_35%,transparent)] transition-colors duration-150 hover:bg-[color-mix(in_oklch,var(--danger)_10%,transparent)] hover:border-[var(--danger)]"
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
