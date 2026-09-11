//! model_control handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------

#[derive(serde::Deserialize)]
pub(crate) struct ModelRecommendationQuery {
    #[serde(default = "default_model_role")]
    role: BrainiakRole,
    #[serde(default = "default_model_preset")]
    preset: ModelPreset,
    #[serde(default)]
    max_ram_bytes: Option<u64>,
    #[serde(default)]
    max_disk_bytes: Option<u64>,
    #[serde(default)]
    prefer_accelerator: AcceleratorPreference,
    #[serde(default)]
    local_only: bool,
}

pub(crate) fn default_model_role() -> BrainiakRole {
    BrainiakRole::Embedding
}

pub(crate) fn default_model_preset() -> ModelPreset {
    ModelPreset::BalancedLocal
}

pub(crate) async fn model_catalog() -> ApiResult<Value> {
    Ok(Json(serde_json::to_value(default_model_catalog())?))
}

pub(crate) async fn model_catalog_entry(Path(model_id): Path<String>) -> ApiResult<Value> {
    let catalog = default_model_catalog();
    let entry = catalog
        .entries
        .into_iter()
        .find(|entry| entry.descriptor.id == model_id)
        .ok_or_else(|| anyhow::anyhow!("model not found: {model_id}"))?;
    Ok(Json(serde_json::to_value(entry)?))
}

pub(crate) async fn installed_models(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let states = storage.list_installed_model_states()?;
    let managers = state.stack_managers.lock().await;
    let models = states
        .into_iter()
        .map(|model| {
            let runtime = managers.values().find_map(|manager| {
                manager.snapshot().roles.into_iter().find(|role| {
                    role.binding.model_id == model.model_id
                        && role.request.recipe.id == model.recipe_id
                })
            });
            let mut value = serde_json::to_value(&model).unwrap_or_else(|_| json!({}));
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "loaded".to_string(),
                    json!(runtime.as_ref().is_some_and(|role| role.runtime.loaded)),
                );
                object.insert(
                    "active".to_string(),
                    json!(runtime.as_ref().is_some_and(|role| role.runtime.loaded)),
                );
                object.insert(
                    "always_loaded".to_string(),
                    json!(runtime.as_ref().is_some_and(|role| {
                        role.binding.load_policy == LoadPolicy::AlwaysLoaded
                    })),
                );
            }
            value
        })
        .collect::<Vec<_>>();
    Ok(Json(serde_json::json!({
        "models": models,
        "count": models.len(),
    })))
}

pub(crate) async fn model_recommendations(
    Query(query): Query<ModelRecommendationQuery>,
) -> ApiResult<Value> {
    let profile = SystemHardwareProfiler.profile();
    let request = RecommendationRequest {
        role: query.role,
        preset: query.preset,
        max_ram_bytes: query.max_ram_bytes,
        max_disk_bytes: query.max_disk_bytes,
        prefer_accelerator: query.prefer_accelerator,
        local_only: query.local_only,
    };
    let result = recommend_models(&default_model_catalog(), &profile, &request);
    Ok(Json(serde_json::json!({
        "hardware": profile,
        "recommendation": result,
    })))
}

pub(crate) async fn model_benchmark_runs(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let runs = storage.list_model_benchmark_runs()?;
    Ok(Json(json!({
        "runs": runs,
        "count": runs.len(),
    })))
}

#[derive(serde::Deserialize)]
pub(crate) struct PromoteBenchmarkRequest {
    request_id: String,
    status: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(serde::Deserialize)]
pub(crate) struct RecordBenchmarkRequest {
    request_id: String,
    record: brainiak_bench::BenchmarkRecord,
    #[serde(default = "default_benchmark_status")]
    status: String,
}

pub(crate) fn default_benchmark_status() -> String {
    "benchmarked".to_string()
}

