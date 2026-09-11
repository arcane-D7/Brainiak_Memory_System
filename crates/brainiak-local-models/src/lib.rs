//! Optional local-model runtime adapters.
//!
//! The default feature set is intentionally empty. Model weights, tokenizers,
//! execution providers, and runtime sessions are never loaded by this crate
//! without an explicit feature and a later activation request.

use anyhow::{Result, bail};
use async_trait::async_trait;
use brainiak_models::{
    BrainiakRole, EmbeddingProvider, GenerationProvider, ModelRecipe, RerankerProvider,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSessionMetadata {
    pub model_id: String,
    pub recipe_id: String,
    pub role: BrainiakRole,
    pub runtime: String,
    pub provider: Option<String>,
    pub device: Option<String>,
}

#[cfg(feature = "onnx")]
fn resolve_runtime_provider(
    request: &RuntimeLoadRequest,
) -> Result<provider_catalog::ProviderResolution, RuntimeError> {
    if request.recipe.format == brainiak_models::ModelFormat::OpenvinoIr
        && request.provider_selection.is_none()
    {
        return Err(RuntimeError::InvalidRequest(
            "OpenVINO recipes require an explicit provider selection".to_string(),
        ));
    }
    let Some(selection) = request.provider_selection.clone() else {
        return Ok(provider_catalog::ProviderResolution {
            requested: provider_catalog::ProviderSelection::Explicit(
                provider_catalog::Accelerator::Cpu,
            ),
            actual_accelerator: provider_catalog::Accelerator::Cpu,
            actual_provider: "onnxruntime_cpu".to_string(),
            actual_device: "CPU".to_string(),
            fell_back: false,
            fallback_reason: None,
        });
    };
    let catalog = provider_catalog::EnvironmentProviderCatalog::default();
    provider_catalog::resolve_provider(selection, &catalog, request.allow_provider_fallback)
}

#[derive(Debug, Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    #[cfg(feature = "onnx")]
    fn reset(&self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeLoadRequest {
    pub recipe: ModelRecipe,
    pub role: BrainiakRole,
    pub install_root: std::path::PathBuf,
    #[serde(default)]
    pub provider_selection: Option<provider_catalog::ProviderSelection>,
    #[serde(default)]
    pub allow_provider_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    UnsupportedFeature(String),
    InvalidRequest(String),
    NotInstalled(String),
    LoadFailed(String),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedFeature(feature) => {
                write!(formatter, "runtime feature is disabled: {feature}")
            }
            Self::InvalidRequest(reason) => write!(formatter, "invalid runtime request: {reason}"),
            Self::NotInstalled(path) => {
                write!(formatter, "verified model installation is missing: {path}")
            }
            Self::LoadFailed(reason) => write!(formatter, "model runtime failed to load: {reason}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

#[async_trait]
pub trait LocalModelRuntime: Send + Sync {
    async fn load(
        &self,
        request: RuntimeLoadRequest,
    ) -> Result<RuntimeSessionMetadata, RuntimeError>;

    async fn unload(&self, session: &RuntimeSessionMetadata) -> Result<(), RuntimeError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedInstall {
    pub root: std::path::PathBuf,
    pub model_path: std::path::PathBuf,
    pub tokenizer_path: std::path::PathBuf,
}

pub fn verify_install(request: &RuntimeLoadRequest) -> Result<VerifiedInstall, RuntimeError> {
    if request.recipe.model_id.is_empty() || request.recipe.id.is_empty() {
        return Err(RuntimeError::InvalidRequest(
            "model and recipe IDs must not be empty".to_string(),
        ));
    }
    if request.install_root.as_os_str().is_empty() {
        return Err(RuntimeError::InvalidRequest(
            "install root must not be empty".to_string(),
        ));
    }
    if request.recipe.artifacts.is_empty() {
        return Err(RuntimeError::InvalidRequest(
            "recipe has no local artifacts".to_string(),
        ));
    }
    let root = request.install_root.clone();
    let model_path = root.join(&request.recipe.artifacts[0].path);
    if !model_path.starts_with(&root) {
        return Err(RuntimeError::InvalidRequest(
            "model artifact escapes install root".to_string(),
        ));
    }
    let tokenizer_path = root.join("tokenizer.json");
    if !model_path.is_file() || !tokenizer_path.is_file() {
        return Err(RuntimeError::NotInstalled(root.display().to_string()));
    }
    Ok(VerifiedInstall {
        root,
        model_path,
        tokenizer_path,
    })
}

#[cfg(feature = "onnx")]
pub struct OnnxSession {
    pub session: std::sync::Mutex<ort::session::Session>,
    pub tokenizer: tokenizers::Tokenizer,
    pub metadata: RuntimeSessionMetadata,
    pub metrics: std::sync::Mutex<SessionMetrics>,
}

#[cfg(feature = "onnx")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SessionMetrics {
    pub cold_load_ms: Option<u64>,
    pub warm_inference_ms: Option<u64>,
    pub inference_count: u64,
    pub cancelled_inference_count: u64,
    pub timed_out_inference_count: u64,
    pub health_checks: u64,
    pub unloaded: bool,
}

#[cfg(feature = "onnx")]
impl OnnxSession {
    pub fn load(request: &RuntimeLoadRequest) -> Result<Self, RuntimeError> {
        let started = std::time::Instant::now();
        let install = verify_install(request)?;
        let resolution = resolve_runtime_provider(request)?;
        if request.recipe.format != brainiak_models::ModelFormat::OpenvinoIr
            && resolution.actual_accelerator != provider_catalog::Accelerator::Cpu
        {
            return Err(RuntimeError::UnsupportedFeature(format!(
                "{} execution is not supported for {:?} recipes",
                resolution.actual_accelerator, request.recipe.format
            )));
        }
        let tokenizer = tokenizers::Tokenizer::from_file(&install.tokenizer_path)
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        let mut builder = ort::session::Session::builder()
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        let actual_provider = if request.recipe.format == brainiak_models::ModelFormat::OpenvinoIr {
            #[cfg(feature = "openvino")]
            {
                let execution_provider = ort::ep::OpenVINO::default()
                    .with_device_type(&resolution.actual_device)
                    .build()
                    .error_on_failure();
                builder = builder
                    .with_execution_providers([execution_provider])
                    .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
                "OpenVINOExecutionProvider".to_string()
            }
            #[cfg(not(feature = "openvino"))]
            {
                return Err(RuntimeError::UnsupportedFeature(
                    "OpenVINO feature is disabled".to_string(),
                ));
            }
        } else {
            resolution.actual_provider.clone()
        };
        let session = builder
            .commit_from_file(&install.model_path)
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        Ok(Self {
            session: std::sync::Mutex::new(session),
            tokenizer,
            metadata: RuntimeSessionMetadata {
                model_id: request.recipe.model_id.clone(),
                recipe_id: request.recipe.id.clone(),
                role: request.role,
                runtime: request.recipe.runtime.name.clone(),
                provider: Some(actual_provider),
                device: Some(resolution.actual_device),
            },
            metrics: std::sync::Mutex::new(SessionMetrics {
                cold_load_ms: Some(started.elapsed().as_millis() as u64),
                ..Default::default()
            }),
        })
    }

    pub fn metrics(&self) -> Result<SessionMetrics, RuntimeError> {
        self.metrics
            .lock()
            .map(|metrics| metrics.clone())
            .map_err(|_| RuntimeError::LoadFailed("ONNX metrics lock is poisoned".to_string()))
    }

    pub fn health_check(&self) -> Result<bool, RuntimeError> {
        let mut metrics = self
            .metrics
            .lock()
            .map_err(|_| RuntimeError::LoadFailed("ONNX metrics lock is poisoned".to_string()))?;
        metrics.health_checks = metrics.health_checks.saturating_add(1);
        Ok(!metrics.unloaded)
    }

    pub fn mark_unloaded(&self) -> Result<(), RuntimeError> {
        let mut metrics = self
            .metrics
            .lock()
            .map_err(|_| RuntimeError::LoadFailed("ONNX metrics lock is poisoned".to_string()))?;
        metrics.unloaded = true;
        Ok(())
    }

    pub fn record_inference(
        &self,
        elapsed: std::time::Duration,
        cancelled: bool,
        timed_out: bool,
    ) -> Result<(), RuntimeError> {
        let mut metrics = self
            .metrics
            .lock()
            .map_err(|_| RuntimeError::LoadFailed("ONNX metrics lock is poisoned".to_string()))?;
        metrics.warm_inference_ms = Some(elapsed.as_millis() as u64);
        metrics.inference_count = metrics.inference_count.saturating_add(1);
        if cancelled {
            metrics.cancelled_inference_count = metrics.cancelled_inference_count.saturating_add(1);
        }
        if timed_out {
            metrics.timed_out_inference_count = metrics.timed_out_inference_count.saturating_add(1);
        }
        Ok(())
    }
}

pub fn validate_batch_inputs(
    inputs: &[String],
    max_batch_size: usize,
    max_sequence_length: usize,
) -> Result<()> {
    if inputs.is_empty() {
        bail!("embedding input batch must not be empty");
    }
    if max_batch_size == 0 || inputs.len() > max_batch_size {
        bail!("embedding batch exceeds configured limit");
    }
    if max_sequence_length == 0 {
        bail!("maximum sequence length must be greater than zero");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolingStrategy {
    LastToken,
    Mean,
}

pub fn pool_hidden_states(
    hidden_states: &[Vec<f32>],
    attention_mask: &[u8],
    strategy: PoolingStrategy,
) -> Result<Vec<f32>, RuntimeError> {
    if hidden_states.is_empty() || hidden_states.len() != attention_mask.len() {
        return Err(RuntimeError::InvalidRequest(
            "hidden states and attention mask must have the same non-zero length".to_string(),
        ));
    }
    let dimension = hidden_states[0].len();
    if dimension == 0 || hidden_states.iter().any(|state| state.len() != dimension) {
        return Err(RuntimeError::InvalidRequest(
            "hidden states must have a consistent non-zero dimension".to_string(),
        ));
    }
    let active = attention_mask
        .iter()
        .enumerate()
        .filter(|(_, value)| **value != 0)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let index = match strategy {
        PoolingStrategy::LastToken => active.last().copied(),
        PoolingStrategy::Mean => None,
    };
    if strategy == PoolingStrategy::LastToken {
        return index
            .map(|index| hidden_states[index].clone())
            .ok_or_else(|| {
                RuntimeError::InvalidRequest("attention mask has no active token".to_string())
            });
    }
    if active.is_empty() {
        return Err(RuntimeError::InvalidRequest(
            "attention mask has no active token".to_string(),
        ));
    }
    let mut pooled = vec![0.0; dimension];
    for index in active.iter().copied() {
        for (output, value) in pooled.iter_mut().zip(&hidden_states[index]) {
            *output += value;
        }
    }
    let count = active.len() as f32;
    for value in &mut pooled {
        *value /= count;
    }
    Ok(pooled)
}

pub fn normalize_l2(vector: &mut [f32]) -> Result<(), RuntimeError> {
    if vector.is_empty() || vector.iter().any(|value| !value.is_finite()) {
        return Err(RuntimeError::InvalidRequest(
            "embedding vector must be non-empty and finite".to_string(),
        ));
    }
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if !norm.is_finite() || norm == 0.0 {
        return Err(RuntimeError::InvalidRequest(
            "embedding vector must have a non-zero finite norm".to_string(),
        ));
    }
    for value in vector {
        *value /= norm;
    }
    Ok(())
}

pub fn reduce_embedding_dimension(
    vector: &[f32],
    requested_dimension: usize,
    supported_dimensions: &[usize],
) -> Result<Vec<f32>, RuntimeError> {
    if requested_dimension == 0
        || requested_dimension > vector.len()
        || !supported_dimensions.contains(&requested_dimension)
    {
        return Err(RuntimeError::InvalidRequest(format!(
            "requested dimension {requested_dimension} is not supported"
        )));
    }
    Ok(vector[..requested_dimension].to_vec())
}

pub struct RuntimePorts {
    pub embedding: Option<Box<dyn EmbeddingProvider>>,
    pub reranker: Option<Box<dyn RerankerProvider>>,
    pub generation: Option<Box<dyn GenerationProvider>>,
}

impl RuntimePorts {
    pub fn empty() -> Self {
        Self {
            embedding: None,
            reranker: None,
            generation: None,
        }
    }
}

#[cfg(feature = "onnx")]
pub mod onnx {
    //! ONNX runtime exports; the session adapter is implemented in S69-002.

    pub use ort;
    pub use tokenizers;

    pub const FEATURE_NAME: &str = "onnx";
}

pub mod compilation_cache;
pub mod discovery;
pub mod embedding;
pub mod fallback;
pub mod provider_catalog;
pub mod sidecar;
pub mod stack;
pub mod windows_ai;

#[cfg(feature = "openvino")]
pub mod openvino {
    pub const FEATURE_NAME: &str = "openvino";
}

#[cfg(feature = "llama-cpp")]
pub mod llama_cpp {
    pub const FEATURE_NAME: &str = "llama-cpp";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_runtime_ports_are_empty() {
        let ports = RuntimePorts::empty();
        assert!(ports.embedding.is_none());
        assert!(ports.reranker.is_none());
        assert!(ports.generation.is_none());
    }

    #[test]
    fn runtime_load_request_is_metadata_only() {
        let recipe = brainiak_models::ModelRecipe {
            id: "recipe".to_string(),
            model_id: "model".to_string(),
            format: brainiak_models::ModelFormat::Onnx,
            revision: "revision".to_string(),
            runtime: brainiak_models::RuntimeRequirement {
                name: "onnxruntime".to_string(),
                minimum_version: None,
            },
            execution_providers: vec!["cpu".to_string()],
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
        };
        let request = RuntimeLoadRequest {
            recipe,
            role: BrainiakRole::Embedding,
            install_root: "models/model".into(),
            provider_selection: None,
            allow_provider_fallback: false,
        };
        assert!(serde_json::to_string(&request).is_ok());
    }

    #[test]
    fn verified_install_rejects_missing_artifacts_without_loading_runtime() {
        let request = RuntimeLoadRequest {
            recipe: brainiak_models::ModelRecipe {
                id: "recipe".to_string(),
                model_id: "model".to_string(),
                format: brainiak_models::ModelFormat::Onnx,
                revision: "revision".to_string(),
                runtime: brainiak_models::RuntimeRequirement {
                    name: "onnxruntime".to_string(),
                    minimum_version: None,
                },
                execution_providers: vec!["cpu".to_string()],
                artifacts: vec![brainiak_models::ArtifactFile {
                    path: "model.onnx".to_string(),
                    sha256: "a".repeat(64),
                    size_bytes: 1,
                    source_url: None,
                }],
                download: brainiak_models::ResourceEstimate {
                    bytes: 1,
                    provenance: "test".to_string(),
                },
                installed: brainiak_models::ResourceEstimate {
                    bytes: 1,
                    provenance: "test".to_string(),
                },
                peak_ram: brainiak_models::ResourceEstimate {
                    bytes: 1,
                    provenance: "test".to_string(),
                },
                hardware: brainiak_models::HardwareRequirements {
                    cpu: true,
                    ..Default::default()
                },
                smoke_test: None,
                setup_hint: None,
                test_levels: vec![],
            },
            role: BrainiakRole::Embedding,
            install_root: "missing-model".into(),
            provider_selection: None,
            allow_provider_fallback: false,
        };
        assert!(matches!(
            verify_install(&request),
            Err(RuntimeError::NotInstalled(_))
        ));
    }

    #[test]
    fn batch_validation_rejects_empty_oversized_and_zero_limit_inputs() {
        assert!(validate_batch_inputs(&[], 4, 128).is_err());
        let oversized = (0..5).map(|_| "a".to_string()).collect::<Vec<_>>();
        assert!(validate_batch_inputs(&oversized, 4, 128).is_err());
        assert!(validate_batch_inputs(&["a".to_string()], 4, 0).is_err());
        assert!(validate_batch_inputs(&["a".to_string()], 4, 128).is_ok());
    }

    #[test]
    fn pooling_respects_attention_mask_for_last_and_mean() {
        let states = vec![vec![1.0, 2.0], vec![3.0, 4.0], vec![9.0, 9.0]];
        assert_eq!(
            pool_hidden_states(&states, &[1, 1, 0], PoolingStrategy::LastToken).unwrap(),
            vec![3.0, 4.0]
        );
        assert_eq!(
            pool_hidden_states(&states, &[1, 1, 0], PoolingStrategy::Mean).unwrap(),
            vec![2.0, 3.0]
        );
    }

    #[test]
    fn pooling_rejects_empty_masks_and_inconsistent_states() {
        assert!(pool_hidden_states(&[], &[], PoolingStrategy::Mean).is_err());
        assert!(pool_hidden_states(&[vec![1.0]], &[0], PoolingStrategy::LastToken).is_err());
        assert!(
            pool_hidden_states(&[vec![1.0], vec![1.0, 2.0]], &[1, 1], PoolingStrategy::Mean)
                .is_err()
        );
        assert!(pool_hidden_states(&[vec![1.0]], &[], PoolingStrategy::Mean).is_err());
    }

    #[test]
    fn normalization_rejects_zero_and_non_finite_vectors() {
        let mut vector = vec![3.0, 4.0];
        normalize_l2(&mut vector).unwrap();
        assert!((vector[0] - 0.6).abs() < f32::EPSILON);
        assert!((vector[1] - 0.8).abs() < f32::EPSILON);
        assert!(normalize_l2(&mut [0.0, 0.0]).is_err());
        assert!(normalize_l2(&mut [f32::NAN, 1.0]).is_err());
        assert!(normalize_l2(&mut []).is_err());
    }

    #[test]
    fn dimension_reduction_requires_declared_supported_dimension() {
        let vector = vec![1.0, 2.0, 3.0, 4.0];
        assert_eq!(
            reduce_embedding_dimension(&vector, 2, &[2, 4]).unwrap(),
            vec![1.0, 2.0]
        );
        assert!(reduce_embedding_dimension(&vector, 3, &[2, 4]).is_err());
        assert!(reduce_embedding_dimension(&vector, 5, &[5]).is_err());
        assert!(reduce_embedding_dimension(&vector, 0, &[0]).is_err());
    }
}
