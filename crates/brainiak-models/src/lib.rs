use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig, tls::PinningVerifier};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod catalog;
pub mod hardware;
pub mod installer;
pub mod model_contracts;
pub mod progress;
pub mod recommendations;
pub use catalog::*;
pub use hardware::*;
pub use installer::*;
pub use model_contracts::*;
pub use progress::*;
pub use recommendations::*;

// ---------------------------------------------------------------------------
// Chat types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    /// Required by OpenAI when role == "tool" — must match the tool_call id
    /// from the preceding assistant message's tool_calls array.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Present on assistant messages that issued tool calls. The array must be
    /// echoed back in the subsequent tool-result messages via tool_call_id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub tools: Option<Vec<ToolSpec>>,
    pub tool_choice: Option<String>,
    pub response_format: Option<String>,
    /// When `Some(true)`, the API will stream SSE events.  Used by `stream_chat`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatResponse {
    pub content: Option<String>,
    pub tool_calls: Vec<ModelToolCall>,
    pub usage: Option<TokenUsage>,
    pub raw: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub display_name: String,
    pub context_window: Option<u32>,
    pub supports_tool_calls: bool,
    pub cost_tier: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub ok: bool,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Embedding types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingRequest {
    /// Model to use (e.g. "nomic-embed-text", "text-embedding-3-small").
    pub model: String,
    /// Texts to embed. Batching is handled server-side.
    pub input: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmbeddingResponse {
    /// One embedding vector per input text, in the same order.
    pub embeddings: Vec<Vec<f32>>,
    pub model: String,
    pub usage: Option<TokenUsage>,
}

// ---------------------------------------------------------------------------
// ModelClient trait
// ---------------------------------------------------------------------------

#[async_trait]
pub trait ModelClient: Send + Sync {
    async fn health_check(&self) -> Result<ProviderHealth>;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse>;

    /// Compute embeddings for a batch of texts.
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse> {
        let _ = request;
        Err(anyhow!("embeddings not supported by this provider"))
    }

    /// Stream a chat response, sending each text delta via `tx`.
    /// Returns the accumulated `ChatResponse` when the stream ends.
    /// Default implementation falls back to a non-streaming `chat()` call.
    async fn stream_chat(
        &self,
        request: ChatRequest,
        tx: tokio::sync::mpsc::Sender<String>,
    ) -> Result<ChatResponse> {
        let response = self.chat(request).await?;
        if let Some(ref content) = response.content {
            let _ = tx.send(content.clone()).await;
        }
        Ok(response)
    }
}

// ---------------------------------------------------------------------------
// ResilientModelClient — retry + failover wrapper
// ---------------------------------------------------------------------------

use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

/// A resilient wrapper around ModelClient with retry logic, exponential backoff,
/// and optional fallback to a secondary provider.
pub struct ResilientModelClient {
    pub primary: Arc<dyn ModelClient>,
    pub fallback: Option<Arc<dyn ModelClient>>,
    pub max_retries: u32,
    pub base_delay: Duration,
    pub circuit_breaker_threshold: u32,
    pub circuit_breaker_reset: Duration,
    pub timeout_duration: Duration,
    pub consecutive_failures: std::sync::atomic::AtomicU32,
}

impl ResilientModelClient {
    pub fn new(primary: Arc<dyn ModelClient>) -> Self {
        Self {
            primary,
            fallback: None,
            max_retries: 3,
            base_delay: Duration::from_millis(500),
            circuit_breaker_threshold: 5,
            circuit_breaker_reset: Duration::from_secs(30),
            timeout_duration: Duration::from_secs(30),
            consecutive_failures: std::sync::atomic::AtomicU32::new(0),
        }
    }

    pub fn with_fallback(mut self, fallback: Arc<dyn ModelClient>) -> Self {
        self.fallback = Some(fallback);
        self
    }

    pub fn with_timeout(mut self, duration: Duration) -> Self {
        self.timeout_duration = duration;
        self
    }

    pub fn with_max_retries(mut self, retries: u32) -> Self {
        self.max_retries = retries;
        self
    }

    async fn chat_with_timeout(
        &self,
        client: &dyn ModelClient,
        request: ChatRequest,
    ) -> Result<ChatResponse> {
        match tokio::time::timeout(self.timeout_duration, client.chat(request)).await {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(e)) => Err(anyhow!("LLM call failed: {e}")),
            Err(_) => Err(anyhow!(
                "LLM call timed out after {:?}",
                self.timeout_duration
            )),
        }
    }

    pub async fn chat(&self, request: ChatRequest) -> Result<ChatResponse> {
        let mut last_error = None;
        let consecutive_failures = self
            .consecutive_failures
            .load(std::sync::atomic::Ordering::SeqCst);

        if consecutive_failures < self.circuit_breaker_threshold {
            for attempt in 0..=self.max_retries {
                match self
                    .chat_with_timeout(&*self.primary, request.clone())
                    .await
                {
                    Ok(response) => {
                        self.consecutive_failures
                            .store(0, std::sync::atomic::Ordering::SeqCst);
                        return Ok(response);
                    }
                    Err(e) if is_retryable(&e) && attempt < self.max_retries => {
                        last_error = Some(e);
                        self.consecutive_failures
                            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        let delay = self.base_delay * 2u32.pow(attempt);
                        sleep(delay).await;
                    }
                    Err(e) => {
                        last_error = Some(e);
                        self.consecutive_failures
                            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        break;
                    }
                }
            }
        }

        if let Some(ref fallback) = self.fallback {
            return self.chat_with_timeout(&**fallback, request).await;
        }

        Err(last_error.unwrap_or_else(|| anyhow!("all retries exhausted")))
    }
}