/// Persists a measured benchmark record through the validated bench path.
///
/// This is how live device measurements (llama.cpp, ONNX, OpenVINO) enter the
/// evidence store: the record is validated for identity completeness and its
/// status is checked against the synthetic/quality guards, so a synthetic
/// measurement can never be recorded as device-certified. Records carry the
/// full environment (model, revision, recipe, role, runtime, provider,
/// device, driver, corpus) required by the certification matrix.
pub(crate) async fn record_model_benchmark(
    State(state): State<SharedState>,
    Json(request): Json<RecordBenchmarkRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let storage = state.get_storage()?;
    let run_id = format!(
        "bench-{}-{}",
        request.record.environment.recipe_id,
        Uuid::new_v4().simple()
    );
    brainiak_bench::persist_record(
        &storage,
        &run_id,
        &request.record,
        request.status.clone(),
        Utc::now().to_rfc3339(),
    )
    .map_err(|error| anyhow::anyhow!(error))?;
    audit_model_event(
        &storage,
        "model.benchmark.record",
        &request.record.environment.corpus_id,
        &request.record.environment.model_id,
        &request.record.environment.recipe_id,
        &request.request_id,
    );
    Ok(Json(json!({
        "ok": true,
        "request_id": request.request_id,
        "run_id": run_id,
        "status": request.status,
        "synthetic": request.record.environment.synthetic,
    })))
}

/// Promotes (or demotes) a persisted benchmark run to an explicit status.
/// Evidence is re-validated through the bench crate: synthetic records can
/// never reach `device_certified`/`production_recommended`, and promotion is
/// exclusive per model/recipe (older runs become `superseded`). Every
/// transition is audited.
pub(crate) async fn promote_model_benchmark(
    State(state): State<SharedState>,
    Path(run_id): Path<String>,
    Json(request): Json<PromoteBenchmarkRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() || !request.confirm {
        return Err(anyhow::anyhow!(
            "request_id and confirm=true are required for benchmark promotion"
        )
        .into());
    }
    if !matches!(
        request.status.as_str(),
        "smoke_only"
            | "benchmarked"
            | "device_certified"
            | "production_recommended"
            | "failed"
            | "superseded"
    ) {
        return Err(anyhow::anyhow!("unknown benchmark status").into());
    }
    let storage = state.get_storage()?;
    let run = storage
        .get_model_benchmark_run(&run_id)?
        .ok_or_else(|| anyhow::anyhow!("benchmark run not found: {run_id}"))?;
    let record: brainiak_bench::BenchmarkRecord =
        serde_json::from_str(&run.metrics_json).map_err(|error| {
            anyhow::anyhow!("stored metrics are not a valid benchmark record: {error}")
        })?;
    brainiak_bench::validate_status(&record, &request.status)
        .map_err(|error| anyhow::anyhow!(error))?;
    let mut updated = run.clone();
    updated.status = request.status.clone();
    storage.upsert_model_benchmark_run(&updated)?;
    if matches!(
        request.status.as_str(),
        "device_certified" | "production_recommended"
    ) {
        let superseded = storage.supersede_other_benchmark_runs(
            &run.model_id,
            &run.recipe_id,
            &run.provider,
            &run.device,
            &run_id,
        )?;
        audit_model_event(
            &storage,
            "model.benchmark.promote",
            &run.corpus_id,
            &run.model_id,
            &run.recipe_id,
            &request.request_id,
        );
        let response = json!({
            "ok": true,
            "request_id": request.request_id,
            "run_id": run_id,
            "status": request.status,
            "superseded_runs": superseded,
        });
        return Ok(Json(response));
    }
    audit_model_event(
        &storage,
        "model.benchmark.status",
        &run.corpus_id,
        &run.model_id,
        &run.recipe_id,
        &request.request_id,
    );
    Ok(Json(json!({
        "ok": true,
        "request_id": request.request_id,
        "run_id": run_id,
        "status": request.status,
    })))
}

#[derive(Clone)]
pub(crate) struct LocalArtifactSource {
    root: PathBuf,
}

