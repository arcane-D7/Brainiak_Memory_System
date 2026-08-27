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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSessionMetadata {
    pub model_id: String,
    pub recipe_id: String,
    pub role: BrainiakRole,
    pub runtime: String,
    pub provider: Option<String>,
    pub device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeLoadRequest {
    pub recipe: ModelRecipe,
    pub role: BrainiakRole,
    pub install_root: std::path::PathBuf,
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
    pub session: ort::session::Session,
    pub tokenizer: tokenizers::Tokenizer,
    pub metadata: RuntimeSessionMetadata,
}

#[cfg(feature = "onnx")]
impl OnnxSession {
    pub fn load(request: &RuntimeLoadRequest) -> Result<Self, RuntimeError> {
        let install = verify_install(request)?;
        let tokenizer = tokenizers::Tokenizer::from_file(&install.tokenizer_path)
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        let session = ort::session::Session::builder()
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?
            .commit_from_file(&install.model_path)
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        Ok(Self {
            session,
            tokenizer,
            metadata: RuntimeSessionMetadata {
                model_id: request.recipe.model_id.clone(),
                recipe_id: request.recipe.id.clone(),
                role: request.role,
                runtime: request.recipe.runtime.name.clone(),
                provider: None,
                device: None,
            },
        })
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

#[cfg(feature = "openvino")]
pub mod openvino {
    pub const FEATURE_NAME: &str = "openvino";
}

#[cfg(feature = "llama-cpp")]
pub mod llama_cpp {
    pub const FEATURE_NAME: &str = "llama-cpp";
}

#[cfg(feature = "windows-ai")]
pub mod windows_ai {
    pub const FEATURE_NAME: &str = "windows-ai";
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
        };
        let request = RuntimeLoadRequest {
            recipe,
            role: BrainiakRole::Embedding,
            install_root: "models/model".into(),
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
                test_levels: vec![],
            },
            role: BrainiakRole::Embedding,
            install_root: "missing-model".into(),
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
}
