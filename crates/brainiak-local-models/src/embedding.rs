use anyhow::Result;
use async_trait::async_trait;
use brainiak_models::{EmbeddingProvider, EmbeddingRequest, EmbeddingResponse, ModelRecipe};

use crate::{
    RuntimeError, RuntimeLoadRequest, RuntimeSessionMetadata, validate_batch_inputs, verify_install,
};

pub struct NativeEmbeddingProvider {
    recipe: ModelRecipe,
    install_root: std::path::PathBuf,
    max_batch_size: usize,
    max_sequence_length: usize,
    #[cfg(feature = "onnx")]
    session: Option<super::OnnxSession>,
    #[cfg(feature = "onnx")]
    metadata: RuntimeSessionMetadata,
}

impl NativeEmbeddingProvider {
    pub fn new(
        recipe: ModelRecipe,
        install_root: std::path::PathBuf,
        max_batch_size: usize,
        max_sequence_length: usize,
    ) -> Result<Self, RuntimeError> {
        if recipe.model_id.trim().is_empty() || recipe.id.trim().is_empty() {
            return Err(RuntimeError::InvalidRequest(
                "model and recipe IDs must not be empty".to_string(),
            ));
        }
        if recipe.format == brainiak_models::ModelFormat::RemoteOpenAiCompatible {
            return Err(RuntimeError::InvalidRequest(
                "native embedding provider cannot use a remote recipe".to_string(),
            ));
        }
        let request = RuntimeLoadRequest {
            recipe: recipe.clone(),
            role: brainiak_models::BrainiakRole::Embedding,
            install_root: install_root.clone(),
        };
        let _ = verify_install(&request)?;
        #[cfg(feature = "onnx")]
        let session = super::OnnxSession::load(&request)?;
        #[cfg(feature = "onnx")]
        let metadata = session.metadata.clone();
        Ok(Self {
            recipe,
            install_root,
            max_batch_size,
            max_sequence_length,
            #[cfg(feature = "onnx")]
            session: Some(session),
            #[cfg(feature = "onnx")]
            metadata,
        })
    }

    pub fn recipe(&self) -> &ModelRecipe {
        &self.recipe
    }

    pub fn install_root(&self) -> &std::path::Path {
        &self.install_root
    }

    pub fn is_ready(&self) -> bool {
        #[cfg(feature = "onnx")]
        {
            self.session.is_some()
        }
        #[cfg(not(feature = "onnx"))]
        {
            false
        }
    }

    pub fn session_metadata(&self) -> RuntimeSessionMetadata {
        #[cfg(feature = "onnx")]
        {
            self.metadata.clone()
        }
        #[cfg(not(feature = "onnx"))]
        {
            RuntimeSessionMetadata {
                model_id: self.recipe.model_id.clone(),
                recipe_id: self.recipe.id.clone(),
                role: brainiak_models::BrainiakRole::Embedding,
                runtime: self.recipe.runtime.name.clone(),
                provider: None,
                device: None,
            }
        }
    }

    async fn embed_local(
        &self,
        request: EmbeddingRequest,
    ) -> Result<EmbeddingResponse, RuntimeError> {
        validate_batch_inputs(
            &request.input,
            self.max_batch_size,
            self.max_sequence_length,
        )
        .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))?;
        #[cfg(feature = "onnx")]
        {
            let _session = self
                .session
                .as_ref()
                .ok_or_else(|| RuntimeError::LoadFailed("ONNX session is not ready".to_string()))?;
            return Err(RuntimeError::LoadFailed(
                "ONNX tensor execution adapter is not configured for this recipe".to_string(),
            ));
        }
        #[cfg(not(feature = "onnx"))]
        {
            let _ = request;
            Err(RuntimeError::UnsupportedFeature("onnx".to_string()))
        }
    }
}

#[async_trait]
impl EmbeddingProvider for NativeEmbeddingProvider {
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse> {
        self.embed_local(request)
            .await
            .map_err(|error| anyhow::anyhow!(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_models::{
        ArtifactFile, HardwareRequirements, ModelFormat, ResourceEstimate, RuntimeRequirement,
    };
    use tempfile::tempdir;

    fn recipe() -> ModelRecipe {
        ModelRecipe {
            id: "recipe".to_string(),
            model_id: "model".to_string(),
            format: ModelFormat::Onnx,
            revision: "revision".to_string(),
            runtime: RuntimeRequirement {
                name: "onnxruntime".to_string(),
                minimum_version: None,
            },
            execution_providers: vec!["cpu".to_string()],
            artifacts: vec![ArtifactFile {
                path: "model.onnx".to_string(),
                sha256: "a".repeat(64),
                size_bytes: 1,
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
        }
    }

    #[test]
    fn native_provider_rejects_missing_verified_install() {
        let directory = tempdir().unwrap();
        let result = NativeEmbeddingProvider::new(recipe(), directory.path().join("model"), 4, 128);
        assert!(matches!(result, Err(RuntimeError::NotInstalled(_))));
    }

    #[test]
    fn native_provider_rejects_remote_recipes_before_install_lookup() {
        let mut remote = recipe();
        remote.format = ModelFormat::RemoteOpenAiCompatible;
        let result = NativeEmbeddingProvider::new(remote, "model".into(), 4, 128);
        assert!(matches!(result, Err(RuntimeError::InvalidRequest(_))));
    }

    #[tokio::test]
    async fn native_provider_reports_disabled_runtime_explicitly() {
        let directory = tempdir().unwrap();
        std::fs::write(directory.path().join("model.onnx"), b"x").unwrap();
        std::fs::write(directory.path().join("tokenizer.json"), b"{}").unwrap();
        let provider =
            NativeEmbeddingProvider::new(recipe(), directory.path().to_path_buf(), 4, 128).unwrap();
        let result = provider
            .embed(EmbeddingRequest {
                model: "model".to_string(),
                input: vec!["text".to_string()],
            })
            .await;
        #[cfg(not(feature = "onnx"))]
        assert!(result.unwrap_err().to_string().contains("onnx"));
        #[cfg(feature = "onnx")]
        assert!(result.is_err());
    }
}
