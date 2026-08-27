use crate::{LocalModelRuntime, RuntimeError, RuntimeLoadRequest, RuntimeSessionMetadata};
use brainiak_models::{
    BrainiakRole, LoadPolicy, ModelProgressBus, ModelProgressKind, ProgressDetails, RoleBinding,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PowerMode {
    Performance,
    #[default]
    Balanced,
    Efficiency,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackResourceBudget {
    pub max_loaded_models: usize,
    pub max_ram_bytes: u64,
    pub max_disk_bytes: u64,
    pub max_batch_size: usize,
    pub power_mode: PowerMode,
    pub runtime_overhead_bytes: u64,
    pub provider_overhead_bytes: u64,
    pub exclusive_device: Option<String>,
}

impl Default for StackResourceBudget {
    fn default() -> Self {
        Self {
            max_loaded_models: usize::MAX,
            max_ram_bytes: u64::MAX,
            max_disk_bytes: u64::MAX,
            max_batch_size: usize::MAX,
            power_mode: PowerMode::Balanced,
            runtime_overhead_bytes: 0,
            provider_overhead_bytes: 0,
            exclusive_device: None,
        }
    }
}

impl StackResourceBudget {
    fn validate(&self) -> Vec<String> {
        let mut reasons = Vec::new();
        if self.max_loaded_models == 0 {
            reasons.push("max_loaded_models must be greater than zero".to_string());
        }
        if self.max_ram_bytes == 0 {
            reasons.push("max_ram_bytes must be greater than zero".to_string());
        }
        if self.max_disk_bytes == 0 {
            reasons.push("max_disk_bytes must be greater than zero".to_string());
        }
        if self.max_batch_size == 0 {
            reasons.push("max_batch_size must be greater than zero".to_string());
        }
        reasons
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackResourceCost {
    pub loaded_models: usize,
    pub estimated_ram_bytes: u64,
    pub measured_ram_bytes: Option<u64>,
    pub disk_bytes: u64,
    pub effective_batch_size: usize,
    pub power_mode: PowerMode,
    pub exclusive_device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionDecision {
    pub admitted: bool,
    pub cost: StackResourceCost,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DeviceClaims {
    claims: Arc<Mutex<HashMap<String, String>>>,
}

impl DeviceClaims {
    pub fn claim(&self, device: &str, stack_id: &str) -> Result<(), RuntimeError> {
        let mut claims = self
            .claims
            .lock()
            .map_err(|_| RuntimeError::LoadFailed("device claim lock is poisoned".to_string()))?;
        if let Some(owner) = claims.get(device)
            && owner != stack_id
        {
            return Err(RuntimeError::InvalidRequest(format!(
                "exclusive device '{device}' is already claimed by stack '{owner}'"
            )));
        }
        claims.insert(device.to_string(), stack_id.to_string());
        Ok(())
    }

    pub fn release(&self, device: &str, stack_id: &str) -> Result<(), RuntimeError> {
        let mut claims = self
            .claims
            .lock()
            .map_err(|_| RuntimeError::LoadFailed("device claim lock is poisoned".to_string()))?;
        if claims.get(device).is_some_and(|owner| owner == stack_id) {
            claims.remove(device);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleRuntimeState {
    pub role: BrainiakRole,
    pub model_id: String,
    pub enabled: bool,
    pub load_policy: LoadPolicy,
    pub status: String,
    pub loaded: bool,
    pub metadata: Option<RuntimeSessionMetadata>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackActivationReport {
    pub stack_id: String,
    pub activated: bool,
    pub loaded_roles: Vec<BrainiakRole>,
    pub skipped_roles: Vec<BrainiakRole>,
    pub failed_role: Option<BrainiakRole>,
    pub failure_reason: Option<String>,
    pub admission: Option<AdmissionDecision>,
}

struct RoleEntry {
    binding: RoleBinding,
    request: RuntimeLoadRequest,
    metadata: Option<RuntimeSessionMetadata>,
    failure_reason: Option<String>,
}

pub struct ModelStackManager<R> {
    runtime: R,
    stack_id: String,
    entries: HashMap<BrainiakRole, RoleEntry>,
    active: bool,
    progress: ModelProgressBus,
    device_claims: DeviceClaims,
}

impl<R: LocalModelRuntime> ModelStackManager<R> {
    pub fn new(
        runtime: R,
        stack_id: impl Into<String>,
        progress: ModelProgressBus,
    ) -> Result<Self, RuntimeError> {
        let stack_id = stack_id.into();
        if stack_id.trim().is_empty() {
            return Err(RuntimeError::InvalidRequest(
                "stack ID must not be empty".to_string(),
            ));
        }
        Ok(Self {
            runtime,
            stack_id,
            entries: HashMap::new(),
            active: false,
            progress,
            device_claims: DeviceClaims::default(),
        })
    }

    pub fn preview_admission(
        &self,
        budget: &StackResourceBudget,
        measured_ram_bytes: Option<u64>,
    ) -> AdmissionDecision {
        self.preview_admission_for_role(budget, measured_ram_bytes, None)
    }

    pub fn device_claims(&self) -> DeviceClaims {
        self.device_claims.clone()
    }

    pub fn bind(
        &mut self,
        binding: RoleBinding,
        request: RuntimeLoadRequest,
    ) -> Result<(), RuntimeError> {
        if binding.role != request.role {
            return Err(RuntimeError::InvalidRequest(
                "role binding and runtime request roles do not match".to_string(),
            ));
        }
        if binding.model_id != request.recipe.model_id {
            return Err(RuntimeError::InvalidRequest(
                "role binding and runtime request models do not match".to_string(),
            ));
        }
        self.entries.insert(
            binding.role,
            RoleEntry {
                binding,
                request,
                metadata: None,
                failure_reason: None,
            },
        );
        Ok(())
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn state(&self, role: BrainiakRole) -> Option<RoleRuntimeState> {
        self.entries.get(&role).map(|entry| RoleRuntimeState {
            role,
            model_id: entry.binding.model_id.clone(),
            enabled: entry.binding.enabled,
            load_policy: entry.binding.load_policy,
            status: if entry.metadata.is_some() {
                "loaded".to_string()
            } else if entry.failure_reason.is_some() {
                "failed".to_string()
            } else if entry.binding.enabled {
                "configured".to_string()
            } else {
                "disabled".to_string()
            },
            loaded: entry.metadata.is_some(),
            metadata: entry.metadata.clone(),
            failure_reason: entry.failure_reason.clone(),
        })
    }

    pub fn states(&self) -> Vec<RoleRuntimeState> {
        ordered_roles()
            .into_iter()
            .filter_map(|role| self.state(role))
            .collect()
    }

    pub async fn activate(
        &mut self,
        request_id: &str,
    ) -> Result<StackActivationReport, RuntimeError> {
        self.activate_with_budget(request_id, &StackResourceBudget::default(), None)
            .await
    }

    pub async fn activate_with_budget(
        &mut self,
        request_id: &str,
        budget: &StackResourceBudget,
        measured_ram_bytes: Option<u64>,
    ) -> Result<StackActivationReport, RuntimeError> {
        let admission = self.preview_admission(budget, measured_ram_bytes);
        if !admission.admitted {
            self.active = false;
            self.publish(
                ModelProgressKind::StackActivationFailed,
                request_id,
                ProgressDetails {
                    stack_id: Some(self.stack_id.clone()),
                    status: "admission_rejected".to_string(),
                    error_code: Some("resource_budget_exceeded".to_string()),
                    ..Default::default()
                },
            );
            return Ok(StackActivationReport {
                stack_id: self.stack_id.clone(),
                activated: false,
                loaded_roles: Vec::new(),
                skipped_roles: Vec::new(),
                failed_role: None,
                failure_reason: Some(admission.reasons.join("; ")),
                admission: Some(admission),
            });
        }
        if let Some(device) = budget.exclusive_device.as_deref()
            && let Err(error) = self.device_claims.claim(device, &self.stack_id)
        {
            let mut rejected = admission;
            rejected.admitted = false;
            rejected.reasons.push(error.to_string());
            return Ok(StackActivationReport {
                stack_id: self.stack_id.clone(),
                activated: false,
                loaded_roles: Vec::new(),
                skipped_roles: Vec::new(),
                failed_role: None,
                failure_reason: Some(error.to_string()),
                admission: Some(rejected),
            });
        }
        self.publish(
            ModelProgressKind::StackActivationStarted,
            request_id,
            ProgressDetails {
                stack_id: Some(self.stack_id.clone()),
                status: "activation_started".to_string(),
                ..Default::default()
            },
        );
        let mut loaded_roles = Vec::new();
        let mut skipped_roles = Vec::new();
        for role in ordered_roles() {
            let Some(entry) = self.entries.get(&role) else {
                continue;
            };
            if !entry.binding.enabled || entry.binding.load_policy == LoadPolicy::OnDemand {
                skipped_roles.push(role);
                continue;
            }
            match self.load_role_inner(role).await {
                Ok(()) => loaded_roles.push(role),
                Err(error) => {
                    let failure_reason = error.to_string();
                    self.rollback(&loaded_roles, request_id).await;
                    self.active = false;
                    self.publish(
                        ModelProgressKind::StackActivationFailed,
                        request_id,
                        ProgressDetails {
                            stack_id: Some(self.stack_id.clone()),
                            role: Some(role_name(role)),
                            status: "activation_failed".to_string(),
                            error_code: Some("runtime_load_failed".to_string()),
                            ..Default::default()
                        },
                    );
                    return Ok(StackActivationReport {
                        stack_id: self.stack_id.clone(),
                        activated: false,
                        loaded_roles: Vec::new(),
                        skipped_roles,
                        failed_role: Some(role),
                        failure_reason: Some(failure_reason),
                        admission: Some(admission),
                    });
                }
            }
            self.publish(
                ModelProgressKind::StackActivationProgress,
                request_id,
                ProgressDetails {
                    stack_id: Some(self.stack_id.clone()),
                    role: Some(role_name(role)),
                    status: "role_loaded".to_string(),
                    ..Default::default()
                },
            );
        }
        self.active = true;
        self.publish(
            ModelProgressKind::StackActivated,
            request_id,
            ProgressDetails {
                stack_id: Some(self.stack_id.clone()),
                status: "activated".to_string(),
                ..Default::default()
            },
        );
        Ok(StackActivationReport {
            stack_id: self.stack_id.clone(),
            activated: true,
            loaded_roles,
            skipped_roles,
            failed_role: None,
            failure_reason: None,
            admission: Some(admission),
        })
    }

    pub async fn load_role(
        &mut self,
        role: BrainiakRole,
        request_id: &str,
    ) -> Result<(), RuntimeError> {
        self.load_role_with_budget(role, request_id, &StackResourceBudget::default(), None)
            .await
    }

    pub async fn load_role_with_budget(
        &mut self,
        role: BrainiakRole,
        request_id: &str,
        budget: &StackResourceBudget,
        measured_ram_bytes: Option<u64>,
    ) -> Result<(), RuntimeError> {
        let Some(entry) = self.entries.get(&role) else {
            return Err(RuntimeError::InvalidRequest(format!(
                "role {:?} is not configured",
                role
            )));
        };
        if !entry.binding.enabled {
            return Err(RuntimeError::InvalidRequest(format!(
                "role {:?} is disabled",
                role
            )));
        }
        let admission = self.preview_admission_for_role(budget, measured_ram_bytes, Some(role));
        if !admission.admitted {
            return Err(RuntimeError::InvalidRequest(admission.reasons.join("; ")));
        }
        if let Some(device) = budget.exclusive_device.as_deref() {
            self.device_claims.claim(device, &self.stack_id)?;
        }
        self.load_role_inner(role).await?;
        self.active = true;
        self.publish(
            ModelProgressKind::RuntimeLoaded,
            request_id,
            ProgressDetails {
                stack_id: Some(self.stack_id.clone()),
                role: Some(role_name(role)),
                status: "loaded".to_string(),
                ..Default::default()
            },
        );
        Ok(())
    }

    pub async fn unload_role(
        &mut self,
        role: BrainiakRole,
        request_id: &str,
    ) -> Result<(), RuntimeError> {
        let Some(entry) = self.entries.get_mut(&role) else {
            return Ok(());
        };
        if let Some(metadata) = entry.metadata.take() {
            self.runtime.unload(&metadata).await?;
            self.publish(
                ModelProgressKind::RuntimeUnloaded,
                request_id,
                ProgressDetails {
                    stack_id: Some(self.stack_id.clone()),
                    role: Some(role_name(role)),
                    status: "unloaded".to_string(),
                    ..Default::default()
                },
            );
        }
        Ok(())
    }

    pub async fn deactivate(&mut self, request_id: &str) -> Result<(), RuntimeError> {
        for role in ordered_roles() {
            self.unload_role(role, request_id).await?;
        }
        if let Some(device) = self
            .entries
            .values()
            .find_map(|entry| entry.binding.execution_policy.preferred_provider.as_deref())
        {
            let _ = self.device_claims.release(device, &self.stack_id);
        }
        self.active = false;
        Ok(())
    }

    fn preview_admission_for_role(
        &self,
        budget: &StackResourceBudget,
        measured_ram_bytes: Option<u64>,
        extra_role: Option<BrainiakRole>,
    ) -> AdmissionDecision {
        let mut selected = Vec::new();
        for (role, entry) in &self.entries {
            let resident =
                entry.binding.enabled && entry.binding.load_policy != LoadPolicy::OnDemand;
            let extra = extra_role == Some(*role) && entry.metadata.is_none();
            if (resident || extra) && !selected.iter().any(|selected_role| selected_role == role) {
                selected.push(*role);
            }
        }

        let mut estimated_ram_bytes = 0u64;
        let mut disk_bytes = 0u64;
        let mut effective_batch_size = usize::MAX;
        let mut allowed_loaded_models = budget.max_loaded_models;
        let mut allowed_ram_bytes = budget.max_ram_bytes;
        let mut allowed_disk_bytes = budget.max_disk_bytes;
        let mut allowed_batch_size = budget.max_batch_size;
        for role in &selected {
            let entry = &self.entries[role];
            let recipe = &entry.request.recipe;
            estimated_ram_bytes = estimated_ram_bytes.saturating_add(recipe.peak_ram.bytes);
            disk_bytes = disk_bytes.saturating_add(recipe.installed.bytes);
            effective_batch_size =
                effective_batch_size.min(entry.binding.resource_budget.max_batch_size);
            allowed_loaded_models =
                allowed_loaded_models.min(entry.binding.resource_budget.max_loaded_models);
            allowed_ram_bytes = allowed_ram_bytes.min(entry.binding.resource_budget.max_ram_bytes);
            allowed_disk_bytes =
                allowed_disk_bytes.min(entry.binding.resource_budget.max_disk_bytes);
            allowed_batch_size =
                allowed_batch_size.min(entry.binding.resource_budget.max_batch_size);
        }
        let loaded_models = selected.len();
        let overhead = budget
            .runtime_overhead_bytes
            .saturating_add(budget.provider_overhead_bytes)
            .saturating_mul(loaded_models as u64);
        estimated_ram_bytes = estimated_ram_bytes.saturating_add(overhead);
        let cost = StackResourceCost {
            loaded_models,
            estimated_ram_bytes,
            measured_ram_bytes,
            disk_bytes,
            effective_batch_size: if selected.is_empty() {
                0
            } else {
                effective_batch_size
            },
            power_mode: budget.power_mode,
            exclusive_device: budget.exclusive_device.clone(),
        };
        let mut reasons = budget.validate();
        let admitted_ram = measured_ram_bytes.unwrap_or(estimated_ram_bytes);
        if loaded_models > allowed_loaded_models {
            reasons.push(format!(
                "loaded model estimate {} exceeds limit {}",
                loaded_models, allowed_loaded_models
            ));
        }
        if admitted_ram > allowed_ram_bytes {
            let source = if measured_ram_bytes.is_some() {
                "measured"
            } else {
                "estimated"
            };
            reasons.push(format!(
                "{source} RAM {} exceeds limit {}",
                admitted_ram, allowed_ram_bytes
            ));
        }
        if disk_bytes > allowed_disk_bytes {
            reasons.push(format!(
                "disk estimate {} exceeds limit {}",
                disk_bytes, allowed_disk_bytes
            ));
        }
        if cost.effective_batch_size > allowed_batch_size {
            reasons.push(format!(
                "effective batch size {} exceeds limit {}",
                cost.effective_batch_size, allowed_batch_size
            ));
        }
        if let Some(device) = budget.exclusive_device.as_deref()
            && let Ok(claims) = self.device_claims.claims.lock()
            && let Some(owner) = claims.get(device)
            && owner != &self.stack_id
        {
            reasons.push(format!(
                "exclusive device '{device}' is already claimed by stack '{owner}'"
            ));
        }
        AdmissionDecision {
            admitted: reasons.is_empty(),
            cost,
            reasons,
        }
    }

    async fn load_role_inner(&mut self, role: BrainiakRole) -> Result<(), RuntimeError> {
        let entry = self.entries.get_mut(&role).ok_or_else(|| {
            RuntimeError::InvalidRequest(format!("role {:?} is not configured", role))
        })?;
        if entry.metadata.is_some() {
            return Ok(());
        }
        entry.failure_reason = None;
        let result = self.runtime.load(entry.request.clone()).await;
        match result {
            Ok(metadata) => {
                entry.metadata = Some(metadata);
                Ok(())
            }
            Err(error) => {
                entry.failure_reason = Some(error.to_string());
                Err(error)
            }
        }
    }

    async fn rollback(&mut self, loaded_roles: &[BrainiakRole], request_id: &str) {
        for role in loaded_roles.iter().rev().copied() {
            let _ = self
                .unload_role(role, &format!("{request_id}:{role:?}:rollback"))
                .await;
        }
    }

    fn publish(&self, kind: ModelProgressKind, request_id: &str, details: ProgressDetails) {
        let _ = self.progress.publish(kind, request_id, details);
    }
}

fn ordered_roles() -> [BrainiakRole; 6] {
    [
        BrainiakRole::Embedding,
        BrainiakRole::Reranker,
        BrainiakRole::Summarizer,
        BrainiakRole::Classifier,
        BrainiakRole::Router,
        BrainiakRole::Generation,
    ]
}

fn role_name(role: BrainiakRole) -> String {
    serde_json::to_string(&role)
        .unwrap_or_else(|_| "unknown".to_string())
        .trim_matches('"')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_models::{
        ExecutionPolicy, HardwareRequirements, ModelFormat, ModelTestLevel, ResourceBudget,
        ResourceEstimate, RuntimeRequirement,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct FakeRuntime {
        loaded: Arc<Mutex<Vec<BrainiakRole>>>,
        fail_role: Option<BrainiakRole>,
    }

    #[async_trait::async_trait]
    impl LocalModelRuntime for FakeRuntime {
        async fn load(
            &self,
            request: RuntimeLoadRequest,
        ) -> Result<RuntimeSessionMetadata, RuntimeError> {
            if self.fail_role == Some(request.role) {
                return Err(RuntimeError::LoadFailed("injected failure".to_string()));
            }
            self.loaded.lock().unwrap().push(request.role);
            Ok(RuntimeSessionMetadata {
                model_id: request.recipe.model_id,
                recipe_id: request.recipe.id,
                role: request.role,
                runtime: "fake".to_string(),
                provider: Some("test".to_string()),
                device: Some("cpu".to_string()),
            })
        }

        async fn unload(&self, session: &RuntimeSessionMetadata) -> Result<(), RuntimeError> {
            self.loaded
                .lock()
                .unwrap()
                .retain(|role| *role != session.role);
            Ok(())
        }
    }

    fn request_with_cost(
        role: BrainiakRole,
        model_id: &str,
        installed_bytes: u64,
        peak_ram_bytes: u64,
    ) -> RuntimeLoadRequest {
        RuntimeLoadRequest {
            recipe: brainiak_models::ModelRecipe {
                id: format!("{model_id}-recipe"),
                model_id: model_id.to_string(),
                format: ModelFormat::Onnx,
                revision: "test-revision".to_string(),
                runtime: RuntimeRequirement {
                    name: "fake".to_string(),
                    minimum_version: None,
                },
                execution_providers: vec!["cpu".to_string()],
                artifacts: vec![],
                download: ResourceEstimate {
                    bytes: 0,
                    provenance: "test".to_string(),
                },
                installed: ResourceEstimate {
                    bytes: installed_bytes,
                    provenance: "test".to_string(),
                },
                peak_ram: ResourceEstimate {
                    bytes: peak_ram_bytes,
                    provenance: "test".to_string(),
                },
                hardware: HardwareRequirements {
                    cpu: true,
                    ..Default::default()
                },
                smoke_test: None,
                test_levels: vec![ModelTestLevel::UpstreamTested],
            },
            role,
            install_root: "unused".into(),
        }
    }

    fn request(role: BrainiakRole, model_id: &str) -> RuntimeLoadRequest {
        request_with_cost(role, model_id, 100, 200)
    }

    fn binding(role: BrainiakRole, model_id: &str, load_policy: LoadPolicy) -> RoleBinding {
        RoleBinding {
            role,
            model_id: model_id.to_string(),
            enabled: true,
            load_policy,
            execution_policy: ExecutionPolicy {
                preferred_provider: Some("cpu".to_string()),
                fallback_providers: vec![],
                allow_fallback: false,
            },
            resource_budget: ResourceBudget {
                max_loaded_models: 2,
                max_ram_bytes: 1_000,
                max_disk_bytes: 1_000,
                max_batch_size: 4,
            },
        }
    }

    #[tokio::test]
    async fn activation_loads_only_resident_policies_and_on_demand_is_explicit() {
        let runtime = FakeRuntime::default();
        let loaded = runtime.loaded.clone();
        let mut manager =
            ModelStackManager::new(runtime, "stack", ModelProgressBus::default()).unwrap();
        manager
            .bind(
                binding(
                    BrainiakRole::Embedding,
                    "embedding",
                    LoadPolicy::AlwaysLoaded,
                ),
                request(BrainiakRole::Embedding, "embedding"),
            )
            .unwrap();
        manager
            .bind(
                binding(BrainiakRole::Reranker, "reranker", LoadPolicy::OnDemand),
                request(BrainiakRole::Reranker, "reranker"),
            )
            .unwrap();

        let report = manager.activate("activate-1").await.unwrap();
        assert!(report.activated);
        assert_eq!(*loaded.lock().unwrap(), vec![BrainiakRole::Embedding]);
        assert!(manager.state(BrainiakRole::Embedding).unwrap().loaded);
        assert!(!manager.state(BrainiakRole::Reranker).unwrap().loaded);

        manager
            .load_role(BrainiakRole::Reranker, "load-1")
            .await
            .unwrap();
        assert_eq!(
            *loaded.lock().unwrap(),
            vec![BrainiakRole::Embedding, BrainiakRole::Reranker]
        );
        manager
            .unload_role(BrainiakRole::Reranker, "unload-1")
            .await
            .unwrap();
        assert!(!manager.state(BrainiakRole::Reranker).unwrap().loaded);
        assert_eq!(
            manager.state(BrainiakRole::Reranker).unwrap().load_policy,
            LoadPolicy::OnDemand
        );
    }

    #[tokio::test]
    async fn failed_activation_rolls_back_already_loaded_roles() {
        let runtime = FakeRuntime {
            fail_role: Some(BrainiakRole::Reranker),
            ..Default::default()
        };
        let loaded = runtime.loaded.clone();
        let mut manager =
            ModelStackManager::new(runtime, "stack", ModelProgressBus::default()).unwrap();
        manager
            .bind(
                binding(
                    BrainiakRole::Embedding,
                    "embedding",
                    LoadPolicy::AlwaysLoaded,
                ),
                request(BrainiakRole::Embedding, "embedding"),
            )
            .unwrap();
        manager
            .bind(
                binding(BrainiakRole::Reranker, "reranker", LoadPolicy::KeepWarm),
                request(BrainiakRole::Reranker, "reranker"),
            )
            .unwrap();
        let report = manager.activate("activate-2").await.unwrap();
        assert!(!report.activated);
        assert_eq!(report.failed_role, Some(BrainiakRole::Reranker));
        assert!(loaded.lock().unwrap().is_empty());
        assert!(!manager.is_active());
        assert!(!manager.state(BrainiakRole::Embedding).unwrap().loaded);
        assert!(
            manager
                .state(BrainiakRole::Reranker)
                .unwrap()
                .failure_reason
                .is_some()
        );
    }

    #[tokio::test]
    async fn deactivation_unloads_without_removing_role_configuration() {
        let mut manager =
            ModelStackManager::new(FakeRuntime::default(), "stack", ModelProgressBus::default())
                .unwrap();
        manager
            .bind(
                binding(BrainiakRole::Embedding, "embedding", LoadPolicy::KeepWarm),
                request(BrainiakRole::Embedding, "embedding"),
            )
            .unwrap();
        manager.activate("activate-3").await.unwrap();
        manager.deactivate("deactivate-1").await.unwrap();
        let state = manager.state(BrainiakRole::Embedding).unwrap();
        assert!(!state.loaded);
        assert_eq!(state.model_id, "embedding");
        assert_eq!(state.load_policy, LoadPolicy::KeepWarm);
    }

    #[test]
    fn admission_reports_aggregate_estimates_and_measured_ram() {
        let mut manager =
            ModelStackManager::new(FakeRuntime::default(), "stack", ModelProgressBus::default())
                .unwrap();
        let mut embedding_binding = binding(
            BrainiakRole::Embedding,
            "embedding",
            LoadPolicy::AlwaysLoaded,
        );
        embedding_binding.resource_budget.max_ram_bytes = 2_000;
        embedding_binding.resource_budget.max_disk_bytes = 2_000;
        let mut reranker_binding =
            binding(BrainiakRole::Reranker, "reranker", LoadPolicy::AlwaysLoaded);
        reranker_binding.resource_budget.max_ram_bytes = 2_000;
        reranker_binding.resource_budget.max_disk_bytes = 2_000;
        manager
            .bind(
                embedding_binding,
                request_with_cost(BrainiakRole::Embedding, "embedding", 300, 400),
            )
            .unwrap();
        manager
            .bind(
                reranker_binding,
                request_with_cost(BrainiakRole::Reranker, "reranker", 500, 600),
            )
            .unwrap();
        let decision = manager.preview_admission(
            &StackResourceBudget {
                max_loaded_models: 2,
                max_ram_bytes: 2_000,
                max_disk_bytes: 1_000,
                max_batch_size: 4,
                runtime_overhead_bytes: 50,
                provider_overhead_bytes: 25,
                ..Default::default()
            },
            Some(1_100),
        );
        assert!(decision.admitted);
        assert_eq!(decision.cost.loaded_models, 2);
        assert_eq!(decision.cost.estimated_ram_bytes, 1_150);
        assert_eq!(decision.cost.measured_ram_bytes, Some(1_100));
        assert_eq!(decision.cost.disk_bytes, 800);
        assert_eq!(decision.cost.effective_batch_size, 4);
    }

    #[test]
    fn admission_rejects_ram_disk_model_count_batch_and_device_conflicts() {
        let claims = DeviceClaims::default();
        claims.claim("npu0", "other-stack").unwrap();
        let mut manager =
            ModelStackManager::new(FakeRuntime::default(), "stack", ModelProgressBus::default())
                .unwrap();
        manager.device_claims = claims;
        manager
            .bind(
                binding(
                    BrainiakRole::Embedding,
                    "embedding",
                    LoadPolicy::AlwaysLoaded,
                ),
                request_with_cost(BrainiakRole::Embedding, "embedding", 700, 900),
            )
            .unwrap();
        manager
            .bind(
                binding(BrainiakRole::Reranker, "reranker", LoadPolicy::AlwaysLoaded),
                request_with_cost(BrainiakRole::Reranker, "reranker", 700, 900),
            )
            .unwrap();
        let decision = manager.preview_admission(
            &StackResourceBudget {
                max_loaded_models: 1,
                max_ram_bytes: 1_000,
                max_disk_bytes: 1_000,
                max_batch_size: 1,
                exclusive_device: Some("npu0".to_string()),
                ..Default::default()
            },
            Some(2_000),
        );
        assert!(!decision.admitted);
        assert!(
            decision
                .reasons
                .iter()
                .any(|reason| reason.contains("loaded model"))
        );
        assert!(decision.reasons.iter().any(|reason| reason.contains("RAM")));
        assert!(
            decision
                .reasons
                .iter()
                .any(|reason| reason.contains("disk"))
        );
        assert!(
            decision
                .reasons
                .iter()
                .any(|reason| reason.contains("device"))
        );
    }

    #[tokio::test]
    async fn activation_rejects_budget_before_runtime_load() {
        let runtime = FakeRuntime::default();
        let loaded = runtime.loaded.clone();
        let mut manager =
            ModelStackManager::new(runtime, "stack", ModelProgressBus::default()).unwrap();
        manager
            .bind(
                binding(
                    BrainiakRole::Embedding,
                    "embedding",
                    LoadPolicy::AlwaysLoaded,
                ),
                request_with_cost(BrainiakRole::Embedding, "embedding", 100, 2_000),
            )
            .unwrap();
        let report = manager
            .activate_with_budget(
                "activate-budget",
                &StackResourceBudget {
                    max_loaded_models: 1,
                    max_ram_bytes: 1_000,
                    max_disk_bytes: 1_000,
                    max_batch_size: 4,
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        assert!(!report.activated);
        assert!(loaded.lock().unwrap().is_empty());
        assert!(
            report
                .failure_reason
                .as_deref()
                .unwrap_or_default()
                .contains("RAM")
        );
    }
}
