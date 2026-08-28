use crate::RuntimeError;
use brainiak_models::{EmbeddingProvider, EmbeddingRequest, EmbeddingResponse};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarConfig {
    pub executable: PathBuf,
    pub model_path: PathBuf,
    #[serde(default = "default_host")]
    pub host: String,
    pub port: u16,
    #[serde(default = "default_concurrency")]
    pub max_concurrency: usize,
    #[serde(default = "default_idle_timeout")]
    pub idle_timeout_secs: u64,
    #[serde(default)]
    pub embedding: bool,
    pub expected_model_id: String,
}

fn default_host() -> String {
    "127.0.0.1".to_string()
}

fn default_concurrency() -> usize {
    1
}

fn default_idle_timeout() -> u64 {
    300
}

impl SidecarConfig {
    pub fn validate(&self) -> Result<(), RuntimeError> {
        if self.executable.as_os_str().is_empty() || self.model_path.as_os_str().is_empty() {
            return Err(RuntimeError::InvalidRequest(
                "llama.cpp executable and model path are required".to_string(),
            ));
        }
        if !is_loopback_host(&self.host) {
            return Err(RuntimeError::InvalidRequest(
                "llama.cpp sidecar must bind to loopback".to_string(),
            ));
        }
        if self.port == 0 || self.max_concurrency == 0 {
            return Err(RuntimeError::InvalidRequest(
                "llama.cpp port and concurrency must be greater than zero".to_string(),
            ));
        }
        if self.expected_model_id.trim().is_empty() {
            return Err(RuntimeError::InvalidRequest(
                "expected llama.cpp model ID must not be empty".to_string(),
            ));
        }
        Ok(())
    }

    pub fn command_args(&self) -> Result<Vec<String>, RuntimeError> {
        self.validate()?;
        let model = self.model_path.to_str().ok_or_else(|| {
            RuntimeError::InvalidRequest("llama.cpp model path is not valid UTF-8".to_string())
        })?;
        let mut args = vec![
            "--host".to_string(),
            self.host.clone(),
            "--port".to_string(),
            self.port.to_string(),
            "--model".to_string(),
            model.to_string(),
            "--parallel".to_string(),
            self.max_concurrency.to_string(),
        ];
        if self.embedding {
            args.push("--embedding".to_string());
        }
        Ok(args)
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarHealth {
    pub healthy: bool,
    pub model_id: Option<String>,
    pub detail: String,
}

pub struct SidecarRequestPermit {
    _permit: OwnedSemaphorePermit,
}

pub struct LlamaCppSidecar {
    config: SidecarConfig,
    child: Option<Child>,
    concurrency: Arc<Semaphore>,
    last_activity: Instant,
}

pub struct LlamaCppEmbeddingProvider {
    sidecar: Arc<tokio::sync::Mutex<LlamaCppSidecar>>,
    client: reqwest::Client,
}

impl LlamaCppEmbeddingProvider {
    pub fn new(sidecar: Arc<tokio::sync::Mutex<LlamaCppSidecar>>) -> Self {
        Self {
            sidecar,
            client: reqwest::Client::new(),
        }
    }

    pub async fn start(&self) -> Result<(), RuntimeError> {
        self.sidecar.lock().await.start().await
    }

    pub async fn stop(&self) -> Result<(), RuntimeError> {
        self.sidecar.lock().await.stop().await
    }
}

#[async_trait::async_trait]
impl EmbeddingProvider for LlamaCppEmbeddingProvider {
    async fn embed(&self, request: EmbeddingRequest) -> anyhow::Result<EmbeddingResponse> {
        let (base_url, model, _permit) = {
            let mut sidecar = self.sidecar.lock().await;
            let permit = sidecar
                .request_permit()
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            let base_url = format!("http://{}:{}", sidecar.config.host, sidecar.config.port);
            (base_url, sidecar.config.expected_model_id.clone(), permit)
        };
        let response = self
            .client
            .post(format!("{base_url}/v1/embeddings"))
            .json(&serde_json::json!({
                "model": model,
                "input": request.input,
            }))
            .send()
            .await?
            .error_for_status()?;
        let body: serde_json::Value = response.json().await?;
        parse_embedding_response(&body, &model, request.input.len())
            .map_err(|error| anyhow::anyhow!(error.to_string()))
    }
}

fn parse_embedding_response(
    body: &serde_json::Value,
    expected_model: &str,
    expected_count: usize,
) -> Result<EmbeddingResponse, RuntimeError> {
    let model = body
        .get("model")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(expected_model)
        .to_string();
    let data = body
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            RuntimeError::LoadFailed("llama.cpp embedding response has no data array".to_string())
        })?;
    if data.len() != expected_count {
        return Err(RuntimeError::LoadFailed(format!(
            "llama.cpp embedding count mismatch: got {} expected {}",
            data.len(),
            expected_count
        )));
    }
    let mut embeddings = Vec::with_capacity(data.len());
    for item in data {
        let values = item
            .get("embedding")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| {
                RuntimeError::LoadFailed(
                    "llama.cpp embedding item has no embedding array".to_string(),
                )
            })?;
        let vector = values
            .iter()
            .map(|value| {
                value.as_f64().and_then(|value| {
                    let value = value as f32;
                    value.is_finite().then_some(value)
                })
            })
            .collect::<Option<Vec<_>>>()
            .filter(|vector| !vector.is_empty())
            .ok_or_else(|| {
                RuntimeError::LoadFailed(
                    "llama.cpp embedding vector must be non-empty and finite".to_string(),
                )
            })?;
        embeddings.push(vector);
    }
    Ok(EmbeddingResponse {
        embeddings,
        model,
        usage: None,
        provider_id: Some("llama.cpp".to_string()),
        provider_kind: Some("llama_cpp_sidecar".to_string()),
        model_revision: None,
        vector_space_id: None,
    })
}

