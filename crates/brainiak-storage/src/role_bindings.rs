use crate::{Result, Storage, StorageError};
use brainiak_models::{BrainiakRole, DataFlowPolicy, ModelCapability, ResourceBudget, RoleBinding};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleBindingView {
    pub workspace_id: String,
    pub role: BrainiakRole,
    pub model_id: String,
    pub capability: ModelCapability,
    pub enabled: bool,
    pub required: bool,
    pub load_policy: brainiak_models::LoadPolicy,
    pub execution_policy: brainiak_models::ExecutionPolicy,
    pub resource_budget: ResourceBudget,
    pub data_flow: DataFlowPolicy,
    pub status: String,
}

impl RoleBindingView {
    fn from_binding(workspace_id: &str, binding: RoleBinding) -> Self {
        let status = if binding.enabled {
            "enabled"
        } else {
            "disabled"
        };
        Self {
            workspace_id: workspace_id.to_string(),
            role: binding.role,
            model_id: binding.model_id,
            capability: binding.role.capability(),
            enabled: binding.enabled,
            required: binding.required,
            load_policy: binding.load_policy,
            execution_policy: binding.execution_policy,
            resource_budget: binding.resource_budget,
            data_flow: binding.data_flow,
            status: status.to_string(),
        }
    }
}

fn role_key(role: BrainiakRole) -> Result<String> {
    Ok(serde_json::to_string(&role)?.trim_matches('"').to_string())
}

impl Storage {
    pub fn save_role_binding(
        &self,
        workspace_id: &str,
        binding: &RoleBinding,
    ) -> Result<RoleBindingView> {
        if workspace_id.trim().is_empty() {
            return Err(StorageError::QueryFailed(
                "workspace ID must not be empty".to_string(),
            ));
        }
        let descriptor = self
            .get_model_descriptor(&binding.model_id)?
            .ok_or_else(|| StorageError::NotFound(binding.model_id.clone()))?;
        binding
            .validate(&descriptor)
            .map_err(|error| StorageError::QueryFailed(error.to_string()))?;
        // Data-flow enforcement uses the persisted recipe when one exists;
        // descriptors alone are not enough because remoteness is a recipe
        // property (RemoteOpenAiCompatible format).
        let recipe = self.get_latest_model_recipe(&binding.model_id)?;
        if let Some(recipe) = recipe {
            binding
                .validate_data_flow(&recipe)
                .map_err(|error| StorageError::QueryFailed(error.to_string()))?;
        } else if binding.data_flow == DataFlowPolicy::RemoteConfirmed
            && descriptor.capabilities.is_empty()
        {
            return Err(StorageError::QueryFailed(
                "remote confirmation requires a registered recipe".to_string(),
            ));
        }
        let role = role_key(binding.role)?;
        let binding_json = serde_json::to_string(binding)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO model_role_bindings(
               workspace_id, role, model_id, binding_json, enabled, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(workspace_id, role) DO UPDATE SET
               model_id=excluded.model_id,
               binding_json=excluded.binding_json,
               enabled=excluded.enabled,
               updated_at=excluded.updated_at",
            params![
                workspace_id,
                role,
                binding.model_id,
                binding_json,
                binding.enabled as i64,
                now,
            ],
        )?;
        Ok(RoleBindingView::from_binding(workspace_id, binding.clone()))
    }

    pub fn get_role_binding(
        &self,
        workspace_id: &str,
        role: BrainiakRole,
    ) -> Result<Option<RoleBindingView>> {
        let role = role_key(role)?;
        let mut statement = self.conn.prepare(
            "SELECT binding_json FROM model_role_bindings
             WHERE workspace_id=?1 AND role=?2",
        )?;
        let mut rows = statement.query(params![workspace_id, role])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let binding_json: String = row.get(0)?;
        let binding: RoleBinding = serde_json::from_str(&binding_json)?;
        Ok(Some(RoleBindingView::from_binding(workspace_id, binding)))
    }

