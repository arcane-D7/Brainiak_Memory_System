import { useCallback, useEffect, useState } from "react";
import { cn } from "@/lib/utils";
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
		<div className="flex flex-wrap gap-[5px]">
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
		<div className="grid grid-cols-[repeat(auto-fit,minmax(145px,1fr))] gap-2 mt-2.5">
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
		<div className="border-l-2 pl-2 min-w-[0px]">
			<div className="text-[var(--t3)] text-[0.64rem] uppercase tracking-[0.08em]">{label}</div>
			<div className="text-muted-foreground text-[0.76rem] mt-[3px] wrap-anywhere">{value}</div>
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
		<article className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] border-[var(--border-hi)]" >
			<div className="flex justify-between gap-3.5 items-start flex-wrap">
				<div className="min-w-[0px] flex-1">
					<div className="flex items-center gap-[9px] flex-wrap">
						<h2 className="m-0 text-base text-foreground">{descriptor.display_name}</h2>
						<Bdg color="m">{descriptor.publisher}</Bdg>
					</div>
					<div className="text-[var(--t3)] font-mono text-[0.7rem] mt-1">{descriptor.id}</div>
					<div className="mt-[9px]"><CapabilityBadges capabilities={descriptor.capabilities} /></div>
				</div>
				<div className="flex flex-wrap gap-[5px] justify-end">
					<Bdg color={descriptor.supports_code ? "c" : "m"}>code: {descriptor.supports_code ? "yes" : "no"}</Bdg>
					<Bdg color="a">license: {descriptor.license}</Bdg>
				</div>
			</div>

			<div className="grid grid-cols-[repeat(auto-fit,minmax(170px,1fr))] gap-2 mt-[15px]">
				<Detail label="Languages" value={descriptor.languages.join(", ") || "not declared"} />
				<Detail label="Context" value={descriptor.context_tokens ? `${descriptor.context_tokens.toLocaleString()} tokens` : "not declared"} />
				<Detail label="Dimensions" value={descriptor.supported_dimensions.join(", ") || "not applicable"} />
				<Detail label="Pooling / norm" value={`${descriptor.pooling ?? "n/a"} / ${descriptor.normalization ?? "n/a"}`} />
				<Detail label="Quantization" value={descriptor.quantization ?? "not declared"} />
				<Detail label="Test levels" value={descriptor.test_levels.join(", ") || "not tested"} />
			</div>

			{descriptor.limitations.length > 0 && (
				<div className="msg-info mt-3 text-[0.74rem]" >
					{descriptor.limitations.join(" ")}
				</div>
			)}

			<div className="mt-3.5 grid gap-[9px]">
				{entry.recipes.map((recipe) => {
					const state = installed.find((item) => item.model_id === descriptor.id && item.recipe_id === recipe.id);
					const binding = stack?.bindings.find((item) => item.model_id === descriptor.id);
					const key = `${descriptor.id}:${recipe.id}`;
					return (
						<div key={recipe.id} className="border-t pt-[11px]">
							<div className="flex justify-between gap-3 items-center flex-wrap">
								<div className="min-w-[0px]">
									<strong className="text-muted-foreground text-[0.8rem]">{recipe.id}</strong>
									<div className="text-[var(--t3)] text-[0.68rem] mt-[3px]">revision {recipe.revision}</div>
								</div>
								<div className="flex gap-[5px] flex-wrap justify-end">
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
								<div className="text-[var(--t3)] text-[0.7rem] mt-2">
									Role <Bdg color="b">{binding.role}</Bdg> policy <Bdg color="a">{binding.load_policy}</Bdg> provider {binding.execution_policy.preferred_provider ?? "auto"} data-flow <Bdg color={binding.data_flow === "remote_confirmed" ? "r" : "g"}>{binding.data_flow ?? "local_only"}</Bdg>
								</div>
							)}
							<div className="flex gap-1.5 flex-wrap mt-2.5">
								{!state?.installed && recipe.format !== "remote_open_ai_compatible" && (
									<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" disabled={!sourceDir || !licenseAccepted || !allowModelDownload || busy === key} onClick={() => onInstall(descriptor.id, recipe)}>
										{busy === key ? "Installing..." : "Install"}
									</button>
								)}
								{state?.installed && (
									<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" disabled={busy === key} onClick={() => onToggle(descriptor.id, recipe, !state.enabled)}>
										{state.enabled ? "Disable" : "Enable"}
									</button>
								)}
								{state?.installed && state.enabled && (
									<>
										<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" disabled={busy === key} onClick={() => onRuntime(descriptor.id, recipe, "load")}>Load</button>
										<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" disabled={busy === key} onClick={() => onRuntime(descriptor.id, recipe, "unload")}>Unload</button>
									</>
								)}
								{state?.installed && recipe.format !== "remote_open_ai_compatible" && (
									<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" disabled={!sourceDir || !allowModelDownload || busy === key} onClick={() => onUpdate(descriptor.id, recipe)}>
										Update
									</button>
								)}
								{state?.installed && <button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" disabled={busy === key} onClick={() => onBenchmark(descriptor.id, recipe)}>Benchmark</button>}
								{state?.installed && <button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--danger)] border border-[color-mix(in_oklch,var(--danger)_35%,transparent)] transition-colors duration-150 hover:bg-[color-mix(in_oklch,var(--danger)_10%,transparent)] hover:border-[var(--danger)]" disabled={busy === key} onClick={() => onRemove(descriptor.id, recipe)}>Remove</button>}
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
		<div className="animate-[fadein_0.22s_ease-out]">
			<PageHead prefix="sys.04" title="Model Management" />
			{error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5" role="alert">{error}</div>}
			{!workspaceId && <div className="msg-info">Select a workspace to manage resident roles and stack state.</div>}

			<section className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] border-[oklch(68% 0.12 152 / 0.45)]" >
				<div className="flex justify-between gap-3.5 items-start flex-wrap">
					<div>
						<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)] mb-[5px]" >Stack control</div>
						<div className="text-[var(--t3)] text-[0.74rem]">{currentStack ? `${currentStack.bindings.length} role bindings in ${currentStack.stack_id}` : "No persisted stack bindings for this workspace"}</div>
					</div>
					<div className="flex gap-1.5 items-center flex-wrap">
						<Bdg color={currentStack?.active ? "g" : "m"}>active: {currentStack?.active ? "yes" : "no"}</Bdg>
						<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" disabled={!workspaceId || !!busy} onClick={deactivateStack}>Deactivate</button>
					</div>
				</div>
				<div className="grid grid-cols-[repeat(auto-fit,minmax(180px,1fr))] gap-[9px] mt-3.5">
					<input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" placeholder="Local artifact source directory" aria-label="Local artifact source directory" value={sourceDir} onChange={(event) => setSourceDir(event.target.value)} />
					<input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" inputMode="numeric" placeholder="RAM budget bytes" aria-label="RAM budget bytes" value={ramBudget} onChange={(event) => setRamBudget(event.target.value)} />
					<input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" inputMode="numeric" placeholder="Disk budget bytes" aria-label="Disk budget bytes" value={diskBudget} onChange={(event) => setDiskBudget(event.target.value)} />
				</div>
				<div className="flex gap-4 flex-wrap mt-[11px] text-muted-foreground text-xs">
					<label><input type="checkbox" checked={allowModelDownload} onChange={(event) => setAllowModelDownload(event.target.checked)} /> Allow model download</label>
					<label><input type="checkbox" checked={licenseAccepted} onChange={(event) => setLicenseAccepted(event.target.checked)} /> Accept model license</label>
					<label><input type="checkbox" checked={loadConsent} onChange={(event) => setLoadConsent(event.target.checked)} /> Consent to resident loading</label>
				</div>
				<div className="flex gap-[7px] flex-wrap mt-[13px]">
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" disabled={!workspaceId || !!busy} onClick={previewStack}>Preview admission</button>
					<button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" disabled={!workspaceId || !loadConsent || !!busy} onClick={activateStack}>Activate stack</button>
				</div>
				{preview && (
					<pre className="mt-3.5 mr-0 ml-0 mb-0 p-[11px] overflow-auto bg-[var(--bg2)] border text-muted-foreground text-[0.7rem] whitespace-pre-wrap">
						{JSON.stringify(preview, null, 2)}
					</pre>
				)}
			</section>

			{progress && (
				<div className={cn(progress.error_code ? "msg-err" : "msg-info", "flex justify-between gap-3 flex-wrap")} role="status" >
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
			{catalog && catalog.entries.length === 0 && <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] text-center text-[var(--t3)]" >No catalog entries available.</div>}
			{benchmarkRuns.length > 0 && (
				<section className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-4" >
					<div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">Benchmark evidence</div>
					<div className="overflow-x-auto">
						<table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