fn is_retryable(err: &anyhow::Error) -> bool {
    let msg = err.to_string().to_lowercase();
    msg.contains("429")
        || msg.contains("500")
        || msg.contains("503")
        || msg.contains("timeout")
        || msg.contains("rate limit")
        || msg.contains("too many requests")
}

// ---------------------------------------------------------------------------
// Provider config validation
// ---------------------------------------------------------------------------

/// Validates a RemoteModelProviderConfig.
///
/// Checks:
/// - `id` is non-empty.
/// - `base_url` is valid (must have `http://` or `https://` scheme).
/// - `api_key_secret_ref` (if present) uses `env:` or `keychain:` scheme.
/// - `certificate_pins` (if present) contains 64-character hex strings.
pub fn validate_provider_config(config: &RemoteModelProviderConfig) -> Result<()> {
    if config.id.is_empty() {
        bail!("provider id must not be empty");
    }

    // Validate base_url scheme
    if !config.base_url.starts_with("http://") && !config.base_url.starts_with("https://") {
        bail!(
            "base_url '{}' must use http:// or https:// scheme",
            config.base_url
        );
    }

    // Basic URL parse check
    if url::Url::parse(&config.base_url).is_err() {
        bail!("base_url '{}' is not a valid URL", config.base_url);
    }

    // Validate secret ref scheme if present
    if let Some(ref secret_ref) = config.api_key_secret_ref
        && !secret_ref.starts_with("env:")
        && !secret_ref.starts_with("keychain:")
    {
        bail!(
            "api_key_secret_ref '{}' must use 'env:VAR' or 'keychain:NAME' scheme",
            secret_ref
        );
    }

    // Validate certificate_pins are 64-char hex strings if present
    for pin in &config.certificate_pins {
        if pin.len() != 64 {
            bail!(
                "certificate pin '{}' must be exactly 64 characters, got {}",
                pin,
                pin.len()
            );
        }
        if !pin.chars().all(|c| c.is_ascii_hexdigit()) {
            bail!("certificate pin '{}' must be a valid hex string", pin);
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Secret resolution
// ---------------------------------------------------------------------------

/// Resolves a secret reference to a plain string value.
/// Supported schemes:
///   env:VAR_NAME    — reads from environment variable
///   keychain:NAME   — reads from ~/.brainiak/secrets/NAME file (one secret per file)
pub fn resolve_secret(secret_ref: &str) -> Result<String> {
    if let Some(var) = secret_ref.strip_prefix("env:") {
        std::env::var(var).map_err(|_| {
            anyhow!(
                "env var '{}' not set (referenced by secret_ref '{}')",
                var,
                secret_ref
            )
        })
    } else if let Some(name) = secret_ref.strip_prefix("keychain:") {
        // File-backed local keychain: ~/.brainiak/secrets/{name}
        // Each file contains a single secret value (trimmed of whitespace).
        // For OS-level keychain (macOS Keychain, Windows Credential Manager),
        // integrate the `keyring` crate and replace this implementation.
        let secrets_dir = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(|home| {
                std::path::PathBuf::from(home)
                    .join(".brainiak")
                    .join("secrets")
            })
            .unwrap_or_else(|_| std::path::PathBuf::from(".brainiak").join("secrets"));
        let secret_file = secrets_dir.join(name);
        std::fs::read_to_string(&secret_file)
            .map(|s| s.trim().to_string())
            .map_err(|_| anyhow!(
                "keychain secret '{}' not found at '{}'. Create the file containing only the secret value.",
                name, secret_file.display()
            ))
    } else {
        bail!(
            "unsupported secret_ref scheme in '{}'. Use 'env:VAR_NAME' or 'keychain:NAME'.",
            secret_ref
        )
    }
}

// ---------------------------------------------------------------------------
// OpenAI-compatible client
// ---------------------------------------------------------------------------

pub struct OpenAiCompatibleClient {
    pub config: RemoteModelProviderConfig,
    http: reqwest::Client,
    #[allow(dead_code)]
    pinning_verifier: PinningVerifier,
}

impl OpenAiCompatibleClient {
    pub fn new(config: RemoteModelProviderConfig) -> Result<Self> {
        let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(60));

        // Certificate pinning integration:
        // When `certificate_pins` are configured, build a client that only
        // trusts the pinned certificates via build_pinned_client().
        // When `verify_tls` is false, accept self-signed certs (dev only).
        let http = if !config.certificate_pins.is_empty() {
            let pinned = brainiak_core::tls::build_pinned_client(&config.certificate_pins)?;
            eprintln!(
                "brainiak-models: certificate pinning active for provider {}",
                config.id
            );
            pinned
        } else {
            builder
                .danger_accept_invalid_certs(!config.verify_tls)
                .build()?
        };
        let pinning_verifier = PinningVerifier::new(&config.certificate_pins);
        Ok(Self {
            config,
            http,
            pinning_verifier,
        })
    }

    fn api_key(&self) -> Option<String> {
        self.config
            .api_key_secret_ref
            .as_ref()
            .and_then(|r| resolve_secret(r).ok())
    }

    fn chat_url(&self) -> String {
        let path = if self.config.chat_path.is_empty() {
            "/chat/completions"
        } else {
            self.config.chat_path.as_str()
        };
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    fn models_url(&self) -> String {
        let path = self.config.models_path.as_deref().unwrap_or("/models");
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    fn build_request_builder(&self, url: &str) -> reqwest::RequestBuilder {
        let mut rb = self.http.get(url);
        if let Some(key) = self.api_key() {
            rb = rb.bearer_auth(key);
        }
        for h in &self.config.extra_headers {
            rb = rb.header(&h.name, &h.value_template);
        }
        rb
    }

    fn build_post_builder(&self, url: &str) -> reqwest::RequestBuilder {
        let mut rb = self.http.post(url);
        if let Some(key) = self.api_key() {
            rb = rb.bearer_auth(key);
        }
        for h in &self.config.extra_headers {
            rb = rb.header(&h.name, &h.value_template);
        }
        rb
    }
}

#[async_trait]
impl ModelClient for OpenAiCompatibleClient {
    async fn health_check(&self) -> Result<ProviderHealth> {
        let url = self.models_url();
        match self.build_request_builder(&url).send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    Ok(ProviderHealth {
                        ok: true,
                        message: format!("HTTP {}", resp.status()),
                    })
                } else {
                    Ok(ProviderHealth {
                        ok: false,
                        message: format!("HTTP {}", resp.status()),
                    })
                }
            }
            Err(e) => Ok(ProviderHealth {
                ok: false,
                message: e.to_string(),
            }),
        }
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let url = self.models_url();
        let resp = self
            .build_request_builder(&url)
            .send()
            .await?
            .error_for_status()?;
        let body: Value = resp.json().await?;
        // OpenAI-compatible providers use "data"; Ollama uses "models".
        let models = body
            .get("data")
            .and_then(|d| d.as_array())
            .or_else(|| body.get("models").and_then(|d| d.as_array()))
            .cloned()
            .unwrap_or_default();
        let infos = models
            .iter()
            .filter_map(|m| {
                // OpenAI: {"id": "..."}; Ollama: {"name": "...", "model": "..."}
                let id = m
                    .get("id")
                    .or_else(|| m.get("model"))
                    .or_else(|| m.get("name"))
                    .and_then(|v| v.as_str())?
                    .to_string();
                Some(ModelInfo {
                    display_name: id.clone(),
                    id,
                    context_window: m
                        .get("context_window")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32),
                    supports_tool_calls: true,
                    cost_tier: None,
                })
            })
            .collect();
        Ok(infos)
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse> {
        let url = self.chat_url();
        let model = if request.model.is_empty() {
            self.config
                .default_model
                .clone()
                .unwrap_or_else(|| "default".to_string())
        } else {
            request.model.clone()
        };

        let mut body = serde_json::json!({
            "model": model,
            "messages": request.messages,
        });
        if let Some(t) = request.temperature {
            body["temperature"] = serde_json::json!(t);
        }
        if let Some(mt) = request.max_tokens {
            body["max_tokens"] = serde_json::json!(mt);
        }
        if let Some(tools) = &request.tools {
            // Convert to OpenAI tool format
            let oai_tools: Vec<Value> = tools
                .iter()
                .map(|t| {
                    serde_json::json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.parameters
                        }
                    })
                })
                .collect();
            body["tools"] = serde_json::json!(oai_tools);
            if let Some(tc) = &request.tool_choice {
                body["tool_choice"] = serde_json::json!(tc);
            }
        }
        if request.response_format.as_deref() == Some("json") && self.config.supports_json_mode {
            body["response_format"] = serde_json::json!({"type": "json_object"});
        }

        let resp = self
            .build_post_builder(&url)
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        let raw: Value = resp.json().await?;

        let content = raw
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .map(str::to_string);

        let tool_calls: Vec<ModelToolCall> = raw
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("tool_calls"))
            .and_then(|tc| tc.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|tc| {
                        let id = tc.get("id")?.as_str()?.to_string();
                        let name = tc.get("function")?.get("name")?.as_str()?.to_string();
                        let args = tc.get("function")?.get("arguments")?.as_str()?.to_string();
                        Some(ModelToolCall {
                            id,
                            name,
                            arguments: args,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let usage = raw.get("usage").and_then(|u| {
            Some(TokenUsage {
                prompt_tokens: u.get("prompt_tokens")?.as_u64()? as u32,
                completion_tokens: u.get("completion_tokens")?.as_u64()? as u32,
                total_tokens: u.get("total_tokens")?.as_u64()? as u32,
            })
        });

        Ok(ChatResponse {
            content,
            tool_calls,
            usage,
            raw,
        })
    }

    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse> {
        // OpenAI-compatible embeddings endpoint: /v1/embeddings or configurable.
        let embed_path = if self.config.embed_path.is_empty() {
            "/embeddings"
        } else {
            self.config.embed_path.as_str()
        };
        let url = format!(
            "{}{}",
            self.config.base_url.trim_end_matches('/'),
            embed_path
        );

        let body = serde_json::json!({
            "model": request.model,
            "input": request.input,
        });

        let resp = self
            .build_post_builder(&url)
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        let raw: Value = resp.json().await?;

        let embeddings: Vec<Vec<f32>> = raw
            .get("data")
            .and_then(|d| d.as_array())
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|item| {
                item.get("embedding")?
                    .as_array()?
                    .iter()
                    .map(|v| v.as_f64().map(|f| f as f32))
                    .collect::<Option<Vec<f32>>>()
            })
            .collect();

        let usage = raw.get("usage").and_then(|u| {
            Some(TokenUsage {
                prompt_tokens: u.get("prompt_tokens")?.as_u64()? as u32,
                completion_tokens: 0,
                total_tokens: u.get("total_tokens")?.as_u64()? as u32,
            })
        });

        let model = raw
            .get("model")
            .and_then(|m| m.as_str())
            .unwrap_or(&request.model)
            .to_string();

        Ok(EmbeddingResponse {
            embeddings,
            model,
            usage,
        })
    }

    /// SSE streaming implementation for OpenAI-compatible providers.
    async fn stream_chat(
        &self,
        mut request: ChatRequest,
        tx: tokio::sync::mpsc::Sender<String>,
    ) -> Result<ChatResponse> {
        use futures_util::StreamExt;

        request.stream = Some(true);
        let url = format!(
            "{}{}",
            self.config.base_url.trim_end_matches('/'),
            self.config.chat_path
        );

        let mut body = serde_json::json!({
            "model": request.model,
            "messages": request.messages,
            "stream": true,
        });
        if let Some(t) = request.temperature {
            body["temperature"] = t.into();
        }
        if let Some(m) = request.max_tokens {
            body["max_tokens"] = m.into();
        }

        let resp = self
            .build_post_builder(&url)
            .json(&body)
            .send()
            .await?
            .error_for_status()?;

        let mut byte_stream = resp.bytes_stream();
        let mut buf = Vec::<u8>::new();
        let mut full_content = String::new();

        while let Some(chunk) = byte_stream.next().await {
            let chunk = chunk.map_err(|e| anyhow!("stream read error: {e}"))?;
            buf.extend_from_slice(&chunk);
            // Process all complete lines in the buffer
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line_bytes);
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let data = if let Some(d) = line.strip_prefix("data: ") {
                    d
                } else {
                    continue;
                };
                if data == "[DONE]" {
                    return Ok(ChatResponse {
                        content: if full_content.is_empty() {
                            None
                        } else {
                            Some(full_content)
                        },
                        tool_calls: vec![],
                        usage: None,
                        raw: Value::Null,
                    });
                }
                if let Ok(val) = serde_json::from_str::<Value>(data) {
                    let delta = val
                        .get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|c| c.get("delta"))
                        .and_then(|d| d.get("content"))
                        .and_then(|c| c.as_str())
                        .unwrap_or_default();
                    if !delta.is_empty() {
                        full_content.push_str(delta);
                        let _ = tx.send(delta.to_string()).await;
                    }
                }
            }
        }
        Ok(ChatResponse {
            content: if full_content.is_empty() {
                None
            } else {
                Some(full_content)
            },
            tool_calls: vec![],
            usage: None,
            raw: Value::Null,
        })
    }
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Creates a ModelClient from a provider config.
/// NVIDIA NIM is treated as OpenAI-compatible (same API surface).
pub fn create_client(config: RemoteModelProviderConfig) -> Result<Box<dyn ModelClient>> {
    match config.kind {
        ModelProviderKind::OpenAiCompatible
        | ModelProviderKind::NvidiaNim
        | ModelProviderKind::OpenRouter
        | ModelProviderKind::OllamaHttp
        | ModelProviderKind::Tgi
        | ModelProviderKind::Vllm
        | ModelProviderKind::CustomHttp => Ok(Box::new(OpenAiCompatibleClient::new(config)?)),
    }
}