    pub fn list_role_bindings(&self, workspace_id: &str) -> Result<Vec<RoleBindingView>> {
        let mut statement = self.conn.prepare(
            "SELECT binding_json FROM model_role_bindings
             WHERE workspace_id=?1 ORDER BY role",
        )?;
        let rows = statement.query_map(params![workspace_id], |row| {
            let binding_json: String = row.get(0)?;
            let binding: RoleBinding = serde_json::from_str(&binding_json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            Ok(RoleBindingView::from_binding(workspace_id, binding))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_role_binding(&self, workspace_id: &str, role: BrainiakRole) -> Result<bool> {
        let role = role_key(role)?;
        let deleted = self.conn.execute(
            "DELETE FROM model_role_bindings WHERE workspace_id=?1 AND role=?2",
            params![workspace_id, role],
        )?;
        Ok(deleted > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_models::{
        ExecutionPolicy, LoadPolicy, ModelDescriptor, ModelFormat, ModelTestLevel, ResourceBudget,
        RuntimeRequirement,
    };

    fn descriptor(id: &str, capabilities: Vec<ModelCapability>) -> ModelDescriptor {
        ModelDescriptor {
            id: id.to_string(),
            display_name: id.to_string(),
            publisher: "test".to_string(),
            capabilities,
            languages: vec!["en".to_string()],
            supports_code: true,
            parameter_count: None,
            context_tokens: Some(128),
            native_dimension: Some(4),
            supported_dimensions: vec![4],
            pooling: Some("last_token".to_string()),
            normalization: Some("l2".to_string()),
            quantization: None,
            license: "Apache-2.0".to_string(),
            limitations: vec![],
            test_levels: vec![ModelTestLevel::UpstreamTested],
        }
    }

    fn recipe(
        model_id: &str,
        recipe_id: &str,
        format: ModelFormat,
    ) -> brainiak_models::ModelRecipe {
        brainiak_models::ModelRecipe {
            id: recipe_id.to_string(),
            model_id: model_id.to_string(),
            format,
            revision: "rev-1".to_string(),
            runtime: RuntimeRequirement {
                name: "test".to_string(),
                minimum_version: None,
            },
            execution_providers: vec![],
            artifacts: vec![],
            download: brainiak_models::ResourceEstimate {
                bytes: 0,
                provenance: "test".to_string(),
            },
            installed: brainiak_models::ResourceEstimate {
                bytes: 0,
                provenance: "test".to_string(),
            },
            peak_ram: brainiak_models::ResourceEstimate {
                bytes: 0,
                provenance: "test".to_string(),
            },
            hardware: brainiak_models::HardwareRequirements::default(),
            smoke_test: None,
            test_levels: vec![],
            setup_hint: None,
        }
    }

    fn binding(role: BrainiakRole, model_id: &str, enabled: bool) -> RoleBinding {
        RoleBinding {
            role,
            model_id: model_id.to_string(),
            enabled,
            required: true,
            load_policy: LoadPolicy::OnDemand,
            execution_policy: ExecutionPolicy {
                preferred_provider: Some("cpu".to_string()),
                fallback_providers: vec![],
                allow_fallback: false,
            },
            resource_budget: ResourceBudget {
                max_loaded_models: 2,
                max_ram_bytes: 1024,
                max_disk_bytes: 2048,
                max_batch_size: 4,
            },
            data_flow: DataFlowPolicy::LocalOnly,
        }
    }

    #[test]
    fn remote_recipe_cannot_be_bound_under_local_only_policy() {
        let storage = Storage::open(":memory:").unwrap();
        storage
            .save_model_descriptor(&descriptor(
                "remote-embedding",
                vec![ModelCapability::Embedding],
            ))
            .unwrap();
        storage
            .save_model_recipe(&recipe(
                "remote-embedding",
                "remote-recipe",
                ModelFormat::RemoteOpenAiCompatible,
            ))
            .unwrap();
        let mut remote_binding = binding(BrainiakRole::Embedding, "remote-embedding", true);
        remote_binding.data_flow = DataFlowPolicy::RemoteConfirmed;
        storage
            .save_role_binding("workspace", &remote_binding)
            .unwrap();
        remote_binding.data_flow = DataFlowPolicy::LocalOnly;
        let result = storage.save_role_binding("workspace", &remote_binding);
        assert!(
            matches!(result, Err(StorageError::QueryFailed(message)) if message.contains("local_only"))
        );
    }

    #[test]
    fn local_recipe_cannot_inherit_remote_confirmation() {
        let storage = Storage::open(":memory:").unwrap();
        storage
            .save_model_descriptor(&descriptor(
                "local-embedding",
                vec![ModelCapability::Embedding],
            ))
            .unwrap();
        storage
            .save_model_recipe(&recipe(
                "local-embedding",
                "local-recipe",
                ModelFormat::Onnx,
            ))
            .unwrap();
        let mut local_binding = binding(BrainiakRole::Embedding, "local-embedding", true);
        local_binding.data_flow = DataFlowPolicy::RemoteConfirmed;
        let result = storage.save_role_binding("workspace", &local_binding);
        assert!(
            matches!(result, Err(StorageError::QueryFailed(message)) if message.contains("remote confirmation"))
        );
        local_binding.data_flow = DataFlowPolicy::LocalOnly;
        let view = storage
            .save_role_binding("workspace", &local_binding)
            .unwrap();
        assert_eq!(view.data_flow, DataFlowPolicy::LocalOnly);
    }

    #[test]
    fn bindings_are_independent_and_survive_restart() {
        let storage = Storage::open(":memory:").unwrap();
        storage
            .save_model_descriptor(&descriptor("embedding", vec![ModelCapability::Embedding]))
            .unwrap();
        storage
            .save_model_descriptor(&descriptor("reranker", vec![ModelCapability::Reranker]))
            .unwrap();
        storage
            .save_role_binding(
                "workspace",
                &binding(BrainiakRole::Embedding, "embedding", true),
            )
            .unwrap();
        storage
            .save_role_binding(
                "workspace",
                &binding(BrainiakRole::Reranker, "reranker", false),
            )
            .unwrap();

        let listed = storage.list_role_bindings("workspace").unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].capability, ModelCapability::Embedding);
        assert_eq!(listed[0].status, "enabled");
        assert_eq!(listed[1].status, "disabled");

        let mut updated = binding(BrainiakRole::Embedding, "embedding", false);
        updated.load_policy = LoadPolicy::KeepWarm;
        storage.save_role_binding("workspace", &updated).unwrap();
        let embedding = storage
            .get_role_binding("workspace", BrainiakRole::Embedding)
            .unwrap()
            .unwrap();
        assert!(!embedding.enabled);
        assert_eq!(embedding.load_policy, LoadPolicy::KeepWarm);
        assert!(
            !storage
                .get_role_binding("workspace", BrainiakRole::Reranker)
                .unwrap()
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn invalid_capability_binding_is_rejected() {
        let storage = Storage::open(":memory:").unwrap();
        storage
            .save_model_descriptor(&descriptor("reranker", vec![ModelCapability::Reranker]))
            .unwrap();
        let result = storage.save_role_binding(
            "workspace",
            &binding(BrainiakRole::Embedding, "reranker", true),
        );
        assert!(matches!(result, Err(StorageError::QueryFailed(_))));
    }

    #[test]
    fn missing_binding_can_be_deleted_idempotently() {
        let storage = Storage::open(":memory:").unwrap();
        assert!(
            !storage
                .delete_role_binding("workspace", BrainiakRole::Embedding)
                .unwrap()
        );
    }
}
