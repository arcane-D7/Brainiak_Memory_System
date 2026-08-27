use anyhow::{Result, bail};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::{ChatRequest, ChatResponse, EmbeddingRequest, EmbeddingResponse};

/// Capabilities are explicit because a model family name does not define a role contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelCapability {
    Embedding,
    Reranker,
    Generation,
    Summarization,
    Classifier,
    Router,
}

/// Brainiak roles are independently configurable and may use different models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainiakRole {
    Embedding,
    Reranker,
    Summarizer,
    Classifier,
    Router,
    Generation,
}

impl BrainiakRole {
    pub fn capability(self) -> ModelCapability {
        match self {
            Self::Embedding => ModelCapability::Embedding,
            Self::Reranker => ModelCapability::Reranker,
            Self::Summarizer => ModelCapability::Summarization,
            Self::Classifier => ModelCapability::Classifier,
            Self::Router => ModelCapability::Router,
            Self::Generation => ModelCapability::Generation,
        }
    }
}

/// Artifact formats supported by model recipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFormat {
    RemoteOpenAiCompatible,
    Onnx,
    OpenvinoIr,
    Gguf,
    Model2VecOnnx,
    WindowsAi,
}

/// Runtime requirement declared by a recipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeRequirement {
    pub name: String,
    #[serde(default)]
    pub minimum_version: Option<String>,
}

/// Hardware constraints and supported accelerator classes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HardwareRequirements {
    #[serde(default)]
    pub cpu: bool,
    #[serde(default)]
    pub gpu: bool,
    #[serde(default)]
    pub npu: bool,
    #[serde(default)]
    pub minimum_ram_bytes: Option<u64>,
    #[serde(default)]
    pub operating_systems: Vec<String>,
    #[serde(default)]
    pub architectures: Vec<String>,
}

/// Estimated resource cost with provenance so estimates are not presented as measurements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceEstimate {
    pub bytes: u64,
    pub provenance: String,
}

/// Artifact integrity metadata. Paths are relative to the verified install root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactFile {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
}

/// Independent validation levels for a model or recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelTestLevel {
    UpstreamTested,
    BrainiakSmokeTested,
    BrainiakBenchmarked,
    DeviceCertified,
    ProductionRecommended,
}

/// Immutable model metadata presented to users and clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDescriptor {
    pub id: String,
    pub display_name: String,
    pub publisher: String,
    pub capabilities: Vec<ModelCapability>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub supports_code: bool,
    #[serde(default)]
    pub parameter_count: Option<u64>,
    #[serde(default)]
    pub context_tokens: Option<u32>,
    #[serde(default)]
    pub native_dimension: Option<usize>,
    #[serde(default)]
    pub supported_dimensions: Vec<usize>,
    #[serde(default)]
    pub pooling: Option<String>,
    #[serde(default)]
    pub normalization: Option<String>,
    #[serde(default)]
    pub quantization: Option<String>,
    pub license: String,
    #[serde(default)]
    pub limitations: Vec<String>,
    #[serde(default)]
    pub test_levels: Vec<ModelTestLevel>,
}

impl ModelDescriptor {
    pub fn supports(&self, capability: ModelCapability) -> bool {
        self.capabilities.contains(&capability)
    }

    pub fn supports_role(&self, role: BrainiakRole) -> bool {
        self.supports(role.capability())
    }

    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            bail!("model descriptor id must not be empty");
        }
        if self.display_name.trim().is_empty() {
            bail!(
                "model descriptor '{}' display_name must not be empty",
                self.id
            );
        }
        if self.publisher.trim().is_empty() {
            bail!("model descriptor '{}' publisher must not be empty", self.id);
        }
        if self.capabilities.is_empty() {
            bail!(
                "model descriptor '{}' must declare at least one capability",
                self.id
            );
        }
        if self.license.trim().is_empty() {
            bail!("model descriptor '{}' license must not be empty", self.id);
        }
        if self.supported_dimensions.contains(&0) {
            bail!("model descriptor '{}' contains a zero dimension", self.id);
        }
        Ok(())
    }
}