// ---------------------------------------------------------------------------
// Local embedding pipeline (Python subprocess fallback — ready for ONNX)
// ---------------------------------------------------------------------------

/// Path to the local embedding model directory (~/.brainiak/models).
pub fn local_model_dir() -> std::path::PathBuf {
    brainiak_home_base().join("models")
}

/// Cross-platform brainiak home base (~/.brainiak).
fn brainiak_home_base() -> std::path::PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(|h| std::path::Path::new(&h).join(".brainiak"))
        .unwrap_or_else(|_| std::path::PathBuf::from(".brainiak"))
}

/// Path to the all-MiniLM-L6-v2 model directory.
pub fn mini_lm_model_path() -> std::path::PathBuf {
    local_model_dir().join("all-MiniLM-L6-v2")
}

/// A local embedding pipeline using a Python subprocess with sentence-transformers.
///
/// TODO(Sprint 17): Replace with tract-onnx once model/tokenizer alignment is verified.
/// The Python subprocess is a pragmatic stopgap for offline embedding without
/// adding heavy ONNX build dependencies.
#[derive(Debug, Clone)]
pub struct LocalEmbeddingPipeline {
    pub model_name: String,
    pub model_dir: std::path::PathBuf,
    pub dimension: usize,
}

impl Default for LocalEmbeddingPipeline {
    fn default() -> Self {
        Self {
            model_name: "all-MiniLM-L6-v2".to_string(),
            model_dir: mini_lm_model_path(),
            dimension: 384,
        }
    }
}

