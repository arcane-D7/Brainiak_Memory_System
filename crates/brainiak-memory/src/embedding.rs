//! Domain embedding protocol (RULE-1/RULE-2).
//!
//! The memory domain owns its semantic capability through this trait.
//! Implementations are injected by the host or standalone product; the
//! domain never controls connections or credentials directly.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors produced by embedding providers.
#[derive(Debug, Error)]
pub enum EmbeddingError {
    #[error("provider configuration error: {0}")]
    Config(String),
    #[error("provider request failed: {0}")]
    Request(String),
    #[error("provider returned invalid response: {0}")]
    Response(String),
}

/// Batch embedding request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedRequest {
    /// Texts to embed. Must not be empty.
    pub inputs: Vec<String>,
}

/// Batch embedding response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedResponse {
    /// One vector per input, in the same order.
    pub embeddings: Vec<Vec<f32>>,
    /// Model identifier that produced these vectors (for storage metadata).
    pub model: String,
    /// Vector dimension (all vectors must share this).
    pub dimension: usize,
}

/// Domain-owned embedding protocol.
///
/// Object-safe, Send + Sync so it can be shared across async tasks and
/// stored behind `Arc<dyn EmbeddingProvider>`.
#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    /// Compute embeddings for a batch of texts.
    async fn embed(&self, request: EmbedRequest) -> Result<EmbedResponse, EmbeddingError>;

    /// Nominal vector dimension advertised by this provider.
    /// Used to validate stored vectors and index manifests.
    fn dimension(&self) -> usize;

    /// Stable model identifier for metadata/storage.
    fn model_id(&self) -> &str;
}

/// Configuration for the default OpenAI-compatible remote provider.
///
/// Keys are never stored in config files — only the environment variable
/// *name* is configured; the value is read at runtime (RULE-4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiCompatibleConfig {
    /// Base URL for the embeddings endpoint (e.g. `https://api.openai.com/v1`).
    pub base_url: String,
    /// Model identifier sent in the API request body.
    pub model: String,
    /// Environment variable name holding the API key.
    pub api_key_env: String,
    /// Expected vector dimension (used for validation).
    pub dimension: usize,
}

/// Default remote embedding provider speaking the OpenAI `/v1/embeddings` contract.
pub struct OpenAiCompatibleProvider {
    config: OpenAiCompatibleConfig,
    client: reqwest::Client,
}

impl OpenAiCompatibleProvider {
    pub fn new(config: OpenAiCompatibleConfig) -> Result<Self, EmbeddingError> {
        if config.base_url.trim().is_empty() {
            return Err(EmbeddingError::Config("base_url must not be empty".into()));
        }
        if config.model.trim().is_empty() {
            return Err(EmbeddingError::Config("model must not be empty".into()));
        }
        if config.api_key_env.trim().is_empty() {
            return Err(EmbeddingError::Config(
                "api_key_env must not be empty".into(),
            ));
        }
        if config.dimension == 0 {
            return Err(EmbeddingError::Config(
                "dimension must be greater than zero".into(),
            ));
        }
        Ok(Self {
            config,
            client: reqwest::Client::new(),
        })
    }

    fn api_key(&self) -> Result<String, EmbeddingError> {
        std::env::var(&self.config.api_key_env).map_err(|_| {
            EmbeddingError::Config(format!(
                "environment variable {} not set",
                self.config.api_key_env
            ))
        })
    }
}

