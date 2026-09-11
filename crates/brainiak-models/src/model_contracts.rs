use anyhow::{Result, bail};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Component, Path};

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
    /// Optional upstream download location (e.g. Hugging Face resolve URL).
    /// Catalog metadata only — Brainiak never auto-downloads from this field;
    /// it exists so agents and users can fetch the artifact themselves.
    #[serde(default)]
    pub source_url: Option<String>,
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
    /// Human/agent-readable guidance for obtaining and wiring up this recipe
    /// when automated install is unavailable (e.g. ollama pull, llama.cpp server,
    /// Hugging Face download with unknown-yet SHA-256).
    #[serde(default)]
    pub setup_hint: Option<String>,
}

impl ModelRecipe {
    pub fn validate(&self, descriptor: &ModelDescriptor) -> Result<()> {
        descriptor.validate()?;
        validate_catalog_text("recipe id", &self.id)?;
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
        validate_catalog_text("recipe revision", &self.revision)?;
        if self.revision.trim().is_empty() {
            bail!("model recipe '{}' revision must not be empty", self.id);
        }
        validate_catalog_text("runtime name", &self.runtime.name)?;
        if self.runtime.name.trim().is_empty() {
            bail!("model recipe '{}' runtime name must not be empty", self.id);
        }
        for artifact in &self.artifacts {
            if !is_safe_artifact_path(&artifact.path) {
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
            if artifact.size_bytes == 0 {
                bail!("model recipe '{}' contains a zero-sized artifact", self.id);
            }
        }
        for provider in &self.execution_providers {
            validate_catalog_text("execution provider", provider)?;
            if provider.trim().is_empty() {
                bail!(
                    "model recipe '{}' contains an empty execution provider",
                    self.id
                );
            }
        }
        if matches!(self.format, ModelFormat::RemoteOpenAiCompatible) && !self.artifacts.is_empty()
        {
            bail!(
                "remote recipe '{}' must not contain local artifacts",
                self.id
            );
        }
        Ok(())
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

    /// Validate catalog content against an application-approved trust policy.
    pub fn validate_trusted(&self, policy: &CatalogTrustPolicy) -> Result<()> {
        self.validate(Some(&policy.approved_revision))?;
        if let Some(expected_signature) = &policy.expected_signature {
            match &self.signature {
                Some(signature) if signature == expected_signature => {}
                Some(_) => bail!("model catalog signature does not match the approved signature"),
                None => bail!("model catalog signature is required"),
            }
        }
        Ok(())
    }

    /// Parse and validate untrusted JSON before exposing catalog entries to runtime code.
    pub fn from_json_trusted(json: &str, policy: &CatalogTrustPolicy) -> Result<Self> {
        let catalog: Self = serde_json::from_str(json)?;
        catalog.validate_trusted(policy)?;
        Ok(catalog)
    }
}

/// Application-owned trust requirements for a catalog revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogTrustPolicy {
    pub approved_revision: String,
    pub expected_signature: Option<String>,
}

fn validate_catalog_text(field: &str, value: &str) -> Result<()> {
    if value.chars().any(|character| character.is_control()) {
        bail!("catalog field '{}' contains control characters", field);
    }
    Ok(())
}

fn is_safe_artifact_path(path: &str) -> bool {
    if path.trim().is_empty() || path.contains('\\') || path.contains('\0') {
        return false;
    }
    let path = Path::new(path);
    !path.is_absolute()
        && path.components().all(|component| {
            !matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
}

/// Controls whether a role may send data to a remote provider.
/// `LocalOnly` is the safe default; `RemoteConfirmed` requires the user to
/// explicitly acknowledge that requests and results leave the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DataFlowPolicy {
    #[default]
    LocalOnly,
    RemoteConfirmed,
}

/// A per-role binding that can be enabled independently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleBinding {
    pub role: BrainiakRole,
    pub model_id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub required: bool,
    pub load_policy: LoadPolicy,
    pub execution_policy: ExecutionPolicy,
    pub resource_budget: ResourceBudget,
    #[serde(default)]
    pub data_flow: DataFlowPolicy,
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

    /// Rejects a binding whose data-flow policy cannot actually be honored.
    /// A remote recipe can never run under `LocalOnly`; a local recipe must
    /// not silently inherit `RemoteConfirmed` without the user seeing why.
    pub fn validate_data_flow(&self, recipe: &ModelRecipe) -> Result<()> {
        let is_remote = recipe.format == ModelFormat::RemoteOpenAiCompatible;
        match (self.data_flow, is_remote) {
            (DataFlowPolicy::LocalOnly, true) => bail!(
                "role {:?} is bound to a remote recipe but policy is local_only",
                self.role
            ),
            (DataFlowPolicy::RemoteConfirmed, false) => bail!(
                "role {:?} uses a local recipe; remote confirmation is not applicable",
                self.role
            ),
            _ => Ok(()),
        }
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
        self.workspace_id == other.workspace_id
            && self.project_id == other.project_id
            && self.vector_space_id == other.vector_space_id
            && self.provider_id == other.provider_id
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
            "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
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
            self.distance_metric,
            self.instruction_template.as_deref().unwrap_or(""),
            self.chunking_revision,
            self.parser_revision,
            self.index_generation
        )
    }
}

