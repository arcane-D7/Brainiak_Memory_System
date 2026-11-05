use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub mod catalog;
pub mod hardware;
pub mod installer;
pub mod kill_injection;
pub mod model_contracts;
pub mod progress;
pub mod recommendations;
pub mod recovery;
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
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub provider_kind: Option<String>,
    #[serde(default)]
    pub model_revision: Option<String>,
    #[serde(default)]
    pub vector_space_id: Option<String>,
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

    /// Chat with an explicit thinking effort (S78-001).
    ///
    /// Providers with `ThinkingCapability::None` ignore the effort silently
    /// (default behaviour: just call `chat`). Thinking-capable providers map
    /// the effort to their native mechanism.
    async fn chat_with_thinking(&self, request: ThinkingRequest) -> Result<ChatResponse> {
        // Default: drop the effort parameter and call plain chat. This is
        // exactly the "treated as default (no thinking)" degradation rule.
        self.chat(request.base).await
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
}

impl OpenAiCompatibleClient {
    pub fn new(config: RemoteModelProviderConfig) -> Result<Self> {
        let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(60));

        // Certificate pinning integration:
        // When `certificate_pins` are configured, build a client that only
        // trusts the pinned certificates via build_pinned_client().
        // When `verify_tls` is false, accept self-signed certs (dev only) —
        // SEC: loud warning so the misconfiguration is not silent.
        let http = if !config.certificate_pins.is_empty() {
            let pinned = brainiak_core::tls::build_pinned_client(&config.certificate_pins)?;
            eprintln!(
                "brainiak-models: certificate pinning active for provider {}",
                config.id
            );
            pinned
        } else {
            if !config.verify_tls {
                eprintln!(
                    "brainiak-models: WARNING — TLS verification DISABLED for provider '{}'. \
                     All certificate validation is bypassed; do not use in production.",
                    config.id
                );
            }
            builder
                .danger_accept_invalid_certs(!config.verify_tls)
                .build()?
        };
        Ok(Self { config, http })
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
            provider_id: Some(self.config.id.clone()),
            provider_kind: Some("openai_compatible".to_string()),
            model_revision: None,
            vector_space_id: None,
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
        // Audit fix: apply the same default path as chat_url() — a provider
        // registered with empty chat_path got a bare base_url here (404).
        let path = if self.config.chat_path.is_empty() {
            "/chat/completions"
        } else {
            self.config.chat_path.as_str()
        };
        let url = format!("{}{}", self.config.base_url.trim_end_matches('/'), path);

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
        // Audit fix: stream_chat dropped `tools` entirely — the model never
        // saw them, so tool-calling was impossible on the streaming path.
        if let Some(tools) = &request.tools {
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

        let resp = self
            .build_post_builder(&url)
            .json(&body)
            .send()
            .await?
            .error_for_status()?;

        let mut byte_stream = resp.bytes_stream();
        let mut buf = Vec::<u8>::new();
        let mut full_content = String::new();
        // Audit fix: accumulate streamed tool_calls (indexed by the stream's
        // `index` field — OpenAI streams partial function arguments).
        let mut stream_tool_calls: std::collections::BTreeMap<u32, ModelToolCall> =
            std::collections::BTreeMap::new();
        let mut usage: Option<TokenUsage> = None;
        // SEC: cap buffered stream data — a malicious provider streaming bytes
        // without newlines could otherwise grow the buffer unbounded (OOM).
        const MAX_STREAM_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
        let mut total_streamed: usize = 0;

        while let Some(chunk) = byte_stream.next().await {
            let chunk = chunk.map_err(|e| anyhow!("stream read error: {e}"))?;
            total_streamed = total_streamed.saturating_add(chunk.len());
            if total_streamed > MAX_STREAM_BYTES {
                return Err(anyhow!(
                    "stream exceeded {MAX_STREAM_BYTES} byte limit — aborting"
                ));
            }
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
                        tool_calls: stream_tool_calls.into_values().collect(),
                        usage,
                        raw: Value::Null,
                    });
                }
                if let Ok(val) = serde_json::from_str::<Value>(data) {
                    // Accumulate streamed tool_call fragments.
                    if let Some(tcs) = val
                        .get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|c| c.get("delta"))
                        .and_then(|d| d.get("tool_calls"))
                        .and_then(|tc| tc.as_array())
                    {
                        for tc in tcs {
                            let idx = tc.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as u32;
                            let entry =
                                stream_tool_calls
                                    .entry(idx)
                                    .or_insert_with(|| ModelToolCall {
                                        id: tc
                                            .get("id")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        name: tc
                                            .get("function")
                                            .and_then(|f| f.get("name"))
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        arguments: String::new(),
                                    });
                            if let Some(args) = tc
                                .get("function")
                                .and_then(|f| f.get("arguments"))
                                .and_then(|v| v.as_str())
                            {
                                entry.arguments.push_str(args);
                            }
                            if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                                entry.id = id.to_string();
                            }
                            if let Some(name) = tc
                                .get("function")
                                .and_then(|f| f.get("name"))
                                .and_then(|v| v.as_str())
                            {
                                entry.name = name.to_string();
                            }
                        }
                    }
                    if let Some(u) = val.get("usage") {
                        usage = Some(TokenUsage {
                            prompt_tokens: u
                                .get("prompt_tokens")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0) as u32,
                            completion_tokens: u
                                .get("completion_tokens")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0) as u32,
                            total_tokens: u
                                .get("total_tokens")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0) as u32,
                        });
                    }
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
            tool_calls: stream_tool_calls.into_values().collect(),
            usage,
            raw: Value::Null,
        })
    }
}

