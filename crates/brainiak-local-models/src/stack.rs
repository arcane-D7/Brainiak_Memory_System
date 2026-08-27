use crate::{LocalModelRuntime, RuntimeError, RuntimeLoadRequest, RuntimeSessionMetadata};
use brainiak_models::{
    BrainiakRole, LoadPolicy, ModelProgressBus, ModelProgressKind, ProgressDetails, RoleBinding,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
        })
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
        })
    }

    pub async fn load_role(
        &mut self,
        role: BrainiakRole,
        request_id: &str,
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
        self.active = false;
        Ok(())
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

    fn request(role: BrainiakRole, model_id: &str) -> RuntimeLoadRequest {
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
                    bytes: 0,
                    provenance: "test".to_string(),
                },
                peak_ram: ResourceEstimate {
                    bytes: 0,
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
}