/// Provider identity carried through embedding results and telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddingIdentity {
    pub provider_id: String,
    pub provider_kind: String,
    pub model_id: String,
    pub model_revision: String,
    pub vector_space_id: String,
}

/// Provider port for the embedding role.
#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse>;
}

/// Adapts the existing remote model-client contract to the embedding port.
pub struct ModelClientEmbeddingProvider {
    client: std::sync::Arc<dyn crate::ModelClient>,
}

impl ModelClientEmbeddingProvider {
    pub fn new(client: std::sync::Arc<dyn crate::ModelClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl EmbeddingProvider for ModelClientEmbeddingProvider {
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse> {
        self.client.embed(request).await
    }
}

/// The single provider-neutral embedding execution boundary used by indexing,
/// memory, and query paths. The provider owns model execution; this engine owns
/// request identity and concurrency admission.
pub struct EmbeddingEngine {
    provider: std::sync::Arc<dyn EmbeddingProvider>,
    identity: EmbeddingIdentity,
    concurrency: std::sync::Arc<tokio::sync::Semaphore>,
}

impl EmbeddingEngine {
    pub fn new(
        provider: std::sync::Arc<dyn EmbeddingProvider>,
        identity: EmbeddingIdentity,
        max_concurrency: usize,
    ) -> Result<Self> {
        if identity.provider_id.trim().is_empty()
            || identity.provider_kind.trim().is_empty()
            || identity.model_id.trim().is_empty()
            || identity.model_revision.trim().is_empty()
            || identity.vector_space_id.trim().is_empty()
        {
            bail!("embedding identity fields must not be empty");
        }
        if max_concurrency == 0 {
            bail!("embedding concurrency must be greater than zero");
        }
        Ok(Self {
            provider,
            identity,
            concurrency: std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrency)),
        })
    }

    pub fn identity(&self) -> &EmbeddingIdentity {
        &self.identity
    }