/// Download and runtime instructions for one platform-specific model artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRecipe {
    pub id: String,
    pub model_id: String,
    pub format: ModelFormat,
    pub revision: String,
    pub runtime: RuntimeRequirement,
    #[serde(default)]
    pub execution_providers: Vec<String>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactFile>,
    pub download: ResourceEstimate,
    pub installed: ResourceEstimate,
    pub peak_ram: ResourceEstimate,
    pub hardware: HardwareRequirements,
    #[serde(default)]
    pub smoke_test: Option<String>,
    #[serde(default)]
    pub test_levels: Vec<ModelTestLevel>,
}

impl ModelRecipe {
    pub fn validate(&self, descriptor: &ModelDescriptor) -> Result<()> {
        descriptor.validate()?;
        if self.id.trim().is_empty() {
            bail!("model recipe id must not be empty");
        }
        if self.model_id != descriptor.id {
            bail!(
                "recipe '{}' references model '{}' but descriptor is '{}'",
                self.id,
                self.model_id,
                descriptor.id
            );
        }
        if self.revision.trim().is_empty() {
            bail!("model recipe '{}' revision must not be empty", self.id);
        }
        if self.runtime.name.trim().is_empty() {
            bail!("model recipe '{}' runtime name must not be empty", self.id);
        }
        for artifact in &self.artifacts {
            if artifact.path.trim().is_empty() || artifact.path.contains("..") {
                bail!(
                    "model recipe '{}' contains an unsafe artifact path",
                    self.id
                );
            }
            if artifact.sha256.len() != 64
                || !artifact
                    .sha256
                    .chars()
                    .all(|character| character.is_ascii_hexdigit())
            {
                bail!("model recipe '{}' contains an invalid SHA-256", self.id);
            }
        }
        if matches!(self.format, ModelFormat::RemoteOpenAiCompatible) && !self.artifacts.is_empty()
        {
            bail!(
                "remote recipe '{}' must not contain local artifacts",
                self.id
            );
        }
        if !descriptor
            .capabilities
            .iter()
            .any(|capability| self.supports_capability(*capability))
        {
            bail!(
                "recipe '{}' does not expose a descriptor capability",
                self.id
            );
        }
        Ok(())
    }

    fn supports_capability(&self, _capability: ModelCapability) -> bool {
        true
    }
}

/// A catalog descriptor plus one or more platform-specific recipes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCatalogEntry {
    pub descriptor: ModelDescriptor,
    pub recipes: Vec<ModelRecipe>,
}

/// Versioned, application-approved catalog document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCatalog {
    pub schema_version: u32,
    pub catalog_revision: String,
    #[serde(default)]
    pub signature: Option<String>,
    pub entries: Vec<ModelCatalogEntry>,
}

impl ModelCatalog {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;

    pub fn validate(&self, approved_revision: Option<&str>) -> Result<()> {
        if self.schema_version != Self::CURRENT_SCHEMA_VERSION {
            bail!(
                "unsupported model catalog schema version {}",
                self.schema_version
            );
        }
        if self.catalog_revision.trim().is_empty() {
            bail!("model catalog revision must not be empty");
        }
        if let Some(approved) = approved_revision
            && approved != self.catalog_revision
        {
            bail!(
                "model catalog revision '{}' is not the approved revision '{}'",
                self.catalog_revision,
                approved
            );
        }
        let mut model_ids = HashSet::new();
        let mut recipe_ids = HashSet::new();
        for entry in &self.entries {
            entry.descriptor.validate()?;
            if !model_ids.insert(entry.descriptor.id.as_str()) {
                bail!("duplicate model descriptor '{}'", entry.descriptor.id)
            }
            if entry.recipes.is_empty() {
                bail!("model '{}' has no recipes", entry.descriptor.id);
            }
            for recipe in &entry.recipes {
                if !recipe_ids.insert(recipe.id.as_str()) {
                    bail!("duplicate model recipe '{}'", recipe.id)
                }
                recipe.validate(&entry.descriptor)?;
            }
        }
        Ok(())
    }
}

