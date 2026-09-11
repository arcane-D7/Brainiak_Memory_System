use anyhow::Result;
use async_trait::async_trait;
use brainiak_models::{EmbeddingProvider, EmbeddingRequest, EmbeddingResponse, ModelRecipe};

use crate::{
    CancellationToken, RuntimeError, RuntimeLoadRequest, RuntimeSessionMetadata, provider_catalog,
    validate_batch_inputs, verify_install,
};
#[cfg(feature = "onnx")]
use crate::{PoolingStrategy, normalize_l2, pool_hidden_states};

pub struct NativeEmbeddingProvider {
    recipe: ModelRecipe,
    install_root: std::path::PathBuf,
    max_batch_size: usize,
    max_sequence_length: usize,
    #[cfg(feature = "onnx")]
    session: Option<super::OnnxSession>,
    #[cfg(feature = "onnx")]
    metadata: RuntimeSessionMetadata,
    cancel_token: CancellationToken,
    #[cfg(feature = "onnx")]
    inference_timeout: Option<std::time::Duration>,
}

impl NativeEmbeddingProvider {
    pub fn new(
        recipe: ModelRecipe,
        install_root: std::path::PathBuf,
        max_batch_size: usize,
        max_sequence_length: usize,
    ) -> Result<Self, RuntimeError> {
        Self::new_with_provider(
            recipe,
            install_root,
            max_batch_size,
            max_sequence_length,
            None,
            false,
        )
    }

    pub fn new_with_provider(
        recipe: ModelRecipe,
        install_root: std::path::PathBuf,
        max_batch_size: usize,
        max_sequence_length: usize,
        provider_selection: Option<provider_catalog::ProviderSelection>,
        allow_provider_fallback: bool,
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
        if !matches!(
            recipe.format,
            brainiak_models::ModelFormat::Onnx | brainiak_models::ModelFormat::Model2VecOnnx
        ) {
            return Err(RuntimeError::UnsupportedFeature(format!(
                "native ONNX embedding provider does not execute {:?} recipes",
                recipe.format
            )));
        }
        let request = RuntimeLoadRequest {
            recipe: recipe.clone(),
            role: brainiak_models::BrainiakRole::Embedding,
            install_root: install_root.clone(),
            provider_selection,
            allow_provider_fallback,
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
            cancel_token: CancellationToken::default(),
            #[cfg(feature = "onnx")]
            inference_timeout: None,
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

    pub fn cancellation_token(&self) -> CancellationToken {
        self.cancel_token.clone()
    }

    pub fn cancel(&self) {
        self.cancel_token.cancel();
    }

    #[cfg(feature = "onnx")]
    pub fn with_inference_timeout(
        &mut self,
        timeout: std::time::Duration,
    ) -> Result<(), RuntimeError> {
        if timeout.is_zero() {
            return Err(RuntimeError::InvalidRequest(
                "ONNX inference timeout must be greater than zero".to_string(),
            ));
        }
        self.inference_timeout = Some(timeout);
        Ok(())
    }

    #[cfg(feature = "onnx")]
    pub fn session_metrics(&self) -> Result<super::SessionMetrics, RuntimeError> {
        self.session
            .as_ref()
            .ok_or_else(|| RuntimeError::LoadFailed("ONNX session is not ready".to_string()))?
            .metrics()
    }

    #[cfg(feature = "onnx")]
    pub fn health_check(&self) -> Result<bool, RuntimeError> {
        match self.session.as_ref() {
            Some(session) => session.health_check(),
            None => Ok(false),
        }
    }

    #[cfg(feature = "onnx")]
    pub fn unload(&mut self) -> Result<(), RuntimeError> {
        if let Some(session) = self.session.take() {
            session.mark_unloaded()?;
        }
        Ok(())
    }

    pub fn into_engine(
        self,
        provider_id: impl Into<String>,
        vector_space_id: impl Into<String>,
        max_concurrency: usize,
    ) -> Result<brainiak_models::EmbeddingEngine, RuntimeError> {
        let metadata = self.session_metadata();
        let identity = brainiak_models::EmbeddingIdentity {
            provider_id: provider_id.into(),
            provider_kind: metadata.runtime.clone(),
            model_id: metadata.model_id,
            model_revision: self.recipe.revision.clone(),
            vector_space_id: vector_space_id.into(),
        };
        brainiak_models::EmbeddingEngine::new(std::sync::Arc::new(self), identity, max_concurrency)
            .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))
    }