    pub async fn embed(&self, input: Vec<String>) -> Result<EmbeddingResponse> {
        let permit = self
            .concurrency
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| anyhow::anyhow!("embedding concurrency gate is closed"))?;
        let expected = input.len();
        let response = self
            .provider
            .embed(EmbeddingRequest {
                model: self.identity.model_id.clone(),
                input,
            })
            .await?;
        drop(permit);
        if response.embeddings.len() != expected {
            bail!(
                "embedding count mismatch for vector space '{}': got {} expected {}",
                self.identity.vector_space_id,
                response.embeddings.len(),
                expected
            );
        }
        if response.embeddings.iter().any(|embedding| {
            embedding.is_empty() || embedding.iter().any(|value| !value.is_finite())
        }) {
            bail!("embedding provider returned an empty or non-finite vector");
        }
        Ok(EmbeddingResponse {
            provider_id: Some(self.identity.provider_id.clone()),
            provider_kind: Some(self.identity.provider_kind.clone()),
            model_revision: Some(self.identity.model_revision.clone()),
            vector_space_id: Some(self.identity.vector_space_id.clone()),
            ..response
        })
    }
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

    struct TestEmbeddingProvider {
        response: std::sync::Mutex<EmbeddingResponse>,
    }

    #[async_trait]
    impl EmbeddingProvider for TestEmbeddingProvider {
        async fn embed(&self, _request: EmbeddingRequest) -> Result<EmbeddingResponse> {
            Ok(self.response.lock().unwrap().clone())
        }
    }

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

    #[tokio::test]
    async fn embedding_engine_attaches_identity_and_rejects_invalid_results() {
        let provider = std::sync::Arc::new(TestEmbeddingProvider {
            response: std::sync::Mutex::new(EmbeddingResponse {
                embeddings: vec![vec![3.0, 4.0]],
                model: "model".to_string(),
                usage: None,
                provider_id: None,
                provider_kind: None,
                model_revision: None,
                vector_space_id: None,
            }),
        });
        let engine = EmbeddingEngine::new(
            provider.clone(),
            EmbeddingIdentity {
                provider_id: "provider".to_string(),
                provider_kind: "test".to_string(),
                model_id: "model".to_string(),
                model_revision: "revision".to_string(),
                vector_space_id: "space".to_string(),
            },
            1,
        )
        .unwrap();
        let response = engine.embed(vec!["text".to_string()]).await.unwrap();
        assert_eq!(response.provider_id.as_deref(), Some("provider"));
        assert_eq!(response.provider_kind.as_deref(), Some("test"));
        assert_eq!(response.model_revision.as_deref(), Some("revision"));
        assert_eq!(response.vector_space_id.as_deref(), Some("space"));

        provider.response.lock().unwrap().embeddings.clear();
        let error = engine.embed(vec!["text".to_string()]).await.unwrap_err();
        assert!(error.to_string().contains("count mismatch"));
    }

    #[test]
    fn embedding_engine_rejects_empty_identity_and_zero_concurrency() {
        let provider = std::sync::Arc::new(TestEmbeddingProvider {
            response: std::sync::Mutex::new(EmbeddingResponse::default()),
        });
        let identity = EmbeddingIdentity {
            provider_id: String::new(),
            provider_kind: "test".to_string(),
            model_id: "model".to_string(),
            model_revision: "revision".to_string(),
            vector_space_id: "space".to_string(),
        };
        assert!(EmbeddingEngine::new(provider.clone(), identity, 1).is_err());
        assert!(
            EmbeddingEngine::new(
                provider,
                EmbeddingIdentity {
                    provider_id: "provider".to_string(),
                    provider_kind: "test".to_string(),
                    model_id: "model".to_string(),
                    model_revision: "revision".to_string(),
                    vector_space_id: "space".to_string(),
                },
                0,
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn embedding_engine_rejects_non_finite_vectors() {
        let provider = std::sync::Arc::new(TestEmbeddingProvider {
            response: std::sync::Mutex::new(EmbeddingResponse {
                embeddings: vec![vec![f32::NAN]],
                model: "model".to_string(),
                usage: None,
                provider_id: None,
                provider_kind: None,
                model_revision: None,
                vector_space_id: None,
            }),
        });
        let engine = EmbeddingEngine::new(
            provider,
            EmbeddingIdentity {
                provider_id: "provider".to_string(),
                provider_kind: "test".to_string(),
                model_id: "model".to_string(),
                model_revision: "revision".to_string(),
                vector_space_id: "space".to_string(),
            },
            1,
        )
        .unwrap();
        assert!(engine.embed(vec!["text".to_string()]).await.is_err());
    }

    #[test]
    fn valid_role_binding_is_accepted() {
        let model = descriptor(vec![ModelCapability::Embedding, ModelCapability::Reranker]);
        let binding = RoleBinding {
            role: BrainiakRole::Embedding,
            model_id: model.id.clone(),
            enabled: true,
            required: true,
            load_policy: LoadPolicy::AlwaysLoaded,
            execution_policy: ExecutionPolicy {
                preferred_provider: Some("npu".to_string()),
                fallback_providers: vec!["cpu".to_string()],
                allow_fallback: true,
            },
            resource_budget: budget(),
            data_flow: DataFlowPolicy::LocalOnly,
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
            required: true,
            load_policy: LoadPolicy::OnDemand,
            execution_policy: ExecutionPolicy {
                preferred_provider: None,
                fallback_providers: vec![],
                allow_fallback: false,
            },
            resource_budget: budget(),
            data_flow: DataFlowPolicy::LocalOnly,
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
                source_url: None,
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
            setup_hint: None,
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
                source_url: None,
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
            setup_hint: None,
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

    #[test]
    fn trusted_catalog_requires_approved_revision_and_optional_signature() {
        let catalog = ModelCatalog {
            schema_version: 1,
            catalog_revision: "catalog-1".to_string(),
            signature: Some("signature-1".to_string()),
            entries: vec![],
        };
        let policy = CatalogTrustPolicy {
            approved_revision: "catalog-1".to_string(),
            expected_signature: Some("signature-1".to_string()),
        };
        assert!(catalog.validate_trusted(&policy).is_ok());

        let wrong_signature = CatalogTrustPolicy {
            expected_signature: Some("signature-2".to_string()),
            ..policy.clone()
        };
        assert!(catalog.validate_trusted(&wrong_signature).is_err());

        let wrong_revision = CatalogTrustPolicy {
            approved_revision: "catalog-2".to_string(),
            ..policy
        };
        assert!(catalog.validate_trusted(&wrong_revision).is_err());
    }

    #[test]
    fn trusted_catalog_json_rejects_invalid_schema() {
        let policy = CatalogTrustPolicy {
            approved_revision: "catalog-1".to_string(),
            expected_signature: None,
        };
        let json = r#"{
            "schema_version": 99,
            "catalog_revision": "catalog-1",
            "entries": []
        }"#;
        assert!(ModelCatalog::from_json_trusted(json, &policy).is_err());
    }

    #[test]
    fn recipe_rejects_unsafe_or_empty_artifacts() {
        let model = descriptor(vec![ModelCapability::Embedding]);
        for path in ["", "../model.onnx", "nested\\model.onnx", "model\0.onnx"] {
            let recipe = ModelRecipe {
                id: "recipe".to_string(),
                model_id: model.id.clone(),
                format: ModelFormat::Onnx,
                revision: "revision".to_string(),
                runtime: RuntimeRequirement {
                    name: "onnxruntime".to_string(),
                    minimum_version: None,
                },
                execution_providers: vec!["cpu".to_string()],
                artifacts: vec![ArtifactFile {
                    path: path.to_string(),
                    sha256: "a".repeat(64),
                    size_bytes: 1,
                    source_url: None,
                }],
                download: ResourceEstimate {
                    bytes: 1,
                    provenance: "test".to_string(),
                },
                installed: ResourceEstimate {
                    bytes: 1,
                    provenance: "test".to_string(),
                },
                peak_ram: ResourceEstimate {
                    bytes: 1,
                    provenance: "test".to_string(),
                },
                hardware: HardwareRequirements {
                    cpu: true,
                    ..Default::default()
                },
                smoke_test: None,
                test_levels: vec![],
                setup_hint: None,
            };
            assert!(
                recipe.validate(&model).is_err(),
                "path should be rejected: {path:?}"
            );
        }
    }
}