#[async_trait::async_trait]
impl ArtifactSource for LocalArtifactSource {
    async fn download(
        &self,
        artifact: &ArtifactFile,
    ) -> std::result::Result<Vec<u8>, InstallError> {
        let path = self.root.join(&artifact.path);
        if !path.starts_with(&self.root) {
            return Err(InstallError::InvalidRequest(
                "local artifact path escapes source directory".to_string(),
            ));
        }
        tokio::fs::read(path)
            .await
            .map_err(|error| InstallError::Source(error.to_string()))
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct InstallModelRequest {
    recipe_id: String,
    request_id: String,
    source_dir: Option<String>,
    #[serde(default)]
    license_accepted: bool,
    #[serde(default)]
    download_consented: bool,
    #[serde(default)]
    cancel_requested: bool,
}

#[derive(serde::Deserialize)]
pub(crate) struct ModelActionRequest {
    recipe_id: String,
    request_id: String,
    #[serde(default)]
    workspace_id: String,
    #[serde(default = "default_stack_id")]
    stack_id: String,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    confirm_deactivation: bool,
}

pub(crate) fn operation_key(
    action: &str,
    model_id: &str,
    recipe_id: &str,
    request_id: &str,
) -> String {
    format!("{action}:{model_id}:{recipe_id}:{request_id}")
}

pub(crate) fn audit_model_event(
    storage: &Storage,
    event_type: &str,
    workspace_id: &str,
    model_id: &str,
    recipe_id: &str,
    request_id: &str,
) {
    let detail = format!("model={model_id} recipe={recipe_id} request_id={request_id}");
    let _ = storage.append_audit_event(&brainiak_storage::StoredAuditEvent {
        id: Uuid::new_v4().to_string(),
        event_type: event_type.to_string(),
        workspace_id: workspace_id.to_string(),
        detail,
        actor: "api".to_string(),
        decision: "allow".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct StackActionRequest {
    workspace_id: String,
    #[serde(default = "default_stack_id")]
    stack_id: String,
    #[serde(default)]
    request_id: String,
    #[serde(default)]
    allow_model_download: bool,
    #[serde(default)]
    load_consent: bool,
    #[serde(default)]
    max_loaded_models: Option<usize>,
    #[serde(default)]
    max_ram_bytes: Option<u64>,
    #[serde(default)]
    max_disk_bytes: Option<u64>,
    #[serde(default)]
    max_batch_size: Option<usize>,
}

pub(crate) fn default_stack_id() -> String {
    "default".to_string()
}

pub(crate) fn stack_budget(request: &StackActionRequest) -> StackResourceBudget {
    StackResourceBudget {
        max_loaded_models: request.max_loaded_models.unwrap_or(usize::MAX),
        max_ram_bytes: request.max_ram_bytes.unwrap_or(u64::MAX),
        max_disk_bytes: request.max_disk_bytes.unwrap_or(u64::MAX),
        max_batch_size: request.max_batch_size.unwrap_or(usize::MAX),
        ..Default::default()
    }
}

pub(crate) fn stack_key(workspace_id: &str, stack_id: &str) -> String {
    format!("{workspace_id}\0{stack_id}")
}

pub(crate) fn stack_manager(
    state: &AppState,
    storage: &Storage,
    workspace_id: &str,
    stack_id: &str,
) -> anyhow::Result<ModelStackManager<ApiStackRuntime>> {
    let mut manager =
        ModelStackManager::new(ApiStackRuntime, stack_id, state.model_progress.clone())?;
    for view in storage.list_role_bindings(workspace_id)? {
        let recipe = storage
            .get_latest_model_recipe(&view.model_id)?
            .ok_or_else(|| anyhow::anyhow!("model recipe not found: {}", view.model_id))?;
        let role = view.role;
        let execution_policy = view.execution_policy;
        let allow_provider_fallback = execution_policy.allow_fallback;
        let provider_selection = execution_policy
            .preferred_provider
            .as_deref()
            .map(ProviderSelection::parse)
            .transpose()
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let binding = RoleBinding {
            role,
            model_id: view.model_id.clone(),
            enabled: view.enabled,
            required: view.required,
            load_policy: view.load_policy,
            execution_policy,
            resource_budget: view.resource_budget,
            data_flow: view.data_flow,
        };
        binding
            .validate_data_flow(&recipe)
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        manager.bind(
            binding,
            RuntimeLoadRequest {
                recipe: recipe.clone(),
                role,
                install_root: state
                    .base_dir
                    .join("models")
                    .join(&view.model_id)
                    .join(&recipe.id),
                provider_selection,
                allow_provider_fallback,
            },
        )?;
    }
    if let Some(snapshot) =
        ModelStackManager::<ApiStackRuntime>::load_state(storage, workspace_id, stack_id)?
    {
        manager.restore_snapshot(snapshot)?;
    }
    Ok(manager)
}

pub(crate) fn stack_report_json(report: &StackActivationReport) -> anyhow::Result<Value> {
    Ok(serde_json::to_value(report)?)
}

pub(crate) async fn list_model_stacks(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let workspaces = storage.list_workspaces()?;
    let mut stacks = Vec::new();
    for workspace in workspaces {
        let bindings = storage.list_role_bindings(&workspace.id)?;
        let persisted = storage.get_stack_state(&workspace.id, "default")?;
        stacks.push(json!({
            "workspace_id": workspace.id,
            "stack_id": "default",
            "bindings": bindings,
            "active": persisted.as_ref().is_some_and(|state| state.active),
            "updated_at": persisted.map(|state| state.updated_at),
        }));
    }
    Ok(Json(json!({ "stacks": stacks, "count": stacks.len() })))
}

pub(crate) async fn preview_model_stack(
    State(state): State<SharedState>,
    Json(request): Json<StackActionRequest>,
) -> ApiResult<Value> {
    let workspace_id = request.workspace_id.clone();
    let storage = state.get_storage()?;
    let bindings = storage.list_role_bindings(&workspace_id)?;
    let mut total_disk_bytes = 0u64;
    let mut total_ram_bytes = 0u64;
    let mut roles = Vec::new();
    for binding in bindings {
        let recipe = storage.get_latest_model_recipe(&binding.model_id)?;
        let (disk_bytes, ram_bytes, runtime) = recipe
            .map(|recipe| {
                total_disk_bytes = total_disk_bytes.saturating_add(recipe.installed.bytes);
                total_ram_bytes = total_ram_bytes.saturating_add(recipe.peak_ram.bytes);
                (
                    recipe.installed.bytes,
                    recipe.peak_ram.bytes,
                    recipe.runtime.name,
                )
            })
            .unwrap_or((0, 0, "unregistered".to_string()));
        roles.push(json!({
            "role": binding.role,
            "model_id": binding.model_id,
            "capability": binding.capability,
            "enabled": binding.enabled,
            "required": binding.required,
            "load_policy": binding.load_policy,
            "execution_policy": binding.execution_policy,
            "data_flow": binding.data_flow,
            "runtime": runtime,
            "installed_bytes": disk_bytes,
            "peak_ram_bytes": ram_bytes,
            "status": binding.status,
        }));
    }
    let manager = stack_manager(&state, &storage, &workspace_id, &request.stack_id)?;
    let budget = stack_budget(&request);
    let admission = manager.preview_admission(&budget, None);
    Ok(Json(json!({
        "workspace_id": workspace_id,
        "stack_id": request.stack_id,
        "roles": roles,
        "consent": {
            "allow_model_download": request.allow_model_download,
            "load_consent": request.load_consent,
        },
            "admission": admission,
    })))
}

pub(crate) async fn activate_model_stack(
    State(state): State<SharedState>,
    Json(request): Json<StackActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() || !request.load_consent {
        return Err(anyhow::anyhow!(
            "request_id and load_consent=true are required for stack activation"
        )
        .into());
    }
    let workspace_id = request.workspace_id.clone();
    let operation = operation_key(
        "stack-activate",
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    storage
        .get_workspace(&workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;
    let key = stack_key(&workspace_id, &request.stack_id);
    let mut managers = state.stack_managers.lock().await;
    if !managers.contains_key(&key) {
        managers.insert(
            key.clone(),
            stack_manager(&state, &storage, &workspace_id, &request.stack_id)?,
        );
    }
    let manager = managers
        .get_mut(&key)
        .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
    let budget = stack_budget(&request);
    let report = manager
        .activate_with_budget(&request.request_id, &budget, None)
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    manager
        .save_state(&storage, &workspace_id)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let snapshot = manager.snapshot();
    let response = json!({
        "ok": report.activated,
        "workspace_id": workspace_id,
        "stack_id": request.stack_id,
        "request_id": request.request_id,
        "active": report.activated,
        "load_consent": true,
        "report": stack_report_json(&report)?,
        "snapshot": snapshot,
    });
    audit_model_event(
        &storage,
        "model.stack.activate",
        &workspace_id,
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

pub(crate) async fn deactivate_model_stack(
    State(state): State<SharedState>,
    Json(request): Json<StackActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let workspace_id = request.workspace_id.clone();
    let operation = operation_key(
        "stack-deactivate",
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    storage
        .get_workspace(&workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;
    let key = stack_key(&workspace_id, &request.stack_id);
    let mut managers = state.stack_managers.lock().await;
    if !managers.contains_key(&key) {
        managers.insert(
            key.clone(),
            stack_manager(&state, &storage, &workspace_id, &request.stack_id)?,
        );
    }
    let manager = managers
        .get_mut(&key)
        .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
    manager
        .deactivate(&request.request_id)
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    manager
        .save_state(&storage, &workspace_id)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let response = json!({
        "ok": true,
        "workspace_id": workspace_id,
        "stack_id": request.stack_id,
        "request_id": request.request_id,
        "active": false,
        "snapshot": manager.snapshot(),
    });
    audit_model_event(
        &storage,
        "model.stack.deactivate",
        &workspace_id,
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

pub(crate) fn catalog_entry_for_model(
    model_id: &str,
) -> anyhow::Result<(brainiak_models::ModelDescriptor, ModelRecipe)> {
    default_model_catalog()
        .entries
        .into_iter()
        .find_map(|entry| {
            if entry.descriptor.id != model_id {
                return None;
            }
            entry
                .recipes
                .into_iter()
                .next()
                .map(|recipe| (entry.descriptor, recipe))
        })
        .ok_or_else(|| anyhow::anyhow!("model not found in catalog: {model_id}"))
}

pub(crate) fn recipe_for_model(
    storage: &Storage,
    model_id: &str,
    recipe_id: &str,
) -> anyhow::Result<(brainiak_models::ModelDescriptor, ModelRecipe)> {
    let descriptor = storage
        .get_model_descriptor(model_id)?
        .or_else(|| {
            catalog_entry_for_model(model_id)
                .ok()
                .map(|(descriptor, _)| descriptor)
        })
        .ok_or_else(|| anyhow::anyhow!("model not found: {model_id}"))?;
    let recipe = storage
        .get_model_recipe(recipe_id)?
        .or_else(|| {
            default_model_catalog()
                .entries
                .into_iter()
                .find(|entry| entry.descriptor.id == model_id)
                .and_then(|entry| {
                    entry
                        .recipes
                        .into_iter()
                        .find(|recipe| recipe.id == recipe_id)
                })
        })
        .ok_or_else(|| anyhow::anyhow!("recipe not found: {recipe_id}"))?;
    if recipe.model_id != model_id {
        return Err(anyhow::anyhow!("recipe does not belong to model"));
    }
    Ok((descriptor, recipe))
}

#[derive(serde::Deserialize)]
pub(crate) struct RegisterArtifactRequest {
    request_id: String,
    /// Computed SHA-256 of the local artifact bytes (from the provisioning
    /// manifest or any user-run hash tool). Must match the downloaded file.
    sha256: String,
    size_bytes: u64,
    #[serde(default)]
    license_accepted: bool,
}

/// Registers real, locally computed artifact metadata for a catalog recipe.
///
/// The embedded catalog ships fixture (zero) hashes because real hashes only
/// exist after an operator downloads the model. This endpoint lets that
/// operator record the hashes they verified locally, replacing the fixture
/// row for exactly one recipe. The values are validated for shape (64 hex
/// chars, non-zero size) and the recipe must already exist in the catalog or
/// storage. Every registration is audited.
pub(crate) async fn register_model_artifact(
    State(state): State<SharedState>,
    Path((model_id, recipe_id)): Path<(String, String)>,
    Json(request): Json<RegisterArtifactRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    if !request.license_accepted {
        return Err(
            anyhow::anyhow!("license_accepted=true is required to register artifacts").into(),
        );
    }
    let sha = request.sha256.trim().to_lowercase();
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(anyhow::anyhow!("sha256 must be 64 hex characters").into());
    }
    if request.size_bytes == 0 {
        return Err(anyhow::anyhow!("size_bytes must be greater than zero").into());
    }
    let storage = state.get_storage()?;
    let (descriptor, mut recipe) = recipe_for_model(&storage, &model_id, &recipe_id)?;
    for artifact in &mut recipe.artifacts {
        artifact.sha256 = sha.clone();
        artifact.size_bytes = request.size_bytes;
    }
    if recipe.artifacts.is_empty() {
        return Err(anyhow::anyhow!("recipe has no local artifacts to register").into());
    }
    recipe
        .validate(&descriptor)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    // save_model_recipe validates against the stored descriptor and upserts
    // the artifact rows with the real hashes.
    storage.save_model_recipe(&recipe)?;
    audit_model_event(
        &storage,
        "model.artifact.register",
        "global",
        &model_id,
        &recipe_id,
        &request.request_id,
    );
    Ok(Json(json!({
        "ok": true,
        "request_id": request.request_id,
        "model_id": model_id,
        "recipe_id": recipe_id,
        "sha256": sha,
        "size_bytes": request.size_bytes,
        "registered": recipe.artifacts.len(),
    })))
}

pub(crate) async fn install_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Json(request): Json<InstallModelRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let operation = operation_key(
        "install",
        &model_id,
        &request.recipe_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    state.model_progress.publish(
        ModelProgressKind::InstallStarted,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "install_started".to_string(),
            ..Default::default()
        },
    );
    let (descriptor, recipe, destination, source_dir) = {
        let storage = state.get_storage()?;
        let (descriptor, recipe) = recipe_for_model(&storage, &model_id, &request.recipe_id)?;
        if recipe.format == ModelFormat::RemoteOpenAiCompatible {
            return Err(
                anyhow::anyhow!("remote recipes do not have local install artifacts").into(),
            );
        }
        storage.save_model_descriptor(&descriptor)?;
        storage.save_model_recipe(&recipe)?;
        let source_dir = request
            .source_dir
            .clone()
            .ok_or_else(|| anyhow::anyhow!("source_dir is required; downloads are not implicit"))?;
        let destination = state
            .base_dir
            .join("models")
            .join(&model_id)
            .join(&request.recipe_id);
        (descriptor, recipe, destination, PathBuf::from(source_dir))
    };
    let installer = ModelInstaller::new(LocalArtifactSource { root: source_dir });
    let installed = match installer
        .install(&InstallRequest {
            model_id: model_id.clone(),
            recipe: recipe.clone(),
            destination: destination.clone(),
            license_accepted: request.license_accepted,
            download_consented: request.download_consented,
            request_id: request.request_id.clone(),
            cancel_requested: request.cancel_requested,
        })
        .await
    {
        Ok(installed) => installed,
        Err(error) => {
            state.model_progress.publish(
                ModelProgressKind::InstallFailed,
                &request.request_id,
                ProgressDetails {
                    model_id: Some(model_id.clone()),
                    recipe_id: Some(request.recipe_id.clone()),
                    status: "install_failed".to_string(),
                    error_code: Some("install_failed".to_string()),
                    ..Default::default()
                },
            );
            return Err(anyhow::anyhow!(error.to_string()).into());
        }
    };
    let installed_state = InstalledModelState {
        model_id: model_id.clone(),
        recipe_id: recipe.id.clone(),
        revision: recipe.revision.clone(),
        install_path: Some(destination.to_string_lossy().into_owned()),
        downloaded: true,
        verified: true,
        installed: true,
        enabled: false,
        failed: false,
        failure_code: None,
        failure_detail: None,
        accepted_license: Some(descriptor.license),
        updated_at: Utc::now().to_rfc3339(),
    };
    let storage = state.get_storage()?;
    storage.set_installed_model_state(&installed_state)?;
    let artifacts = installed
        .into_iter()
        .map(|artifact| {
            json!({
                "path": artifact.path,
                "bytes": artifact.bytes,
                "sha256": artifact.sha256,
            })
        })
        .collect::<Vec<_>>();
    let total_bytes = artifacts
        .iter()
        .filter_map(|artifact| artifact["bytes"].as_u64())
        .sum();
    state.model_progress.publish(
        ModelProgressKind::InstallProgress,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "install_copied".to_string(),
            bytes_completed: Some(total_bytes),
            bytes_total: Some(total_bytes),
            percentage: Some(100),
            ..Default::default()
        },
    );
    state.model_progress.publish(
        ModelProgressKind::InstallVerified,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "install_verified".to_string(),
            ..Default::default()
        },
    );
    let response = json!({
        "ok": true,
        "request_id": request.request_id,
        "state": installed_state,
        "artifacts": artifacts,
        "loaded": false,
        "active": false,
    });
    {
        let audit = state.get_storage()?;
        audit_model_event(
            &audit,
            "model.install",
            "global",
            &model_id,
            &request.recipe_id,
            &request.request_id,
        );
    }
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

pub(crate) async fn update_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Json(request): Json<InstallModelRequest>,
) -> ApiResult<Value> {
    install_model(State(state), Path(model_id), Json(request)).await
}

pub(crate) async fn update_model_enabled(
    State(state): State<SharedState>,
    Path((model_id, enabled)): Path<(String, bool)>,
    Json(request): Json<ModelActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let operation = operation_key(
        if enabled { "enable" } else { "disable" },
        &model_id,
        &request.recipe_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    let mut state_row = storage
        .get_installed_model_state(&model_id, &request.recipe_id)?
        .ok_or_else(|| anyhow::anyhow!("installed model state not found"))?;
    if enabled && !state_row.installed {
        return Err(anyhow::anyhow!("model must be installed before enabling").into());
    }
    state_row.enabled = enabled;
    state_row.updated_at = Utc::now().to_rfc3339();
    storage.set_installed_model_state(&state_row)?;
    let response = json!({
        "ok": true,
        "request_id": request.request_id,
        "state": state_row,
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

pub(crate) async fn load_or_unload_model(
    State(state): State<SharedState>,
    Path((model_id, action)): Path<(String, String)>,
    Json(request): Json<ModelActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() || request.workspace_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    if action != "load" && action != "unload" {
        return Err(anyhow::anyhow!("runtime action must be load or unload").into());
    }
    let operation = operation_key(&action, &model_id, &request.recipe_id, &request.request_id);
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    let installed = storage
        .get_installed_model_state(&model_id, &request.recipe_id)?
        .ok_or_else(|| anyhow::anyhow!("installed model state not found"))?;
    if !installed.installed || !installed.enabled {
        return Err(anyhow::anyhow!(
            "model must be installed and enabled before runtime activation"
        )
        .into());
    }
    storage
        .get_workspace(&request.workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {}", request.workspace_id))?;
    let key = stack_key(&request.workspace_id, &request.stack_id);
    let mut managers = state.stack_managers.lock().await;
    if !managers.contains_key(&key) {
        managers.insert(
            key.clone(),
            stack_manager(&state, &storage, &request.workspace_id, &request.stack_id)?,
        );
    }
    let manager = managers
        .get_mut(&key)
        .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
    let roles = manager
        .snapshot()
        .roles
        .into_iter()
        .filter(|role| {
            role.binding.model_id == model_id && role.request.recipe.id == request.recipe_id
        })
        .map(|role| role.binding.role)
        .collect::<Vec<_>>();
    if roles.is_empty() {
        return Err(anyhow::anyhow!("model is not bound to the requested workspace stack").into());
    }
    for role in roles {
        if action == "load" {
            manager
                .load_role_with_budget(
                    role,
                    &request.request_id,
                    &StackResourceBudget::default(),
                    None,
                )
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        } else {
            manager
                .unload_role(role, &request.request_id)
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
    }
    manager
        .save_state(&storage, &request.workspace_id)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let states = manager.states();
    let loaded = states
        .iter()
        .filter(|state| state.model_id == model_id)
        .any(|state| state.loaded);
    let response = json!({
        "ok": true,
        "request_id": request.request_id,
        "workspace_id": request.workspace_id,
        "stack_id": request.stack_id,
        "model_id": model_id,
        "recipe_id": request.recipe_id,
        "loaded": loaded,
        "active": manager.is_active(),
        "runtime_states": states,
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

#[derive(serde::Deserialize)]
pub(crate) struct BenchmarkModelRequest {
    recipe_id: String,
    request_id: String,
    #[serde(default)]
    workspace_id: String,
}

pub(crate) async fn benchmark_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Json(request): Json<BenchmarkModelRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let operation = operation_key(
        "benchmark",
        &model_id,
        &request.recipe_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    let installed = storage
        .get_installed_model_state(&model_id, &request.recipe_id)?
        .ok_or_else(|| anyhow::anyhow!("installed model state not found"))?;
    if !installed.installed || !installed.verified {
        return Err(
            anyhow::anyhow!("model must be installed and verified before benchmarking").into(),
        );
    }
    state.model_progress.publish(
        ModelProgressKind::BenchmarkFailed,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "benchmark_unavailable".to_string(),
            error_code: Some("runtime_unavailable".to_string()),
            ..Default::default()
        },
    );
    let response = json!({
        "ok": false,
        "request_id": request.request_id,
        "workspace_id": request.workspace_id,
        "model_id": model_id,
        "recipe_id": request.recipe_id,
        "status": "unavailable",
        "failure_code": "runtime_unavailable",
        "detail": "benchmark runtime is not provisioned in this API build",
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

pub(crate) async fn model_progress(
    State(state): State<SharedState>,
    Path(request_id): Path<String>,
) -> ApiResult<Value> {
    Ok(Json(json!({
        "request_id": request_id,
        "event": state.model_progress.latest(&request_id),
    })))
}

/// Reports what runtimes are actually installed on this machine, plus manual
/// guides for anything the user may want to enable.
///
/// Read-only and consent-driven: `GET` returns what works now (plus guides
/// for what is missing); `POST` returns the manual installation guide for one
/// accelerator the user chose. Brainiak never executes these steps.
pub(crate) async fn runtime_discovery() -> Json<Value> {
    let discovery = brainiak_local_models::discovery::discover_environment();
    Json(serde_json::to_value(&discovery).unwrap_or_else(|_| json!({})))
}

/// Returns the manual installation guide for one accelerator the user opted
/// into. Brainiak shows the steps; the user executes them outside Brainiak.
#[derive(serde::Deserialize)]
pub(crate) struct RuntimeGuideQuery {
    accelerator: String,
}

/// Returns the manual installation guide for one accelerator the user opted
/// into. Brainiak shows the steps; the user executes them outside Brainiak.
pub(crate) async fn runtime_provisioning_guide(
    Query(query): Query<RuntimeGuideQuery>,
) -> ApiResult<Value> {
    let guide = brainiak_local_models::discovery::provisioning_guide(&query.accelerator);
    Ok(Json(serde_json::to_value(guide)?))
}

pub(crate) async fn delete_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Query(query): Query<ModelActionRequest>,
) -> ApiResult<Value> {
    if query.request_id.trim().is_empty() || !query.confirm {
        return Err(
            anyhow::anyhow!("request_id and confirm=true are required for model removal").into(),
        );
    }
    let operation = operation_key("delete", &model_id, &query.recipe_id, &query.request_id);
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    if !query.workspace_id.trim().is_empty() {
        let key = stack_key(&query.workspace_id, &query.stack_id);
        let mut managers = state.stack_managers.lock().await;
        if !managers.contains_key(&key) {
            managers.insert(
                key.clone(),
                stack_manager(&state, &storage, &query.workspace_id, &query.stack_id)?,
            );
        }
        let manager = managers
            .get_mut(&key)
            .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
        let model_is_active = manager.is_active()
            || storage
                .get_stack_state(&query.workspace_id, &query.stack_id)?
                .is_some_and(|state| state.active);
        let model_is_bound = manager.snapshot().roles.iter().any(|role| {
            role.binding.model_id == model_id && role.request.recipe.id == query.recipe_id
        });
        if model_is_active && model_is_bound && !query.confirm_deactivation {
            return Err(anyhow::anyhow!(
                "model is in an active stack; set confirm_deactivation=true before removal"
            )
            .into());
        }
        if model_is_active && model_is_bound {
            manager
                .deactivate(&query.request_id)
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            manager
                .save_state(&storage, &query.workspace_id)
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
    }
    let deleted = storage.delete_installed_model_state(&model_id, &query.recipe_id)?;
    if !deleted {
        return Err(anyhow::anyhow!("installed model state not found").into());
    }
    let path = state
        .base_dir
        .join("models")
        .join(&model_id)
        .join(&query.recipe_id);
    let _ = tokio::fs::remove_dir_all(path).await;
    audit_model_event(
        &storage,
        "model.delete",
        &query.workspace_id,
        &model_id,
        &query.recipe_id,
        &query.request_id,
    );
    let response = json!({
        "ok": true,
        "request_id": query.request_id,
        "deleted": true,
        "model_id": model_id,
        "recipe_id": query.recipe_id,
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

// ---------------------------------------------------------------------------
