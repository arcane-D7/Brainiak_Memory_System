import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { PageHead } from "../atoms/PageHead";
import { ConfirmDialog } from "../molecules/ConfirmDialog";
import { useDashboardStore } from "../stores/useDashboardStore";
import type {
	InstalledModelState,
	ModelCatalog,
	ModelCatalogEntry,
	ModelProgressEvent,
	ModelRecipe,
	ModelStack,
} from "../types";

function formatBytes(bytes: number): string {
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
	if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
	return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GiB`;
}

function requestId(prefix: string): string {
	const suffix = globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
	return `${prefix}-${suffix}`;
}

function Status({ label, value, color = "g" }: { label: string; value: boolean; color?: "g" | "r" }) {
	return <Bdg color={value ? color : "m"}>{label}: {value ? "yes" : "no"}</Bdg>;
}

function CapabilityBadges({ capabilities }: { capabilities: string[] }) {
	return (
		<div style={{ display: "flex", flexWrap: "wrap", gap: 5 }}>
			{capabilities.map((capability) => (
				<Bdg key={capability} color={capability === "embedding" ? "b" : capability === "generation" ? "a" : "p"}>
					{capability}
				</Bdg>
			))}
		</div>
	);
}

function RecipeDetails({ recipe }: { recipe: ModelRecipe }) {
	return (
		<div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(145px, 1fr))", gap: 8, marginTop: 10 }}>
			<Detail label="Runtime" value={recipe.runtime.name} />
			<Detail label="Format" value={recipe.format} />
			<Detail label="Providers" value={recipe.execution_providers.join(", ") || "provider-managed"} />
			<Detail label="Installed" value={formatBytes(recipe.installed.bytes)} />
			<Detail label="Peak RAM" value={formatBytes(recipe.peak_ram.bytes)} />
			<Detail label="Estimate" value={recipe.peak_ram.provenance} />
			<Detail label="Hardware" value={[recipe.hardware.cpu && "CPU", recipe.hardware.gpu && "GPU", recipe.hardware.npu && "NPU"].filter(Boolean).join(" / ") || "none declared"} />
			<Detail label="Test level" value={recipe.test_levels.join(", ") || "not tested"} />
		</div>
	);
}

function Detail({ label, value }: { label: string; value: string }) {
	return (
		<div style={{ borderLeft: "2px solid var(--border)", paddingLeft: 8, minWidth: 0 }}>
			<div style={{ color: "var(--t3)", fontSize: "0.64rem", textTransform: "uppercase", letterSpacing: "0.08em" }}>{label}</div>
			<div style={{ color: "var(--t2)", fontSize: "0.76rem", marginTop: 3, overflowWrap: "anywhere" }}>{value}</div>
		</div>
	);
}

function ModelCard({
	entry,
	installed,
	stack,
	sourceDir,
	licenseAccepted,
	allowModelDownload,
	busy,
	onInstall,
	onUpdate,
	onToggle,
	onRuntime,
	onBenchmark,
	onRemove,
}: {
	entry: ModelCatalogEntry;
	installed: InstalledModelState[];
	stack?: ModelStack;
	sourceDir: string;
	licenseAccepted: boolean;
	allowModelDownload: boolean;
	busy: string;
	onInstall: (modelId: string, recipe: ModelRecipe) => void;
	onUpdate: (modelId: string, recipe: ModelRecipe) => void;
	onToggle: (modelId: string, recipe: ModelRecipe, enabled: boolean) => void;
	onRuntime: (modelId: string, recipe: ModelRecipe, action: "load" | "unload") => void;
	onBenchmark: (modelId: string, recipe: ModelRecipe) => void;
	onRemove: (modelId: string, recipe: ModelRecipe) => void;
}) {
	const { descriptor } = entry;
	return (
		<article className="card" style={{ borderColor: "var(--border-hi)" }}>
			<div style={{ display: "flex", justifyContent: "space-between", gap: 14, alignItems: "flex-start", flexWrap: "wrap" }}>
				<div style={{ minWidth: 0, flex: 1 }}>
					<div style={{ display: "flex", alignItems: "center", gap: 9, flexWrap: "wrap" }}>
						<h2 style={{ margin: 0, fontSize: "1rem", color: "var(--t1)" }}>{descriptor.display_name}</h2>
						<Bdg color="m">{descriptor.publisher}</Bdg>
					</div>
					<div style={{ color: "var(--t3)", fontFamily: "'JetBrains Mono', monospace", fontSize: "0.7rem", marginTop: 4 }}>{descriptor.id}</div>
					<div style={{ marginTop: 9 }}><CapabilityBadges capabilities={descriptor.capabilities} /></div>
				</div>
				<div style={{ display: "flex", flexWrap: "wrap", gap: 5, justifyContent: "flex-end" }}>
					<Bdg color={descriptor.supports_code ? "c" : "m"}>code: {descriptor.supports_code ? "yes" : "no"}</Bdg>
					<Bdg color="a">license: {descriptor.license}</Bdg>
				</div>
			</div>

			<div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(170px, 1fr))", gap: 8, marginTop: 15 }}>
				<Detail label="Languages" value={descriptor.languages.join(", ") || "not declared"} />
				<Detail label="Context" value={descriptor.context_tokens ? `${descriptor.context_tokens.toLocaleString()} tokens` : "not declared"} />
				<Detail label="Dimensions" value={descriptor.supported_dimensions.join(", ") || "not applicable"} />
				<Detail label="Pooling / norm" value={`${descriptor.pooling ?? "n/a"} / ${descriptor.normalization ?? "n/a"}`} />
				<Detail label="Quantization" value={descriptor.quantization ?? "not declared"} />
				<Detail label="Test levels" value={descriptor.test_levels.join(", ") || "not tested"} />
			</div>

			{descriptor.limitations.length > 0 && (
				<div className="msg-info" style={{ marginTop: 12, fontSize: "0.74rem" }}>
					{descriptor.limitations.join(" ")}
				</div>
			)}

			<div style={{ marginTop: 14, display: "grid", gap: 9 }}>
				{entry.recipes.map((recipe) => {
					const state = installed.find((item) => item.model_id === descriptor.id && item.recipe_id === recipe.id);
					const binding = stack?.bindings.find((item) => item.model_id === descriptor.id);
					const key = `${descriptor.id}:${recipe.id}`;
					return (
						<div key={recipe.id} style={{ borderTop: "1px solid var(--border)", paddingTop: 11 }}>
							<div style={{ display: "flex", justifyContent: "space-between", gap: 12, alignItems: "center", flexWrap: "wrap" }}>
								<div style={{ minWidth: 0 }}>
									<strong style={{ color: "var(--t2)", fontSize: "0.8rem" }}>{recipe.id}</strong>
									<div style={{ color: "var(--t3)", fontSize: "0.68rem", marginTop: 3 }}>revision {recipe.revision}</div>
								</div>
								<div style={{ display: "flex", gap: 5, flexWrap: "wrap", justifyContent: "flex-end" }}>
									<Status label="installed" value={state?.installed === true} />
									<Status label="verified" value={state?.verified === true} />
									<Status label="enabled" value={state?.enabled === true} />
									<Status label="loaded" value={state?.loaded === true} />
									<Status label="active" value={state?.active === true} />
									<Status label="always-loaded" value={state?.always_loaded === true} />
									<Status label="stack" value={binding !== undefined} color="g" />
									{state?.failed && <Bdg color="r">failed: {state.failure_code ?? "unknown"}</Bdg>}
								</div>
							</div>
							<RecipeDetails recipe={recipe} />
							{binding && (
								<div style={{ color: "var(--t3)", fontSize: "0.7rem", marginTop: 8 }}>
									Role <Bdg color="b">{binding.role}</Bdg> policy <Bdg color="a">{binding.load_policy}</Bdg> provider {binding.execution_policy.preferred_provider ?? "auto"} data-flow <Bdg color={binding.data_flow === "remote_confirmed" ? "r" : "g"}>{binding.data_flow ?? "local_only"}</Bdg>
								</div>
							)}
							<div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 10 }}>
								{!state?.installed && recipe.format !== "remote_open_ai_compatible" && (
									<button type="button" className="btn" disabled={!sourceDir || !licenseAccepted || !allowModelDownload || busy === key} onClick={() => onInstall(descriptor.id, recipe)}>
										{busy === key ? "Installing..." : "Install"}
									</button>
								)}
								{state?.installed && (
									<button type="button" className="btn-ghost" disabled={busy === key} onClick={() => onToggle(descriptor.id, recipe, !state.enabled)}>
										{state.enabled ? "Disable" : "Enable"}
									</button>
								)}
								{state?.installed && state.enabled && (
									<>
										<button type="button" className="btn-ghost" disabled={busy === key} onClick={() => onRuntime(descriptor.id, recipe, "load")}>Load</button>
										<button type="button" className="btn-ghost" disabled={busy === key} onClick={() => onRuntime(descriptor.id, recipe, "unload")}>Unload</button>
									</>
								)}
								{state?.installed && recipe.format !== "remote_open_ai_compatible" && (
									<button type="button" className="btn-ghost" disabled={!sourceDir || !allowModelDownload || busy === key} onClick={() => onUpdate(descriptor.id, recipe)}>
										Update
									</button>
								)}
								{state?.installed && <button type="button" className="btn-ghost" disabled={busy === key} onClick={() => onBenchmark(descriptor.id, recipe)}>Benchmark</button>}
								{state?.installed && <button type="button" className="btn-danger" disabled={busy === key} onClick={() => onRemove(descriptor.id, recipe)}>Remove</button>}
							</div>
						</div>
					);
				})}
			</div>
		</article>
	);
}

export default function ModelManagementPage() {
	const workspaceId = useDashboardStore((state) => state.currentWorkspace);
	const [catalog, setCatalog] = useState<ModelCatalog | null>(null);
	const [installed, setInstalled] = useState<InstalledModelState[]>([]);
	const [stacks, setStacks] = useState<ModelStack[]>([]);
	const [benchmarkRuns, setBenchmarkRuns] = useState<Array<{
		id: string;
		model_id: string;
		recipe_id: string;
		role: string;
		provider: string;
		device: string;
		benchmark_revision: string;
		corpus_id: string;
		corpus_revision: string;
		synthetic: boolean;
		status: string;
		created_at: string;
	}>>([]);
	const [preview, setPreview] = useState<Record<string, unknown> | null>(null);
	const [sourceDir, setSourceDir] = useState("");
	const [licenseAccepted, setLicenseAccepted] = useState(false);
	const [allowModelDownload, setAllowModelDownload] = useState(false);
	const [loadConsent, setLoadConsent] = useState(false);
	const [ramBudget, setRamBudget] = useState("");
	const [diskBudget, setDiskBudget] = useState("");
	const [loading, setLoading] = useState(true);
	const [busy, setBusy] = useState("");
	const [error, setError] = useState("");
	const [progress, setProgress] = useState<ModelProgressEvent | null>(null);
	const [activeRequest, setActiveRequest] = useState("");
	const [removeTarget, setRemoveTarget] = useState<{ modelId: string; recipe: ModelRecipe } | null>(null);

	const refresh = useCallback(async () => {
		setLoading(true);
		try {
			const [catalogResult, installedResult, stackResult, benchmarkResult] = await Promise.all([
				api.models.catalog(),
				api.models.installed(),
				api.models.stacks(),
				api.models.benchmarks(),
			]);
			setCatalog(catalogResult);
			setInstalled(installedResult.models);
			setStacks(stackResult.stacks);
			setBenchmarkRuns(benchmarkResult.runs);
			setError("");
		} catch (loadError) {
			setError(String(loadError));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		refresh();
	}, [refresh]);

	useEffect(() => {
		if (!activeRequest) return;
		let stopped = false;
		const poll = async () => {
			try {
				const result = await api.models.progress(activeRequest);
				if (stopped) return;
				setProgress(result.event);
				if (result.event && ["model.install.verified", "model.install.failed", "model.stack.activated", "model.stack.activation.failed", "model.runtime.loaded", "model.runtime.unloaded", "model.benchmark.completed", "model.benchmark.failed"].includes(result.event.event_name)) {
					setActiveRequest("");
				}
			} catch {
				if (!stopped) setProgress(null);
			}
		};
		void poll();
		const timer = window.setInterval(() => void poll(), 1000);
		return () => {
			stopped = true;
			window.clearInterval(timer);
		};
	}, [activeRequest]);

	const run = async (key: string, operation: (id: string) => Promise<unknown>) => {
		const id = requestId(key);
		setBusy(key);
		setActiveRequest(id);
		setProgress(null);
		setError("");
		try {
			await operation(id);
			await refresh();
		} catch (operationError) {
			setError(String(operationError));
		} finally {
			setBusy("");
		}
	};

	const currentStack = stacks.find((stack) => stack.workspace_id === workspaceId);
	const numericBudget = (value: string) => (value.trim() ? Number(value) : undefined);

	const previewStack = () => {
		if (!workspaceId) {
			setError("Select a workspace before previewing a model stack.");
			return;
		}
		void run("stack-preview", async (id) => {
			const result = await api.models.previewStack({
				workspace_id: workspaceId,
				request_id: id,
				allow_model_download: allowModelDownload,
				load_consent: loadConsent,
				max_ram_bytes: numericBudget(ramBudget),
				max_disk_bytes: numericBudget(diskBudget),
			});
			setPreview(result);
		});
	};

	const activateStack = () => {
		if (!workspaceId) {
			setError("Select a workspace before activating a model stack.");
			return;
		}
		if (!loadConsent) {
			setError("Resident loading requires explicit load consent.");
			return;
		}
		void run("stack-activate", async (id) => {
			const result = await api.models.activateStack({
				workspace_id: workspaceId,
				request_id: id,
				allow_model_download: allowModelDownload,
				load_consent: true,
				max_ram_bytes: numericBudget(ramBudget),
				max_disk_bytes: numericBudget(diskBudget),
			});
			if (result.ok === false) setError(String(result.report ?? result.status ?? "Stack activation was rejected."));
		});
	};

	const deactivateStack = () => {
		if (!workspaceId) return;
		void run("stack-deactivate", (id) => api.models.deactivateStack({ workspace_id: workspaceId, request_id: id }));
	};

	return (
		<div className="page">
			<PageHead prefix="sys.04" title="Model Management" />
			{error && <div className="msg-err" role="alert">{error}</div>}
			{!workspaceId && <div className="msg-info">Select a workspace to manage resident roles and stack state.</div>}

			<section className="card" style={{ borderColor: "oklch(68% 0.12 152 / 0.45)" }}>
				<div style={{ display: "flex", justifyContent: "space-between", gap: 14, alignItems: "flex-start", flexWrap: "wrap" }}>
					<div>
						<div className="card-title" style={{ marginBottom: 5 }}>Stack control</div>
						<div style={{ color: "var(--t3)", fontSize: "0.74rem" }}>{currentStack ? `${currentStack.bindings.length} role bindings in ${currentStack.stack_id}` : "No persisted stack bindings for this workspace"}</div>
					</div>
					<div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap" }}>
						<Bdg color={currentStack?.active ? "g" : "m"}>active: {currentStack?.active ? "yes" : "no"}</Bdg>
						<button type="button" className="btn-ghost" disabled={!workspaceId || !!busy} onClick={deactivateStack}>Deactivate</button>
					</div>
				</div>
				<div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: 9, marginTop: 14 }}>
					<input className="field" placeholder="Local artifact source directory" aria-label="Local artifact source directory" value={sourceDir} onChange={(event) => setSourceDir(event.target.value)} />
					<input className="field" inputMode="numeric" placeholder="RAM budget bytes" aria-label="RAM budget bytes" value={ramBudget} onChange={(event) => setRamBudget(event.target.value)} />
					<input className="field" inputMode="numeric" placeholder="Disk budget bytes" aria-label="Disk budget bytes" value={diskBudget} onChange={(event) => setDiskBudget(event.target.value)} />
				</div>
				<div style={{ display: "flex", gap: 16, flexWrap: "wrap", marginTop: 11, color: "var(--t2)", fontSize: "0.75rem" }}>
					<label><input type="checkbox" checked={allowModelDownload} onChange={(event) => setAllowModelDownload(event.target.checked)} /> Allow model download</label>
					<label><input type="checkbox" checked={licenseAccepted} onChange={(event) => setLicenseAccepted(event.target.checked)} /> Accept model license</label>
					<label><input type="checkbox" checked={loadConsent} onChange={(event) => setLoadConsent(event.target.checked)} /> Consent to resident loading</label>
				</div>
				<div style={{ display: "flex", gap: 7, flexWrap: "wrap", marginTop: 13 }}>
					<button type="button" className="btn" disabled={!workspaceId || !!busy} onClick={previewStack}>Preview admission</button>
					<button type="button" className="btn" disabled={!workspaceId || !loadConsent || !!busy} onClick={activateStack}>Activate stack</button>
				</div>
				{preview && (
					<pre style={{ margin: "14px 0 0", padding: 11, overflow: "auto", background: "var(--bg2)", border: "1px solid var(--border)", color: "var(--t2)", fontSize: "0.7rem", whiteSpace: "pre-wrap" }}>
						{JSON.stringify(preview, null, 2)}
					</pre>
				)}
			</section>

			{progress && (
				<div className={progress.error_code ? "msg-err" : "msg-info"} role="status" style={{ display: "flex", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
					<span>{progress.status}{progress.role ? ` / ${progress.role}` : ""}{progress.provider ? ` / ${progress.provider}` : ""}{progress.device ? ` / ${progress.device}` : ""}</span>
					<span>{progress.percentage != null ? `${progress.percentage}%` : `event ${progress.sequence}`}{progress.error_code ? ` · ${progress.error_code}` : ""}</span>
				</div>
			)}

			{loading && <div className="msg-info">Loading model catalog...</div>}
			{catalog && catalog.entries.map((entry) => (
				<ModelCard
					key={entry.descriptor.id}
					entry={entry}
					installed={installed}
					stack={currentStack}
					sourceDir={sourceDir}
					licenseAccepted={licenseAccepted}
					allowModelDownload={allowModelDownload}
					busy={busy}
					onInstall={(modelId, recipe) => void run(`${modelId}:${recipe.id}`, (id) => api.models.install(modelId, { recipe_id: recipe.id, request_id: id, source_dir: sourceDir, license_accepted: licenseAccepted, download_consented: allowModelDownload }))}
					onUpdate={(modelId, recipe) => void run(`${modelId}:${recipe.id}`, (id) => api.models.update(modelId, { recipe_id: recipe.id, request_id: id, source_dir: sourceDir, license_accepted: licenseAccepted, download_consented: allowModelDownload }))}
					onToggle={(modelId, recipe, enabled) => void run(`${modelId}:${recipe.id}`, (id) => api.models.setEnabled(modelId, enabled, { recipe_id: recipe.id, request_id: id }))}
					onRuntime={(modelId, recipe, action) => {
						if (!workspaceId) {
							setError("Select a workspace before changing runtime state.");
							return;
						}
						void run(`${modelId}:${recipe.id}`, (id) => api.models.runtime(modelId, action, { recipe_id: recipe.id, request_id: id, workspace_id: workspaceId }));
					}}
					onBenchmark={(modelId, recipe) => void run(`${modelId}:${recipe.id}`, async (id) => {
						const result = await api.models.benchmark(modelId, { recipe_id: recipe.id, request_id: id, workspace_id: workspaceId });
						if (result.ok === false) setError(String(result.detail ?? result.failure_code ?? "Benchmark unavailable"));
					})}
					onRemove={(modelId, recipe) => setRemoveTarget({ modelId, recipe })}
				/>
			))}
			{catalog && catalog.entries.length === 0 && <div className="card" style={{ textAlign: "center", color: "var(--t3)" }}>No catalog entries available.</div>}
			{benchmarkRuns.length > 0 && (
				<section className="card" style={{ marginTop: 16 }}>
					<div className="card-title">Benchmark evidence</div>
					<div style={{ overflowX: "auto" }}>
						<table className="tbl">
							<thead><tr><th scope="col">Model / recipe</th><th scope="col">Role</th><th scope="col">Provider / device</th><th scope="col">Corpus</th><th scope="col">Status</th><th scope="col">Date</th></tr></thead>
							<tbody>{benchmarkRuns.map((run) => <tr key={run.id}><td><code>{run.model_id} / {run.recipe_id}</code></td><td>{run.role}</td><td>{run.provider} / {run.device}</td><td>{run.corpus_id}@{run.corpus_revision}{run.synthetic ? " (synthetic)" : ""}</td><td><Bdg color={run.status === "production_recommended" ? "g" : run.status === "failed" ? "r" : "a"}>{run.status}</Bdg></td><td>{new Date(run.created_at).toLocaleString()}</td></tr>)}</tbody>
						</table>
					</div>
				</section>
			)}
			{removeTarget && (
				<ConfirmDialog
					title="Remove model installation"
					message={`Remove ${removeTarget.modelId} (${removeTarget.recipe.id}) and its verified local state?`}
					confirmLabel="Remove"
					variant="danger"
					onCancel={() => setRemoveTarget(null)}
					onConfirm={() => {
						const target = removeTarget;
						setRemoveTarget(null);
						void run(`${target.modelId}:${target.recipe.id}`, (id) => api.models.remove(target.modelId, { recipe_id: target.recipe.id, request_id: id, workspace_id: workspaceId || undefined, confirm: true, confirm_deactivation: true }));
					}}
				/>
			)}
		</div>
	);
}