/// A per-role binding that can be enabled independently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleBinding {
    pub role: BrainiakRole,
    pub model_id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub load_policy: LoadPolicy,
    pub execution_policy: ExecutionPolicy,
    pub resource_budget: ResourceBudget,
}

impl RoleBinding {
    pub fn validate(&self, descriptor: &ModelDescriptor) -> Result<()> {
        if self.model_id != descriptor.id {
            bail!("role binding model does not match descriptor");
        }
        if !descriptor.supports_role(self.role) {
            bail!(
                "model '{}' does not support role {:?}",
                descriptor.id,
                self.role
            );
        }
        self.resource_budget.validate()
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadPolicy {
    OnDemand,
    KeepWarm,
    AlwaysLoaded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionPolicy {
    #[serde(default)]
    pub preferred_provider: Option<String>,
    #[serde(default)]
    pub fallback_providers: Vec<String>,
    #[serde(default)]
    pub allow_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceBudget {
    pub max_loaded_models: usize,
    pub max_ram_bytes: u64,
    pub max_disk_bytes: u64,
    pub max_batch_size: usize,
}

impl ResourceBudget {
    pub fn validate(&self) -> Result<()> {
        if self.max_loaded_models == 0 {
            bail!("resource budget must allow at least one loaded model");
        }
        if self.max_ram_bytes == 0 || self.max_disk_bytes == 0 || self.max_batch_size == 0 {
            bail!("resource budget limits must be greater than zero");
        }
        Ok(())
    }
}

/// Complete identity of one vector space and its generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorSpaceManifest {
    pub schema_version: u32,
    pub vector_space_id: String,
    pub workspace_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    pub provider_id: String,
    pub provider_kind: String,
    pub model_id: String,
    pub model_revision: String,
    #[serde(default)]
    pub quantization: Option<String>,
    pub dimension: usize,
    pub data_type: String,
    pub pooling: String,
    pub normalization: String,
    pub distance_metric: String,
    #[serde(default)]
    pub instruction_template: Option<String>,
    pub chunking_revision: String,
    pub parser_revision: String,
    pub index_generation: u64,
}

impl VectorSpaceManifest {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != Self::CURRENT_SCHEMA_VERSION {
            bail!(
                "unsupported vector-space schema version {}",
                self.schema_version
            );
        }
        for (name, value) in [
            ("vector_space_id", self.vector_space_id.as_str()),
            ("workspace_id", self.workspace_id.as_str()),
            ("provider_id", self.provider_id.as_str()),
            ("provider_kind", self.provider_kind.as_str()),
            ("model_id", self.model_id.as_str()),
            ("model_revision", self.model_revision.as_str()),
            ("data_type", self.data_type.as_str()),
            ("pooling", self.pooling.as_str()),
            ("normalization", self.normalization.as_str()),
            ("distance_metric", self.distance_metric.as_str()),
            ("chunking_revision", self.chunking_revision.as_str()),
            ("parser_revision", self.parser_revision.as_str()),
        ] {
            if value.trim().is_empty() {
                bail!("vector-space field '{}' must not be empty", name);
            }
        }
        if self.dimension == 0 {
            bail!("vector-space dimension must be greater than zero");
        }
        Ok(())
    }

    pub fn is_compatible_with(&self, other: &Self) -> bool {
        self.provider_id == other.provider_id
            && self.provider_kind == other.provider_kind
            && self.model_id == other.model_id
            && self.model_revision == other.model_revision
            && self.quantization == other.quantization
            && self.dimension == other.dimension
            && self.data_type == other.data_type
            && self.pooling == other.pooling
            && self.normalization == other.normalization
            && self.distance_metric == other.distance_metric
            && self.instruction_template == other.instruction_template
            && self.chunking_revision == other.chunking_revision
            && self.parser_revision == other.parser_revision
    }

    pub fn cache_namespace(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
            self.workspace_id,
            self.project_id.as_deref().unwrap_or(""),
            self.vector_space_id,
            self.provider_id,
            self.model_id,
            self.model_revision,
            self.quantization.as_deref().unwrap_or(""),
            self.dimension,
            self.data_type,
            self.pooling,
            self.normalization,
            self.index_generation
        )
    }
}

/// Provider port for the embedding role.
#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse>;
}