#[async_trait]
impl EmbeddingProvider for OpenAiCompatibleProvider {
    async fn embed(&self, request: EmbedRequest) -> Result<EmbedResponse, EmbeddingError> {
        if request.inputs.is_empty() {
            return Err(EmbeddingError::Request(
                "embed request must contain at least one input".into(),
            ));
        }
        let api_key = self.api_key()?;
        let url = format!("{}/embeddings", self.config.base_url.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": self.config.model,
            "input": request.inputs,
        });
        let response = self
            .client
            .post(&url)
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| EmbeddingError::Request(e.to_string()))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(EmbeddingError::Request(format!("HTTP {status}: {text}")));
        }

        #[derive(Deserialize)]
        struct ApiData {
            embedding: Vec<f32>,
        }
        #[derive(Deserialize)]
        struct ApiResponse {
            data: Vec<ApiData>,
            model: Option<String>,
        }

        let parsed: ApiResponse = response
            .json()
            .await
            .map_err(|e| EmbeddingError::Response(e.to_string()))?;

        if parsed.data.len() != request.inputs.len() {
            return Err(EmbeddingError::Response(format!(
                "expected {} embeddings, got {}",
                request.inputs.len(),
                parsed.data.len()
            )));
        }

        let embeddings: Vec<Vec<f32>> = parsed.data.into_iter().map(|d| d.embedding).collect();
        for (i, vec) in embeddings.iter().enumerate() {
            if vec.len() != self.config.dimension {
                return Err(EmbeddingError::Response(format!(
                    "embedding {i} has dimension {}, expected {}",
                    vec.len(),
                    self.config.dimension
                )));
            }
        }

        Ok(EmbedResponse {
            embeddings,
            model: parsed.model.unwrap_or_else(|| self.config.model.clone()),
            dimension: self.config.dimension,
        })
    }

    fn dimension(&self) -> usize {
        self.config.dimension
    }

    fn model_id(&self) -> &str {
        &self.config.model
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, routing::post};
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockProvider {
        dimension: usize,
        model: String,
        calls: AtomicUsize,
    }

    impl MockProvider {
        fn new(model: &str, dimension: usize) -> Self {
            Self {
                dimension,
                model: model.to_string(),
                calls: AtomicUsize::new(0),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl EmbeddingProvider for MockProvider {
        async fn embed(&self, request: EmbedRequest) -> Result<EmbedResponse, EmbeddingError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let embeddings = request
                .inputs
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    let mut v = vec![0.0f32; self.dimension];
                    v[i % self.dimension] = 1.0;
                    v
                })
                .collect();
            Ok(EmbedResponse {
                embeddings,
                model: self.model.clone(),
                dimension: self.dimension,
            })
        }

        fn dimension(&self) -> usize {
            self.dimension
        }

        fn model_id(&self) -> &str {
            &self.model
        }
    }

    #[tokio::test]
    async fn mock_provider_returns_deterministic_vectors() {
        let provider = MockProvider::new("mock-model", 4);
        let resp = provider
            .embed(EmbedRequest {
                inputs: vec!["a".into(), "b".into()],
            })
            .await
            .unwrap();
        assert_eq!(resp.embeddings.len(), 2);
        assert_eq!(resp.dimension, 4);
        assert_eq!(resp.model, "mock-model");
        assert_eq!(provider.call_count(), 1);
    }

    #[tokio::test]
    async fn openai_provider_calls_stub_endpoint() {
        // Stand up a minimal axum server that mimics /v1/embeddings.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/v1/embeddings",
            post(|Json(body): Json<Value>| async move {
                let inputs = body["input"].as_array().unwrap();
                let data: Vec<Value> = inputs
                    .iter()
                    .enumerate()
                    .map(|(i, _)| {
                        let mut emb = vec![0.0f32; 3];
                        emb[i % 3] = 1.0;
                        serde_json::json!({ "embedding": emb, "index": i })
                    })
                    .collect();
                Json(serde_json::json!({
                    "data": data,
                    "model": "stub-model"
                }))
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // Point the provider at our stub; use a dummy env var for the key.
        unsafe {
            std::env::set_var("BRAINIAK_TEST_EMBED_KEY", "sk-test");
        }
        let provider = OpenAiCompatibleProvider::new(OpenAiCompatibleConfig {
            base_url: format!("http://{addr}/v1"),
            model: "stub-model".into(),
            api_key_env: "BRAINIAK_TEST_EMBED_KEY".into(),
            dimension: 3,
        })
        .unwrap();

        let resp = provider
            .embed(EmbedRequest {
                inputs: vec!["x".into(), "y".into()],
            })
            .await
            .unwrap();
        assert_eq!(resp.embeddings.len(), 2);
        assert_eq!(resp.dimension, 3);
        assert_eq!(resp.model, "stub-model");

        server.abort();
        unsafe {
            std::env::remove_var("BRAINIAK_TEST_EMBED_KEY");
        }
    }

    #[test]
    fn openai_provider_rejects_missing_env() {
        unsafe {
            std::env::remove_var("BRAINIAK_MISSING_KEY");
        }
        let provider = OpenAiCompatibleProvider::new(OpenAiCompatibleConfig {
            base_url: "https://example.com/v1".into(),
            model: "m".into(),
            api_key_env: "BRAINIAK_MISSING_KEY".into(),
            dimension: 8,
        })
        .unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt
            .block_on(provider.embed(EmbedRequest {
                inputs: vec!["t".into()],
            }))
            .unwrap_err();
        assert!(matches!(err, EmbeddingError::Config(_)));
    }
}