impl LlamaCppSidecar {
    pub fn new(config: SidecarConfig) -> Result<Self, RuntimeError> {
        config.validate()?;
        Ok(Self {
            concurrency: Arc::new(Semaphore::new(config.max_concurrency)),
            config,
            child: None,
            last_activity: Instant::now(),
        })
    }

    pub fn config(&self) -> &SidecarConfig {
        &self.config
    }

    pub async fn start(&mut self) -> Result<(), RuntimeError> {
        if self.child.is_some() {
            return Ok(());
        }
        let args = self.config.command_args()?;
        let child = Command::new(&self.config.executable)
            .args(args)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        self.child = Some(child);
        self.touch();
        Ok(())
    }

    pub fn is_started(&self) -> bool {
        self.child.is_some()
    }

    pub async fn request_permit(&mut self) -> Result<SidecarRequestPermit, RuntimeError> {
        if !self.is_started() {
            return Err(RuntimeError::InvalidRequest(
                "llama.cpp sidecar is not started".to_string(),
            ));
        }
        let permit = self
            .concurrency
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| {
                RuntimeError::LoadFailed("sidecar concurrency gate is closed".to_string())
            })?;
        self.touch();
        Ok(SidecarRequestPermit { _permit: permit })
    }

    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn idle_expired(&self) -> bool {
        self.last_activity.elapsed() >= Duration::from_secs(self.config.idle_timeout_secs)
    }

    pub async fn stop_if_idle(&mut self) -> Result<bool, RuntimeError> {
        if self.idle_expired() {
            self.stop().await?;
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn stop(&mut self) -> Result<(), RuntimeError> {
        if let Some(mut child) = self.child.take() {
            child
                .kill()
                .await
                .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
            let _ = child.wait().await;
        }
        Ok(())
    }

    pub async fn health(&self, client: &reqwest::Client) -> Result<SidecarHealth, RuntimeError> {
        if !self.is_started() {
            return Ok(SidecarHealth {
                healthy: false,
                model_id: None,
                detail: "sidecar is not started".to_string(),
            });
        }
        let base = format!("http://{}:{}", self.config.host, self.config.port);
        let health = client
            .get(format!("{base}/health"))
            .send()
            .await
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        if !health.status().is_success() {
            return Ok(SidecarHealth {
                healthy: false,
                model_id: None,
                detail: format!("health endpoint returned {}", health.status()),
            });
        }
        let models = client
            .get(format!("{base}/v1/models"))
            .send()
            .await
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        let body: serde_json::Value = models
            .json()
            .await
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        let model_id = body
            .get("data")
            .and_then(|data| data.as_array())
            .and_then(|models| models.first())
            .and_then(|model| model.get("id"))
            .and_then(|id| id.as_str())
            .map(str::to_string);
        let identity_matches = model_id.as_deref() == Some(self.config.expected_model_id.as_str());
        Ok(SidecarHealth {
            healthy: identity_matches,
            model_id,
            detail: if identity_matches {
                "sidecar healthy and model identity verified".to_string()
            } else {
                "sidecar model identity did not match the configured expectation".to_string()
            },
        })
    }

    pub fn model_path(&self) -> &Path {
        &self.config.model_path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> SidecarConfig {
        SidecarConfig {
            executable: PathBuf::from("llama-server"),
            model_path: PathBuf::from("models/qwen3.gguf"),
            host: "127.0.0.1".to_string(),
            port: 8080,
            max_concurrency: 2,
            idle_timeout_secs: 300,
            embedding: true,
            expected_model_id: "qwen3".to_string(),
        }
    }

    #[test]
    fn command_arguments_are_fixed_and_loopback_bound() {
        let args = config().command_args().unwrap();
        assert!(args.windows(2).any(|pair| pair == ["--host", "127.0.0.1"]));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--model", "models/qwen3.gguf"])
        );
        assert!(args.contains(&"--embedding".to_string()));
    }

    #[test]
    fn rejects_non_loopback_sidecar_bindings() {
        let mut invalid = config();
        invalid.host = "0.0.0.0".to_string();
        assert!(LlamaCppSidecar::new(invalid).is_err());
    }

    #[test]
    fn sidecar_requires_explicit_start_before_requests() {
        let sidecar = LlamaCppSidecar::new(config()).unwrap();
        assert!(!sidecar.is_started());
    }

    #[test]
    fn parses_and_validates_openai_embedding_response() {
        let body = serde_json::json!({
            "model": "qwen3",
            "data": [
                {"index": 0, "embedding": [0.1, 0.2]},
                {"index": 1, "embedding": [0.3, 0.4]}
            ]
        });
        let response = parse_embedding_response(&body, "qwen3", 2).unwrap();
        assert_eq!(response.model, "qwen3");
        assert_eq!(response.embeddings.len(), 2);
        assert_eq!(response.provider_kind.as_deref(), Some("llama_cpp_sidecar"));
    }

    #[test]
    fn rejects_invalid_openai_embedding_response() {
        let body = serde_json::json!({"data": [{"embedding": [1.0]}]});
        assert!(parse_embedding_response(&body, "qwen3", 2).is_err());
    }
}