impl LocalEmbeddingPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    /// Check whether the Python sentence-transformers fallback is available.
    pub fn is_available(&self) -> bool {
        std::process::Command::new("python")
            .args(["-c", "import sentence_transformers; print('ok')"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    /// Compute embeddings for a batch of texts via Python subprocess.
    ///
    /// Model: all-MiniLM-L6-v2 (384-dim).
    /// The model will be auto-downloaded to `self.model_dir` on first run.
    pub fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        std::fs::create_dir_all(&self.model_dir)?;

        let input_json = serde_json::to_string(&texts)?;
        let script = format!(
            r#"import json, sys
from sentence_transformers import SentenceTransformer
model = SentenceTransformer('{}')
texts = json.loads(sys.stdin.read())
embeddings = model.encode(texts, convert_to_numpy=True)
print(json.dumps([[float(v) for v in emb] for emb in embeddings]))"#,
            self.model_name
        );

        let output = std::process::Command::new("python")
            .arg("-c")
            .arg(&script)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(ref mut stdin) = child.stdin {
                    let _ = stdin.write_all(input_json.as_bytes());
                }
                child.wait_with_output()
            });

        match output {
            Ok(o) if o.status.success() => {
                let embeddings: Vec<Vec<f32>> = serde_json::from_slice(&o.stdout)?;
                if embeddings.len() != texts.len() {
                    bail!(
                        "embedding count mismatch: got {} expected {}",
                        embeddings.len(),
                        texts.len()
                    );
                }
                Ok(embeddings)
            }
            Ok(o) => {
                let stderr = String::from_utf8_lossy(&o.stderr);
                bail!(
                    "python embedding subprocess failed: {} — stderr: {}",
                    o.status,
                    stderr
                )
            }
            Err(e) => Err(anyhow!("failed to spawn python embedding subprocess: {e}")),
        }
    }
}