    async fn embed_local(
        &self,
        request: EmbeddingRequest,
    ) -> Result<EmbeddingResponse, RuntimeError> {
        if request.model != self.recipe.model_id {
            return Err(RuntimeError::InvalidRequest(format!(
                "embedding request model '{}' does not match recipe model '{}'",
                request.model, self.recipe.model_id
            )));
        }
        validate_batch_inputs(
            &request.input,
            self.max_batch_size,
            self.max_sequence_length,
        )
        .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))?;
        #[cfg(feature = "onnx")]
        {
            let onnx = self
                .session
                .as_ref()
                .ok_or_else(|| RuntimeError::LoadFailed("ONNX session is not ready".to_string()))?;
            let mut tokenizer = onnx.tokenizer.clone();
            tokenizer
                .with_truncation(Some(tokenizers::TruncationParams {
                    max_length: self.max_sequence_length,
                    ..Default::default()
                }))
                .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))?;
            let padding = tokenizer.get_padding().cloned().unwrap_or_default();
            tokenizer.with_padding(Some(padding));
            let texts = request.input.iter().map(String::as_str).collect::<Vec<_>>();
            let encodings = tokenizer
                .encode_batch(texts, true)
                .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))?;
            let sequence_length = encodings
                .first()
                .map(|encoding| encoding.get_ids().len())
                .ok_or_else(|| {
                    RuntimeError::InvalidRequest("tokenizer returned no encodings".to_string())
                })?;
            if sequence_length == 0
                || encodings
                    .iter()
                    .any(|encoding| encoding.get_ids().len() != sequence_length)
            {
                return Err(RuntimeError::InvalidRequest(
                    "tokenizer returned inconsistent sequence lengths".to_string(),
                ));
            }
            let batch_size = encodings.len();
            let input_ids = encodings
                .iter()
                .flat_map(|encoding| encoding.get_ids().iter().map(|id| i64::from(*id)))
                .collect::<Vec<_>>();
            let attention_mask = encodings
                .iter()
                .flat_map(|encoding| {
                    encoding
                        .get_attention_mask()
                        .iter()
                        .map(|mask| u8::from(*mask != 0))
                })
                .collect::<Vec<_>>();
            let token_type_ids = encodings
                .iter()
                .flat_map(|encoding| encoding.get_type_ids().iter().map(|id| i64::from(*id)))
                .collect::<Vec<_>>();

            let mut session = onnx.session.lock().map_err(|_| {
                RuntimeError::LoadFailed("ONNX session lock is poisoned".to_string())
            })?;
            if self.cancel_token.is_cancelled() {
                self.cancel_token.reset();
                onnx.record_inference(std::time::Duration::ZERO, true, false)?;
                return Err(RuntimeError::LoadFailed(
                    "ONNX inference cancelled before execution".to_string(),
                ));
            }
            let input_names = session
                .inputs()
                .iter()
                .map(|input| input.name().to_string())
                .collect::<Vec<_>>();
            for input_name in &input_names {
                if !matches!(
                    input_name.as_str(),
                    "input_ids" | "attention_mask" | "token_type_ids"
                ) {
                    return Err(RuntimeError::InvalidRequest(format!(
                        "unsupported required ONNX input '{input_name}'"
                    )));
                }
            }
            if !input_names.iter().any(|name| name == "input_ids") {
                return Err(RuntimeError::InvalidRequest(
                    "ONNX graph is missing required input 'input_ids'".to_string(),
                ));
            }
            if !input_names.iter().any(|name| name == "attention_mask") {
                return Err(RuntimeError::InvalidRequest(
                    "ONNX graph is missing required input 'attention_mask'".to_string(),
                ));
            }

            let ids_type = session.inputs().iter().find_map(|input| {
                (input.name() == "input_ids")
                    .then(|| input.dtype().tensor_type())
                    .flatten()
            });
            let mask_type = session.inputs().iter().find_map(|input| {
                (input.name() == "attention_mask")
                    .then(|| input.dtype().tensor_type())
                    .flatten()
            });
            let input_ids = make_integer_tensor(
                ids_type.ok_or_else(|| {
                    RuntimeError::InvalidRequest(
                        "ONNX input 'input_ids' must be a tensor".to_string(),
                    )
                })?,
                [batch_size, sequence_length],
                &input_ids,
            )?;
            let attention_mask = make_integer_tensor(
                mask_type.ok_or_else(|| {
                    RuntimeError::InvalidRequest(
                        "ONNX input 'attention_mask' must be a tensor".to_string(),
                    )
                })?,
                [batch_size, sequence_length],
                &attention_mask
                    .iter()
                    .map(|mask| i64::from(*mask))
                    .collect::<Vec<_>>(),
            )?;
            let mut inputs = vec![("input_ids", input_ids), ("attention_mask", attention_mask)];
            if input_names.iter().any(|name| name == "token_type_ids") {
                let type_ids_type = session.inputs().iter().find_map(|input| {
                    (input.name() == "token_type_ids")
                        .then(|| input.dtype().tensor_type())
                        .flatten()
                });
                inputs.push((
                    "token_type_ids",
                    make_integer_tensor(
                        type_ids_type.ok_or_else(|| {
                            RuntimeError::InvalidRequest(
                                "ONNX input 'token_type_ids' must be a tensor".to_string(),
                            )
                        })?,
                        [batch_size, sequence_length],
                        &token_type_ids,
                    )?,
                ));
            }
            let started = std::time::Instant::now();
            let run_options = std::sync::Arc::new(
                ort::session::RunOptions::new()
                    .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?,
            );
            let completed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let timed_out = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let control_thread = {
                let run_options = run_options.clone();
                let completed = completed.clone();
                let cancelled = cancelled.clone();
                let timed_out = timed_out.clone();
                let cancel_token = self.cancel_token.clone();
                let timeout = self.inference_timeout;
                std::thread::spawn(move || {
                    loop {
                        if completed.load(std::sync::atomic::Ordering::Acquire) {
                            break;
                        }
                        if cancel_token.is_cancelled() {
                            cancelled.store(true, std::sync::atomic::Ordering::Release);
                            let _ = run_options.terminate();
                            break;
                        }
                        if timeout.is_some_and(|limit| started.elapsed() >= limit) {
                            timed_out.store(true, std::sync::atomic::Ordering::Release);
                            let _ = run_options.terminate();
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                })
            };
            let run_result = session.run_with_options(inputs, &*run_options);
            completed.store(true, std::sync::atomic::Ordering::Release);
            let _ = control_thread.join();
            let elapsed = started.elapsed();
            let was_cancelled = cancelled.load(std::sync::atomic::Ordering::Acquire);
            let was_timed_out = timed_out.load(std::sync::atomic::Ordering::Acquire);
            self.cancel_token.reset();
            let outputs = match run_result {
                Ok(outputs) => outputs,
                Err(error) => {
                    onnx.record_inference(elapsed, was_cancelled, was_timed_out)?;
                    return Err(RuntimeError::LoadFailed(if was_cancelled {
                        "ONNX inference cancelled".to_string()
                    } else if was_timed_out {
                        format!(
                            "ONNX inference timed out after {:?}",
                            self.inference_timeout
                        )
                    } else {
                        error.to_string()
                    }));
                }
            };
            onnx.record_inference(elapsed, false, false)?;
            if outputs.len() == 0 {
                return Err(RuntimeError::LoadFailed(
                    "ONNX graph returned no outputs".to_string(),
                ));
            }
            let (shape, values) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
            if values.iter().any(|value| !value.is_finite()) {
                return Err(RuntimeError::InvalidRequest(
                    "ONNX embedding output contains non-finite values".to_string(),
                ));
            }
            let masks = encodings
                .iter()
                .map(|encoding| {
                    encoding
                        .get_attention_mask()
                        .iter()
                        .map(|mask| u8::from(*mask != 0))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            let mut embeddings = match shape.as_ref() {
                [output_batch, output_sequence, dimension]
                    if *output_batch == batch_size as i64
                        && *output_sequence == sequence_length as i64
                        && *dimension > 0 =>
                {
                    (0..batch_size)
                        .map(|batch| {
                            let offset = batch * sequence_length * *dimension as usize;
                            let hidden_states = (0..sequence_length)
                                .map(|token| {
                                    let start = offset + token * *dimension as usize;
                                    values[start..start + *dimension as usize].to_vec()
                                })
                                .collect::<Vec<_>>();
                            pool_hidden_states(
                                &hidden_states,
                                &masks[batch],
                                PoolingStrategy::LastToken,
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()?
                }
                [output_batch, dimension]
                    if *output_batch == batch_size as i64 && *dimension > 0 =>
                {
                    (0..batch_size)
                        .map(|batch| {
                            let start = batch * *dimension as usize;
                            Ok(values[start..start + *dimension as usize].to_vec())
                        })
                        .collect::<Result<Vec<_>, RuntimeError>>()?
                }
                _ => {
                    return Err(RuntimeError::InvalidRequest(format!(
                        "unsupported ONNX embedding output shape {shape}"
                    )));
                }
            };
            for embedding in &mut embeddings {
                normalize_l2(embedding)?;
            }
            Ok(EmbeddingResponse {
                embeddings,
                model: onnx.metadata.model_id.clone(),
                usage: None,
                provider_id: onnx.metadata.provider.clone(),
                provider_kind: Some(onnx.metadata.runtime.clone()),
                model_revision: Some(self.recipe.revision.clone()),
                vector_space_id: None,
            })
        }
        #[cfg(not(feature = "onnx"))]
        {
            let _ = request;
            Err(RuntimeError::UnsupportedFeature("onnx".to_string()))
        }
    }
}

#[cfg(feature = "onnx")]
fn make_integer_tensor(
    tensor_type: ort::value::TensorElementType,
    shape: [usize; 2],
    values: &[i64],
) -> Result<ort::value::DynValue, RuntimeError> {
    match tensor_type {
        ort::value::TensorElementType::Int64 => {
            ort::value::Tensor::from_array((shape, values.to_vec()))
                .map(|tensor| tensor.into_dyn())
                .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))
        }
        ort::value::TensorElementType::Int32 => values
            .iter()
            .map(|value| i32::try_from(*value))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| {
                RuntimeError::InvalidRequest("integer input value exceeds int32".to_string())
            })
            .and_then(|values| {
                ort::value::Tensor::from_array((shape, values))
                    .map(|tensor| tensor.into_dyn())
                    .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))
            }),
        ort::value::TensorElementType::Uint32 => values
            .iter()
            .map(|value| u32::try_from(*value))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| {
                RuntimeError::InvalidRequest("integer input value exceeds uint32".to_string())
            })
            .and_then(|values| {
                ort::value::Tensor::from_array((shape, values))
                    .map(|tensor| tensor.into_dyn())
                    .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))
            }),
        unsupported => Err(RuntimeError::InvalidRequest(format!(
            "unsupported ONNX integer input type {unsupported}"
        ))),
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
            NativeEmbeddingProvider::new(recipe(), directory.path().to_path_buf(), 4, 128);
        #[cfg(feature = "onnx")]
        assert!(matches!(provider, Err(RuntimeError::LoadFailed(_))));
        #[cfg(not(feature = "onnx"))]
        let provider = provider.unwrap();
        #[cfg(not(feature = "onnx"))]
        let result = provider
            .embed(EmbeddingRequest {
                model: "model".to_string(),
                input: vec!["text".to_string()],
            })
            .await;
        #[cfg(not(feature = "onnx"))]
        assert!(result.unwrap_err().to_string().contains("onnx"));
    }

    #[cfg(feature = "onnx")]
    fn fixture_tokenizer() -> tokenizers::Tokenizer {
        let mut vocab: ahash::AHashMap<String, u32> = Default::default();
        vocab.insert("<pad>".to_string(), 0);
        vocab.insert("<unk>".to_string(), 1);
        vocab.insert("hello".to_string(), 2);
        vocab.insert("world".to_string(), 3);
        let model = tokenizers::models::wordlevel::WordLevel::builder()
            .vocab(vocab)
            .unk_token("<unk>".to_string())
            .build()
            .unwrap();
        let mut tokenizer = tokenizers::Tokenizer::new(model);
        tokenizer.with_pre_tokenizer(Some(
            tokenizers::pre_tokenizers::whitespace::Whitespace::default(),
        ));
        tokenizer.with_padding(Some(tokenizers::PaddingParams {
            strategy: tokenizers::PaddingStrategy::BatchLongest,
            direction: tokenizers::PaddingDirection::Right,
            pad_to_multiple_of: None,
            pad_id: 0,
            pad_type_id: 0,
            pad_token: "<pad>".to_string(),
        }));
        tokenizer
    }

    #[cfg(feature = "onnx")]
    fn fixture_session() -> ort::session::Session {
        use ort::editor::{Graph, Model, Node, ONNX_DOMAIN, Opset};
        use ort::operator::Attribute;
        use ort::session::Session;
        use ort::value::{Shape, SymbolicDimensions, TensorElementType, ValueType};

        ort::init().commit();
        let mut graph = Graph::new().unwrap();
        let input_type = |ty| ValueType::Tensor {
            ty,
            shape: Shape::new([-1, -1]),
            dimension_symbols: SymbolicDimensions::empty(2),
        };
        graph
            .set_inputs([
                ort::value::Outlet::new("input_ids", input_type(TensorElementType::Int64)),
                ort::value::Outlet::new("attention_mask", input_type(TensorElementType::Int64)),
            ])
            .unwrap();
        graph
            .set_outputs([ort::value::Outlet::new(
                "embedding",
                input_type(TensorElementType::Float32),
            )])
            .unwrap();
        graph
            .add_node(
                Node::new(
                    "Cast",
                    ONNX_DOMAIN,
                    "cast_ids",
                    ["input_ids"],
                    ["ids_float"],
                    [Attribute::new("to", 1_i64).unwrap()],
                )
                .unwrap(),
            )
            .unwrap();
        graph
            .add_node(
                Node::new(
                    "Cast",
                    ONNX_DOMAIN,
                    "cast_mask",
                    ["attention_mask"],
                    ["mask_float"],
                    [Attribute::new("to", 1_i64).unwrap()],
                )
                .unwrap(),
            )
            .unwrap();
        graph
            .add_node(
                Node::new(
                    "Add",
                    ONNX_DOMAIN,
                    "add_inputs",
                    ["ids_float", "mask_float"],
                    ["embedding"],
                    [],
                )
                .unwrap(),
            )
            .unwrap();
        let mut model = Model::new([Opset::new(ONNX_DOMAIN, 22).unwrap()]).unwrap();
        model.add_graph(graph).unwrap();
        model.into_session(&Session::builder().unwrap()).unwrap()
    }

    #[cfg(feature = "onnx")]
    #[tokio::test]
    async fn native_provider_executes_batch_through_onnx_session() {
        let tokenizer = fixture_tokenizer();
        let session = fixture_session();
        let metadata = RuntimeSessionMetadata {
            model_id: "model".to_string(),
            recipe_id: "recipe".to_string(),
            role: brainiak_models::BrainiakRole::Embedding,
            runtime: "onnxruntime".to_string(),
            provider: Some("cpu".to_string()),
            device: Some("cpu".to_string()),
        };
        let mut provider = NativeEmbeddingProvider {
            recipe: recipe(),
            install_root: "fixture".into(),
            max_batch_size: 4,
            max_sequence_length: 128,
            session: Some(super::super::OnnxSession {
                session: std::sync::Mutex::new(session),
                tokenizer,
                metadata,
                metrics: std::sync::Mutex::new(super::super::SessionMetrics {
                    cold_load_ms: Some(0),
                    ..Default::default()
                }),
            }),
            metadata: RuntimeSessionMetadata {
                model_id: "model".to_string(),
                recipe_id: "recipe".to_string(),
                role: brainiak_models::BrainiakRole::Embedding,
                runtime: "onnxruntime".to_string(),
                provider: Some("cpu".to_string()),
                device: Some("cpu".to_string()),
            },
            cancel_token: CancellationToken::default(),
            inference_timeout: None,
        };
        let result = provider
            .embed(EmbeddingRequest {
                model: "model".to_string(),
                input: vec!["hello world".to_string(), "hello".to_string()],
            })
            .await
            .unwrap();
        assert_eq!(result.model, "model");
        assert_eq!(result.embeddings.len(), 2);
        assert_eq!(result.embeddings[0].len(), 2);
        assert_eq!(result.embeddings[1].len(), 2);
        for embedding in result.embeddings {
            let norm = embedding
                .iter()
                .map(|value| value * value)
                .sum::<f32>()
                .sqrt();
            assert!((norm - 1.0).abs() < 1e-6);
        }
        let metrics = provider.session.as_ref().unwrap().metrics().unwrap();
        assert!(metrics.cold_load_ms.is_some());
        assert_eq!(metrics.inference_count, 1);
        assert!(metrics.warm_inference_ms.is_some());
        assert!(provider.health_check().unwrap());
        assert!(
            provider
                .with_inference_timeout(std::time::Duration::ZERO)
                .is_err()
        );
        provider.cancel();
        let cancelled = provider
            .embed(EmbeddingRequest {
                model: "model".to_string(),
                input: vec!["hello".to_string()],
            })
            .await
            .unwrap_err();
        assert!(cancelled.to_string().contains("cancelled"));
        let cancelled_metrics = provider.session_metrics().unwrap();
        assert_eq!(cancelled_metrics.cancelled_inference_count, 1);
        provider.unload().unwrap();
        assert!(!provider.is_ready());
        assert!(!provider.health_check().unwrap_or(true));
        let unloaded = provider
            .embed(EmbeddingRequest {
                model: "model".to_string(),
                input: vec!["hello".to_string()],
            })
            .await
            .unwrap_err();
        assert!(unloaded.to_string().contains("not ready"));
    }
}