/// Provider port for query/candidate reranking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RerankRequest {
    pub query: String,
    pub candidates: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RerankResponse {
    pub scores: Vec<f32>,
    pub model: String,
}

#[async_trait]
pub trait RerankerProvider: Send + Sync {
    async fn rerank(&self, request: RerankRequest) -> Result<RerankResponse>;
}

/// Provider port for generation and summarization roles.
#[async_trait]
pub trait GenerationProvider: Send + Sync {
    async fn generate(&self, request: ChatRequest) -> Result<ChatResponse>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(capabilities: Vec<ModelCapability>) -> ModelDescriptor {
        ModelDescriptor {
            id: "qwen3-test".to_string(),
            display_name: "Qwen3 Test".to_string(),
            publisher: "Brainiak".to_string(),
            capabilities,
            languages: vec!["en".to_string(), "pt".to_string()],
            supports_code: true,
            parameter_count: Some(600_000_000),
            context_tokens: Some(32_768),
            native_dimension: Some(1024),
            supported_dimensions: vec![512, 1024],
            pooling: Some("last_token".to_string()),
            normalization: Some("l2".to_string()),
            quantization: Some("int8".to_string()),
            license: "Apache-2.0".to_string(),
            limitations: vec!["Requires tokenizer compatibility".to_string()],
            test_levels: vec![ModelTestLevel::UpstreamTested],
        }
    }

    fn budget() -> ResourceBudget {
        ResourceBudget {
            max_loaded_models: 2,
            max_ram_bytes: 2 * 1024 * 1024 * 1024,
            max_disk_bytes: 4 * 1024 * 1024 * 1024,
            max_batch_size: 32,
        }
    }

    fn manifest(dimension: usize) -> VectorSpaceManifest {
        VectorSpaceManifest {
            schema_version: 1,
            vector_space_id: "qwen3-test-512".to_string(),
            workspace_id: "workspace".to_string(),
            project_id: Some("project".to_string()),
            provider_id: "local".to_string(),
            provider_kind: "openvino".to_string(),
            model_id: "qwen3-test".to_string(),
            model_revision: "revision-1".to_string(),
            quantization: Some("int8".to_string()),
            dimension,
            data_type: "f32".to_string(),
            pooling: "last_token".to_string(),
            normalization: "l2".to_string(),
            distance_metric: "cosine".to_string(),
            instruction_template: None,
            chunking_revision: "chunker-1".to_string(),
            parser_revision: "parser-1".to_string(),
            index_generation: 1,
        }
    }

    #[test]
    fn role_maps_to_explicit_capability() {
        assert_eq!(
            BrainiakRole::Summarizer.capability(),
            ModelCapability::Summarization
        );
        assert_eq!(
            BrainiakRole::Embedding.capability(),
            ModelCapability::Embedding
        );
    }

    #[test]
    fn valid_role_binding_is_accepted() {
        let model = descriptor(vec![ModelCapability::Embedding, ModelCapability::Reranker]);
        let binding = RoleBinding {
            role: BrainiakRole::Embedding,
            model_id: model.id.clone(),
            enabled: true,
            load_policy: LoadPolicy::AlwaysLoaded,
            execution_policy: ExecutionPolicy {
                preferred_provider: Some("npu".to_string()),
                fallback_providers: vec!["cpu".to_string()],
                allow_fallback: true,
            },
            resource_budget: budget(),
        };
        assert!(binding.validate(&model).is_ok());
    }