// ---------------------------------------------------------------------------
// Anthropic Messages API client (S78-001: thinking capability)
// ---------------------------------------------------------------------------

/// Thinking effort levels mapped per provider mechanism.
/// Anthropic 4.6+: `output_config.effort` ("low" | "medium" | "high" | "max")
/// with adaptive thinking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingEffort {
    Low,
    Medium,
    High,
    Max,
}

impl ThinkingEffort {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThinkingEffort::Low => "low",
            ThinkingEffort::Medium => "medium",
            ThinkingEffort::High => "high",
            ThinkingEffort::Max => "max",
        }
    }
}

/// Per-provider thinking capability (S78-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThinkingCapability {
    /// Provider accepts discrete effort levels.
    EffortLevels,
    /// Provider accepts an explicit token budget.
    BudgetTokens { min: u32, max: u32 },
    /// Provider has no thinking support — thinking params are silently
    /// ignored; a CoT prompt fallback may apply (harness decision).
    None,
}

/// Classify the thinking capability of a provider kind (S78-001).
pub fn thinking_capability(kind: &ModelProviderKind) -> ThinkingCapability {
    match kind {
        // Anthropic 4.6+ adaptive thinking with output_config.effort.
        ModelProviderKind::Anthropic => ThinkingCapability::EffortLevels,
        // DeepSeek R1 family exposes reasoning effort on some gateways;
        // the OpenAI-compatible path here has no portable effort field.
        ModelProviderKind::OpenAiCompatible
        | ModelProviderKind::NvidiaNim
        | ModelProviderKind::OpenRouter
        | ModelProviderKind::OllamaHttp
        | ModelProviderKind::Tgi
        | ModelProviderKind::Vllm
        | ModelProviderKind::CustomHttp => ThinkingCapability::None,
    }
}

/// Extended chat request carrying thinking configuration. Converted into
/// provider-specific wire format by each client.
#[derive(Debug, Clone, Default)]
pub struct ThinkingRequest {
    pub base: ChatRequest,
    pub effort: Option<ThinkingEffort>,
}

pub struct AnthropicClient {
    config: RemoteModelProviderConfig,
    http: reqwest::Client,
}