/// OnnxEmbeddingPipeline — async wrapper around LocalEmbeddingPipeline.
///
/// Provides the async interface expected by the embedding pre-computation
/// pipeline. Internally delegates to the Python subprocess fallback (same
/// as LocalEmbeddingPipeline) wrapped in tokio::task::spawn_blocking.
#[derive(Debug, Clone, Default)]
pub struct OnnxEmbeddingPipeline {
    inner: LocalEmbeddingPipeline,
}

impl OnnxEmbeddingPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    /// Check whether the underlying Python pipeline is available.
    pub fn is_available(&self) -> bool {
        self.inner.is_available()
    }

    /// Compute embeddings synchronously (delegates to LocalEmbeddingPipeline).
    pub fn embed_sync(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
        self.inner.embed(&refs)
    }

    /// Compute embeddings asynchronously (spawn_blocking around the sync Python call).
    pub async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let texts: Vec<String> = texts.to_vec();
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
            inner.embed(&refs)
        })
        .await
        .map_err(|e| anyhow!("embedding task panicked: {e}"))?
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
    use chrono::Utc;

    fn test_provider() -> RemoteModelProviderConfig {
        RemoteModelProviderConfig {
            id: "test".to_string(),
            kind: ModelProviderKind::OpenAiCompatible,
            base_url: "https://api.example.com".to_string(),
            chat_path: "/chat/completions".to_string(),
            embed_path: "/embeddings".to_string(),
            models_path: Some("/models".to_string()),
            api_key_secret_ref: Some("env:TEST_KEY".to_string()),
            default_model: Some("gpt-4".to_string()),
            supports_tool_calls: true,
            supports_streaming: true,
            supports_json_mode: true,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: false,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn validate_empty_id_fails() {
        let mut p = test_provider();
        p.id = "".to_string();
        assert!(validate_provider_config(&p).is_err());
    }

    #[test]
    fn validate_bad_url_fails() {
        let mut p = test_provider();
        p.base_url = "ftp://bad.url".to_string();
        assert!(validate_provider_config(&p).is_err());
    }

    #[test]
    fn validate_missing_scheme_fails() {
        let mut p = test_provider();
        p.base_url = "localhost:8080".to_string();
        assert!(validate_provider_config(&p).is_err());
    }

    #[test]
    fn validate_invalid_secret_ref_fails() {
        let mut p = test_provider();
        p.api_key_secret_ref = Some("invalid".to_string());
        assert!(validate_provider_config(&p).is_err());
    }

    #[test]
    fn validate_valid_config_succeeds() {
        let p = test_provider();
        assert!(validate_provider_config(&p).is_ok());
    }

    #[test]
    fn validate_empty_secret_ref_ok() {
        let mut p = test_provider();
        p.api_key_secret_ref = None;
        assert!(validate_provider_config(&p).is_ok());
    }

    #[test]
    fn resolve_secret_env_var() {
        unsafe { std::env::set_var("BRAINIAK_TEST_SECRET", "secret_value") };
        let result = resolve_secret("env:BRAINIAK_TEST_SECRET");
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "secret_value");
        unsafe { std::env::remove_var("BRAINIAK_TEST_SECRET") };
    }

    #[test]
    fn resolve_secret_missing_env_fails() {
        unsafe { std::env::remove_var("BRAINIAK_MISSING_SECRET") };
        let result = resolve_secret("env:BRAINIAK_MISSING_SECRET");
        assert!(result.is_err());
    }

    #[test]
    fn resolve_secret_invalid_scheme_fails() {
        let result = resolve_secret("invalid:scheme");
        assert!(result.is_err());
    }

    #[test]
    fn tls_pinning_field_exists() {
        let p = test_provider();
        assert!(p.certificate_pins.is_empty());
    }

    fn make_config(kind: ModelProviderKind, base_url: &str) -> RemoteModelProviderConfig {
        RemoteModelProviderConfig {
            id: "test".to_string(),
            kind,
            base_url: base_url.to_string(),
            chat_path: String::new(),
            embed_path: String::new(),
            models_path: None,
            api_key_secret_ref: None,
            default_model: Some("test-model".to_string()),
            supports_tool_calls: true,
            supports_streaming: false,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn validate_rejects_bad_url() {
        let cfg = make_config(ModelProviderKind::OpenAiCompatible, "not-a-url");
        assert!(validate_provider_config(&cfg).is_err());
    }

    #[test]
    fn validate_accepts_good_config() {
        let cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "http://localhost:8000/v1",
        );
        assert!(validate_provider_config(&cfg).is_ok());
    }

    #[test]
    fn validate_rejects_bad_secret_ref() {
        let mut cfg = make_config(
            ModelProviderKind::NvidiaNim,
            "https://integrate.api.nvidia.com/v1",
        );
        cfg.api_key_secret_ref = Some("raw-key-value".to_string());
        assert!(validate_provider_config(&cfg).is_err());
    }

    #[test]
    fn validate_accepts_env_secret_ref() {
        let mut cfg = make_config(
            ModelProviderKind::NvidiaNim,
            "https://integrate.api.nvidia.com/v1",
        );
        cfg.api_key_secret_ref = Some("env:NVIDIA_API_KEY".to_string());
        assert!(validate_provider_config(&cfg).is_ok());
    }

    // Sprint 17.8: Additional models tests (target 5+)

    #[test]
    fn validate_rejects_empty_base_url() {
        let mut cfg = make_config(ModelProviderKind::OpenAiCompatible, "http://localhost/v1");
        cfg.base_url = "".to_string();
        assert!(validate_provider_config(&cfg).is_err());
    }

    #[test]
    fn validate_rejects_http_uppercase() {
        // base_url checking is case-sensitive; should reject.
        let cfg = make_config(ModelProviderKind::OpenAiCompatible, "HTTP://localhost/v1");
        assert!(validate_provider_config(&cfg).is_err());
    }

    #[test]
    fn validate_accepts_keychain_secret_ref() {
        let mut cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://api.openai.com/v1",
        );
        cfg.api_key_secret_ref = Some("keychain:openai".to_string());
        assert!(validate_provider_config(&cfg).is_ok());
    }

    #[test]
    fn validate_certificate_pins_good() {
        let mut cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://api.openai.com/v1",
        );
        cfg.certificate_pins = vec!["a".repeat(64)];
        assert!(validate_provider_config(&cfg).is_ok());
    }

    #[test]
    fn validate_certificate_pins_bad_hex() {
        let mut cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://api.openai.com/v1",
        );
        cfg.certificate_pins = vec!["nothex!!".repeat(8)];
        assert!(validate_provider_config(&cfg).is_err());
    }

    #[test]
    fn validate_certificate_pins_too_short() {
        let mut cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://api.openai.com/v1",
        );
        cfg.certificate_pins = vec!["abcd".to_string()];
        assert!(validate_provider_config(&cfg).is_err());
    }

    #[test]
    fn verify_tls_false_does_not_error() {
        let mut cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://localhost:8000/v1",
        );
        cfg.verify_tls = false;
        assert!(validate_provider_config(&cfg).is_ok());
    }

    #[test]
    fn verify_tls_true_does_not_error() {
        let mut cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://localhost:8000/v1",
        );
        cfg.verify_tls = true;
        assert!(validate_provider_config(&cfg).is_ok());
    }

    #[test]
    fn resolve_secret_keychain_not_found_fails() {
        let result = resolve_secret("keychain:definitely_not_existing_secret_12345");
        assert!(result.is_err());
    }

    #[test]
    fn remote_config_created_at_is_recent() {
        let cfg = make_config(
            ModelProviderKind::OpenAiCompatible,
            "https://api.example.com",
        );
        let diff = Utc::now().signed_duration_since(cfg.created_at);
        assert!(diff.num_seconds() < 60);
    }
}