    #[test]
    fn incompatible_role_binding_is_rejected() {
        let model = descriptor(vec![ModelCapability::Embedding]);
        let binding = RoleBinding {
            role: BrainiakRole::Reranker,
            model_id: model.id.clone(),
            enabled: true,
            load_policy: LoadPolicy::OnDemand,
            execution_policy: ExecutionPolicy {
                preferred_provider: None,
                fallback_providers: vec![],
                allow_fallback: false,
            },
            resource_budget: budget(),
        };
        assert!(binding.validate(&model).is_err());
    }

    #[test]
    fn remote_recipe_cannot_contain_local_artifacts() {
        let model = descriptor(vec![ModelCapability::Embedding]);
        let recipe = ModelRecipe {
            id: "remote".to_string(),
            model_id: model.id.clone(),
            format: ModelFormat::RemoteOpenAiCompatible,
            revision: "provider-config".to_string(),
            runtime: RuntimeRequirement {
                name: "remote".to_string(),
                minimum_version: None,
            },
            execution_providers: vec![],
            artifacts: vec![ArtifactFile {
                path: "model.bin".to_string(),
                sha256: "a".repeat(64),
                size_bytes: 1,
            }],
            download: ResourceEstimate {
                bytes: 0,
                provenance: "remote".to_string(),
            },
            installed: ResourceEstimate {
                bytes: 0,
                provenance: "remote".to_string(),
            },
            peak_ram: ResourceEstimate {
                bytes: 0,
                provenance: "provider".to_string(),
            },
            hardware: HardwareRequirements::default(),
            smoke_test: None,
            test_levels: vec![],
        };
        assert!(recipe.validate(&model).is_err());
    }

    #[test]
    fn catalog_rejects_duplicate_models_and_wrong_revision() {
        let model = descriptor(vec![ModelCapability::Embedding]);
        let recipe = ModelRecipe {
            id: "recipe".to_string(),
            model_id: model.id.clone(),
            format: ModelFormat::Onnx,
            revision: "revision-1".to_string(),
            runtime: RuntimeRequirement {
                name: "onnxruntime".to_string(),
                minimum_version: Some("1".to_string()),
            },
            execution_providers: vec!["cpu".to_string()],
            artifacts: vec![ArtifactFile {
                path: "model.onnx".to_string(),
                sha256: "a".repeat(64),
                size_bytes: 1,
            }],
            download: ResourceEstimate {
                bytes: 1,
                provenance: "fixture".to_string(),
            },
            installed: ResourceEstimate {
                bytes: 1,
                provenance: "fixture".to_string(),
            },
            peak_ram: ResourceEstimate {
                bytes: 1,
                provenance: "fixture".to_string(),
            },
            hardware: HardwareRequirements {
                cpu: true,
                ..Default::default()
            },
            smoke_test: Some("load".to_string()),
            test_levels: vec![],
        };
        let catalog = ModelCatalog {
            schema_version: 1,
            catalog_revision: "catalog-1".to_string(),
            signature: None,
            entries: vec![
                ModelCatalogEntry {
                    descriptor: model.clone(),
                    recipes: vec![recipe.clone()],
                },
                ModelCatalogEntry {
                    descriptor: model,
                    recipes: vec![ModelRecipe {
                        id: "recipe-2".to_string(),
                        ..recipe
                    }],
                },
            ],
        };
        assert!(catalog.validate(Some("catalog-2")).is_err());
        assert!(catalog.validate(Some("catalog-1")).is_err());
    }

    #[test]
    fn vector_manifest_rejects_zero_dimension_and_isolates_dimensions() {
        let valid = manifest(512);
        assert!(valid.validate().is_ok());
        assert!(!valid.is_compatible_with(&manifest(1024)));
        let invalid = manifest(0);
        assert!(invalid.validate().is_err());
        assert!(valid.cache_namespace().contains("512"));
    }

    #[test]
    fn vector_manifest_detects_revision_and_pooling_changes() {
        let valid = manifest(512);
        let mut changed = valid.clone();
        changed.model_revision = "revision-2".to_string();
        assert!(!valid.is_compatible_with(&changed));
        changed = valid.clone();
        changed.pooling = "mean".to_string();
        assert!(!valid.is_compatible_with(&changed));
    }
}