impl AnthropicClient {
    /// Upper bound for `max_tokens` — caps runaway loop spend (audit F2).
    const MAX_TOKENS_CAP: u32 = 32_768;

    pub fn new(config: RemoteModelProviderConfig) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()?;
        Ok(Self { config, http })
    }

    fn api_key(&self) -> Option<String> {
        self.config
            .api_key_secret_ref
            .as_ref()
            .and_then(|r| resolve_secret(r).ok())
    }

    fn messages_url(&self) -> String {
        let path = if self.config.chat_path.is_empty() {
            "/v1/messages"
        } else {
            self.config.chat_path.as_str()
        };
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    /// Convert an OpenAI-style message list into Anthropic system + messages.
    fn split_messages(messages: &[ChatMessage]) -> (String, Vec<Value>) {
        let mut system = String::new();
        let mut out: Vec<Value> = Vec::new();
        for m in messages {
            match m.role.as_str() {
                "system" => {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(&m.content);
                }
                "user" => out.push(json!({"role": "user", "content": m.content})),
                "assistant" => out.push(json!({"role": "assistant", "content": m.content})),
                "tool" => {
                    // Map tool result to a user turn with tool_result block.
                    out.push(json!({
                        "role": "user",
                        "content": [{
                            "type": "tool_result",
                            "tool_use_id": m.tool_call_id.clone().unwrap_or_default(),
                            "content": m.content,
                        }]
                    }));
                }
                _ => {}
            }
        }
        (system, out)
    }

    fn build_body(&self, request: &ThinkingRequest) -> Value {
        let (system, messages) = Self::split_messages(&request.base.messages);
        let max_tokens = request
            .base
            .max_tokens
            .unwrap_or(4096)
            .min(Self::MAX_TOKENS_CAP);
        let mut body = json!({
            "model": request.base.model,
            "max_tokens": max_tokens,
            "messages": messages,
        });
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if let Some(effort) = request.effort {
            // Anthropic 4.6+ adaptive thinking via output_config.effort.
            body["output_config"] = json!({ "effort": effort.as_str() });
        }
        if let Some(tools) = &request.base.tools {
            let wire: Vec<Value> = tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.parameters,
                    })
                })
                .collect();
            body["tools"] = json!(wire);
        }
        body
    }
}

