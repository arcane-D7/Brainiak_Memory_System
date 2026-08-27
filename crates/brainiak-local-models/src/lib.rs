//! Optional local-model runtime adapters.
//!
//! The default feature set is intentionally empty. Model weights, tokenizers,
//! execution providers, and runtime sessions are never loaded by this crate
//! without an explicit feature and a later activation request.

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
}