#[async_trait]
impl ModelClient for AnthropicClient {
    async fn health_check(&self) -> Result<ProviderHealth> {
        // The Messages API has no /health; a models listing or a 401 on an
        // empty call is the cheapest probe. Treat any HTTP response as
        // "reachable".
        let resp = self
            .http
            .post(self.messages_url())
            .header("x-api-key", self.api_key().unwrap_or_default())
            .header("anthropic-version", "2023-06-01")
            .json(&json!({"model": "probe", "max_tokens": 1, "messages": []}))
            .send()
            .await;
        Ok(match resp {
            Ok(r) => ProviderHealth {
                ok: r.status().as_u16() < 500,
                message: format!("anthropic endpoint responded {}", r.status()),
            },
            Err(e) => ProviderHealth {
                ok: false,
                message: format!("anthropic unreachable: {e}"),
            },
        })
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        Ok(vec![ModelInfo {
            id: "claude-opus-4-6".into(),
            display_name: "Claude Opus 4.6".into(),
            context_window: Some(200_000),
            supports_tool_calls: true,
            cost_tier: Some("premium".into()),
        }])
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse> {
        let thinking = ThinkingRequest {
            base: request,
            effort: None,
        };
        self.chat_with_thinking(thinking).await
    }

    async fn chat_with_thinking(&self, request: ThinkingRequest) -> Result<ChatResponse> {
        let body = self.build_body(&request);
        let resp = self
            .http
            .post(self.messages_url())
            .header("x-api-key", self.api_key().unwrap_or_default())
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        let val: Value = resp.json().await?;

        // Anthropic content is a block array: text | tool_use | thinking.
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        let mut thinking_digest: Option<String> = None;
        if let Some(blocks) = val.get("content").and_then(|c| c.as_array()) {
            for block in blocks {
                match block.get("type").and_then(|t| t.as_str()) {
                    Some("text") => {
                        if let Some(t) = block.get("text").and_then(|t| t.as_str()) {
                            content.push_str(t);
                        }
                    }
                    Some("thinking") => {
                        // Capture a digest of the thinking block (kept short).
                        if let Some(t) = block.get("thinking").and_then(|t| t.as_str()) {
                            let digest: String = t.chars().take(256).collect();
                            thinking_digest = Some(digest);
                        }
                    }
                    Some("tool_use") => {
                        tool_calls.push(ModelToolCall {
                            id: block
                                .get("id")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            name: block
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            arguments: block
                                .get("input")
                                .map(|v| v.to_string())
                                .unwrap_or_default(),
                        });
                    }
                    _ => {}
                }
            }
        }

        let usage = val.get("usage").map(|u| TokenUsage {
            prompt_tokens: u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
            completion_tokens: u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
            total_tokens: u
                .get("input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .saturating_add(u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0))
                as u32,
        });

        Ok(ChatResponse {
            content: if content.is_empty() {
                None
            } else {
                Some(content)
            },
            tool_calls,
            usage,
            raw: json!({ "thinking_digest": thinking_digest }),
        })
    }

    /// Anthropic SSE streaming: emits text deltas and accumulates tool_use
    /// blocks (audit F2 — tool calls must survive the streaming path).
    async fn stream_chat(
        &self,
        request: ChatRequest,
        tx: tokio::sync::mpsc::Sender<String>,
    ) -> Result<ChatResponse> {
        use futures_util::StreamExt;

        let thinking = ThinkingRequest {
            base: request,
            effort: None,
        };
        let body = self.build_body(&thinking);
        let resp = self
            .http
            .post(self.messages_url())
            .header("x-api-key", self.api_key().unwrap_or_default())
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await?
            .error_for_status()?;

        let mut byte_stream = resp.bytes_stream();
        let mut buf = Vec::<u8>::new();
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        let mut usage: Option<TokenUsage> = None;
        const MAX_STREAM_BYTES: usize = 16 * 1024 * 1024;
        let mut total_streamed: usize = 0;

        while let Some(chunk) = byte_stream.next().await {
            let chunk = chunk.map_err(|e| anyhow!("stream read error: {e}"))?;
            total_streamed = total_streamed.saturating_add(chunk.len());
            if total_streamed > MAX_STREAM_BYTES {
                return Err(anyhow!(
                    "stream exceeded {MAX_STREAM_BYTES} byte limit — aborting"
                ));
            }
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                let line_owned = String::from_utf8_lossy(&line_bytes).to_string();
                let line = line_owned.trim();
                if line.is_empty() {
                    continue;
                }
                let data = match line.strip_prefix("data: ") {
                    Some(d) => d,
                    None => continue,
                };
                let Ok(val) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                match val.get("type").and_then(|t| t.as_str()) {
                    Some("content_block_delta") => {
                        let delta = val
                            .get("delta")
                            .and_then(|d| d.get("text"))
                            .and_then(|t| t.as_str())
                            .unwrap_or_default();
                        if !delta.is_empty() {
                            content.push_str(delta);
                            let _ = tx.send(delta.to_string()).await;
                        }
                    }
                    Some("content_block_start") => {
                        if let Some(block) = val.get("content_block")
                            && block.get("type").and_then(|t| t.as_str()) == Some("tool_use")
                        {
                            tool_calls.push(ModelToolCall {
                                id: block
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string(),
                                name: block
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string(),
                                arguments: String::new(),
                            });
                        }
                    }
                    Some("content_block_delta_tool_use") => {
                        let input = val
                            .get("delta")
                            .and_then(|d| d.get("partial_json"))
                            .and_then(|t| t.as_str())
                            .unwrap_or_default();
                        if let Some(last_call) = tool_calls.last_mut() {
                            last_call.arguments.push_str(input);
                        }
                    }
                    Some("message_delta") => {
                        if let Some(u) = val.get("usage") {
                            usage = Some(TokenUsage {
                                prompt_tokens: u
                                    .get("input_tokens")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                                    as u32,
                                completion_tokens: u
                                    .get("output_tokens")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                                    as u32,
                                total_tokens: u
                                    .get("input_tokens")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                                    .saturating_add(
                                        u.get("output_tokens")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(0),
                                    ) as u32,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok(ChatResponse {
            content: if content.is_empty() {
                None
            } else {
                Some(content)
            },
            tool_calls,
            usage,
            raw: Value::Null,
        })
    }
}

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
        // S78-001: Anthropic Messages API client (thinking effort mapping).
        ModelProviderKind::Anthropic => Ok(Box::new(AnthropicClient::new(config)?)),
    }
}

// ---------------------------------------------------------------------------
// Local embedding pipeline (explicit Python compatibility fallback)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalEmbeddingMode {
    Disabled,
    PythonCompatibility,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalEmbeddingStatus {
    pub mode: LocalEmbeddingMode,
    pub available: bool,
    pub download_allowed: bool,
    pub startup_latency_ms: Option<u64>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LocalEmbeddingAttempt {
    pub embeddings: Option<Vec<Vec<f32>>>,
    pub status: LocalEmbeddingStatus,
}

/// A local embedding pipeline using a Python subprocess with sentence-transformers.
///
/// This adapter is compatibility/development-only. It is disabled by default,
/// never downloads a model unless explicitly enabled, and reports its runtime
/// state so callers can expose the fallback decision to users.
#[derive(Debug, Clone)]
pub struct LocalEmbeddingPipeline {
    pub model_name: String,
    pub model_dir: std::path::PathBuf,
    pub dimension: usize,
    pub mode: LocalEmbeddingMode,
    pub allow_download: bool,
}

impl Default for LocalEmbeddingPipeline {
    fn default() -> Self {
        Self {
            model_name: "all-MiniLM-L6-v2".to_string(),
            model_dir: mini_lm_model_path(),
            dimension: 384,
            mode: LocalEmbeddingMode::Disabled,
            allow_download: false,
        }
    }
}

impl LocalEmbeddingPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct the compatibility adapter with an explicit download policy.
    pub fn python_compatibility(allow_download: bool) -> Self {
        Self {
            mode: LocalEmbeddingMode::PythonCompatibility,
            allow_download,
            ..Self::default()
        }
    }

    pub fn mode(&self) -> LocalEmbeddingMode {
        self.mode
    }

    fn python_runtime_available(&self) -> bool {
        std::process::Command::new("python")
            .args(["-c", "import sentence_transformers; print('ok')"])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    /// Return compatibility-provider availability without loading model weights.
    pub fn is_available(&self) -> bool {
        self.mode == LocalEmbeddingMode::PythonCompatibility && self.python_runtime_available()
    }

    pub fn status(&self) -> LocalEmbeddingStatus {
        if self.mode == LocalEmbeddingMode::Disabled {
            return LocalEmbeddingStatus {
                mode: self.mode,
                available: false,
                download_allowed: false,
                startup_latency_ms: None,
                failure_reason: Some(
                    "Python compatibility fallback is disabled by policy".to_string(),
                ),
            };
        }
        let started = std::time::Instant::now();
        let available = self.python_runtime_available();
        LocalEmbeddingStatus {
            mode: self.mode,
            available,
            download_allowed: self.allow_download,
            startup_latency_ms: Some(started.elapsed().as_millis() as u64),
            failure_reason: (!available)
                .then(|| "Python or sentence-transformers is unavailable".to_string()),
        }
    }

    /// Attempt compatibility embeddings and return the observable provider status.
    pub fn try_embed(&self, texts: &[&str]) -> LocalEmbeddingAttempt {
        let started = std::time::Instant::now();
        let mut status = self.status();
        if texts.is_empty() {
            status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
            return LocalEmbeddingAttempt {
                embeddings: Some(vec![]),
                status,
            };
        }
        if self.mode == LocalEmbeddingMode::Disabled {
            return LocalEmbeddingAttempt {
                embeddings: None,
                status,
            };
        }
        if !status.available {
            return LocalEmbeddingAttempt {
                embeddings: None,
                status,
            };
        }
        if !self.allow_download && !self.model_dir.is_dir() {
            status.available = false;
            status.failure_reason = Some(format!(
                "Python model is not installed at '{}' and model download is not allowed",
                self.model_dir.display()
            ));
            status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
            return LocalEmbeddingAttempt {
                embeddings: None,
                status,
            };
        }
        if self.allow_download
            && let Err(error) = std::fs::create_dir_all(&self.model_dir)
        {
            status.available = false;
            status.failure_reason =
                Some(format!("failed to prepare Python model directory: {error}"));
            status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
            return LocalEmbeddingAttempt {
                embeddings: None,
                status,
            };
        }

        let input_json = match serde_json::to_string(&texts) {
            Ok(input_json) => input_json,
            Err(error) => {
                status.available = false;
                status.failure_reason = Some(format!("failed to serialize Python input: {error}"));
                status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
                return LocalEmbeddingAttempt {
                    embeddings: None,
                    status,
                };
            }
        };
        let model_source = if self.allow_download {
            self.model_name.clone()
        } else {
            self.model_dir.to_string_lossy().into_owned()
        };
        let model_source = match serde_json::to_string(&model_source) {
            Ok(source) => source,
            Err(error) => {
                status.available = false;
                status.failure_reason =
                    Some(format!("failed to serialize Python model path: {error}"));
                status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
                return LocalEmbeddingAttempt {
                    embeddings: None,
                    status,
                };
            }
        };
        let model_dir = match serde_json::to_string(&self.model_dir.to_string_lossy()) {
            Ok(path) => path,
            Err(error) => {
                status.available = false;
                status.failure_reason =
                    Some(format!("failed to serialize Python cache path: {error}"));
                status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
                return LocalEmbeddingAttempt {
                    embeddings: None,
                    status,
                };
            }
        };
        let local_files_only = if self.allow_download { "False" } else { "True" };
        let script = format!(
            r#"import json, sys
from sentence_transformers import SentenceTransformer
model = SentenceTransformer({model_source}, cache_folder={model_dir}, local_files_only={local_files_only})
texts = json.loads(sys.stdin.read())
embeddings = model.encode(texts, convert_to_numpy=True)
print(json.dumps([[float(v) for v in emb] for emb in embeddings]))"#,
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

        let result = match output {
            Ok(o) if o.status.success() => {
                match serde_json::from_slice::<Vec<Vec<f32>>>(&o.stdout) {
                    Ok(embeddings) if embeddings.len() == texts.len() => Some(embeddings),
                    Ok(embeddings) => {
                        status.failure_reason = Some(format!(
                            "embedding count mismatch: got {} expected {}",
                            embeddings.len(),
                            texts.len()
                        ));
                        None
                    }
                    Err(error) => {
                        status.failure_reason =
                            Some(format!("failed to parse Python embedding output: {error}"));
                        None
                    }
                }
            }
            Ok(o) => {
                let stderr = String::from_utf8_lossy(&o.stderr);
                status.failure_reason = Some(format!(
                    "python embedding subprocess failed: {} — stderr: {}",
                    o.status, stderr
                ));
                None
            }
            Err(error) => {
                status.failure_reason = Some(format!(
                    "failed to spawn Python embedding subprocess: {error}"
                ));
                None
            }
        };
        status.available = result.is_some();
        status.startup_latency_ms = Some(started.elapsed().as_millis() as u64);
        LocalEmbeddingAttempt {
            embeddings: result,
            status,
        }
    }

    /// Compute embeddings through the explicitly enabled Python compatibility adapter.
    pub fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        let attempt = self.try_embed(texts);
        attempt.embeddings.ok_or_else(|| {
            anyhow!(
                "{}",
                attempt
                    .status
                    .failure_reason
                    .unwrap_or_else(|| "Python embedding failed".to_string())
            )
        })
    }
}

/// Provider implementation for the explicitly selected Python compatibility path.
#[derive(Debug, Clone)]
pub struct PythonCompatibilityEmbeddingProvider {
    pipeline: LocalEmbeddingPipeline,
}

impl PythonCompatibilityEmbeddingProvider {
    pub fn new(allow_download: bool) -> Self {
        Self {
            pipeline: LocalEmbeddingPipeline::python_compatibility(allow_download),
        }
    }

    pub fn status(&self) -> LocalEmbeddingStatus {
        self.pipeline.status()
    }
}

#[async_trait]
impl EmbeddingProvider for PythonCompatibilityEmbeddingProvider {
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse> {
        if request.model != self.pipeline.model_name {
            bail!(
                "Python compatibility provider received model '{}' but serves '{}'",
                request.model,
                self.pipeline.model_name
            );
        }
        let pipeline = self.pipeline.clone();
        let texts = request.input.clone();
        let embeddings = tokio::task::spawn_blocking(move || {
            let refs = texts.iter().map(String::as_str).collect::<Vec<_>>();
            pipeline.embed(&refs)
        })
        .await
        .map_err(|error| anyhow!("Python embedding task panicked: {error}"))??;
        Ok(EmbeddingResponse {
            embeddings,
            model: request.model,
            usage: None,
            provider_id: None,
            provider_kind: None,
            model_revision: None,
            vector_space_id: None,
        })
    }
}

/// Compatibility wrapper retained for older embedding call sites.
///
/// The default is disabled. Use `python_compatibility` only after the caller
/// has received explicit permission to use the compatibility provider.
#[derive(Debug, Clone, Default)]
pub struct OnnxEmbeddingPipeline {
    inner: LocalEmbeddingPipeline,
}

impl OnnxEmbeddingPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn python_compatibility(allow_download: bool) -> Self {
        Self {
            inner: LocalEmbeddingPipeline::python_compatibility(allow_download),
        }
    }

    pub fn status(&self) -> LocalEmbeddingStatus {
        self.inner.status()
    }

    pub fn try_embed_sync(&self, texts: &[String]) -> LocalEmbeddingAttempt {
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        self.inner.try_embed(&refs)
    }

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
    fn python_embedding_compatibility_is_disabled_by_default() {
        let pipeline = LocalEmbeddingPipeline::default();
        let status = pipeline.status();
        assert_eq!(status.mode, LocalEmbeddingMode::Disabled);
        assert!(!status.available);
        assert!(!status.download_allowed);
        assert!(
            status
                .failure_reason
                .as_deref()
                .unwrap_or_default()
                .contains("disabled")
        );
        assert!(pipeline.try_embed(&["text"]).embeddings.is_none());
    }

    #[test]
    fn python_compatibility_without_consent_never_creates_or_downloads_model() {
        let directory = std::env::temp_dir().join(format!(
            "brainiak-python-fallback-test-{}",
            std::process::id()
        ));
        let pipeline = LocalEmbeddingPipeline {
            model_dir: directory.clone(),
            ..LocalEmbeddingPipeline::python_compatibility(false)
        };
        let attempt = pipeline.try_embed(&["text"]);
        assert!(attempt.embeddings.is_none());
        assert!(!directory.exists());
        assert!(!attempt.status.download_allowed);
        assert!(
            attempt
                .status
                .failure_reason
                .as_deref()
                .unwrap_or_default()
                .contains("download is not allowed")
                || attempt
                    .status
                    .failure_reason
                    .as_deref()
                    .unwrap_or_default()
                    .contains("unavailable")
        );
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
