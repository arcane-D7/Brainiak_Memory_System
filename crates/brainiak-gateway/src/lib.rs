//! Brainiak Local AI Gateway — OpenAI-compatible local proxy.
//!
//! This crate implements the foundation of the Brainiak Local AI Gateway:
//! an Axum-based HTTP server that exposes OpenAI-compatible endpoints,
//! allowing GitHub Copilot BYOK to use Brainiak as a proxy.
//!
//! Flow:
//! ```text
//! Copilot OpenAI Request
//!   -> BrainiakCanonicalRequest
//!   -> ProviderAdapterRequest
//!   -> ProviderResponse
//!   -> BrainiakCanonicalResponse
//!   -> Copilot OpenAI Response
//! ```

pub mod aliases;
pub mod canonical;
pub mod capabilities;
pub mod config;
pub mod context;
pub mod graph;
pub mod header_injector;
pub mod openai;
pub mod pipeline;
pub mod policy;
pub mod providers;
pub mod routes;
pub mod routing;
pub mod sanitizer;
pub mod security;
pub mod telemetry;
pub mod tools;

pub use pipeline::GatewayPipeline;

use anyhow::Result;
use axum::{
    Router,
    extract::{Extension, Request},
    http::{HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Json, Response},
    routing::{get, post},
};
use brainiak_core::RemoteModelProviderConfig;
use serde_json::json;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::CorsLayer;

// ---------------------------------------------------------------------------
// Gateway state
// ---------------------------------------------------------------------------

/// Shared gateway state.
///
/// Holds the upstream provider configuration that the gateway forwards
/// requests to. In Sprint 29 this is a simple pass-through — no enrichment,
/// redaction, or context compilation yet.
#[derive(Clone)]
pub struct GatewayState {
    /// The upstream provider config (e.g. Umans, OpenRouter, OpenAI-compatible).
    pub provider_config: RemoteModelProviderConfig,
    /// The gateway configuration loaded from `brainiak.providers.yaml` (Sprint 30).
    /// When present, model aliases and provider adapters are used.
    pub gateway_config: Option<crate::config::GatewayConfig>,
    /// Recent request metrics for the observability dashboard (Sprint 35).
    pub metrics_collector: Arc<crate::telemetry::MetricsCollector>,
    /// Optional persistent storage for telemetry, audit logs, and conversation
    /// graph (Sprint 38). When `None`, all data is kept in memory only.
    /// Wrapped in `Mutex` because `rusqlite::Connection` is `!Sync`.
    pub storage: Option<Arc<std::sync::Mutex<brainiak_storage::Storage>>>,
    /// Optional central pipeline orchestrator (Sprint 38). When `Some`, the
    /// chat handler delegates to `pipeline.execute()` instead of the old
    /// pass-through path. When `None`, the handler falls back to the old path
    /// for backward compatibility.
    pub pipeline: Option<Arc<crate::pipeline::GatewayPipeline>>,
    /// Persistent telemetry store for SQLite persistence (UX-4206).
    pub telemetry_store: Option<Arc<std::sync::Mutex<crate::telemetry::TelemetryStore>>>,
    /// Chat session store for dashboard chat sessions (S91 P2/gap #12).
    pub chat_sessions: Option<Arc<crate::routes::chat_sessions::SessionStore>>,
}

pub type SharedState = Arc<GatewayState>;

impl GatewayState {
    /// Creates a new gateway state with a provider config and no gateway config.
    pub fn new(provider_config: RemoteModelProviderConfig) -> Self {
        Self {
            provider_config,
            gateway_config: None,
            metrics_collector: Arc::new(crate::telemetry::MetricsCollector::default()),
            storage: None,
            pipeline: None,
            telemetry_store: None,
            chat_sessions: Some(Arc::new(crate::routes::chat_sessions::SessionStore::new())),
        }
    }

    /// Creates a new gateway state with both provider and gateway configs.
    pub fn with_config(
        provider_config: RemoteModelProviderConfig,
        gateway_config: crate::config::GatewayConfig,
    ) -> Self {
        Self {
            provider_config,
            gateway_config: Some(gateway_config),
            metrics_collector: Arc::new(crate::telemetry::MetricsCollector::default()),
            storage: None,
            pipeline: None,
            telemetry_store: None,
            chat_sessions: Some(Arc::new(crate::routes::chat_sessions::SessionStore::new())),
        }
    }

    /// Creates a new gateway state with a provider config, gateway config, and
    /// a storage backend.
    pub fn with_storage(
        provider_config: RemoteModelProviderConfig,
        gateway_config: crate::config::GatewayConfig,
        storage: Arc<std::sync::Mutex<brainiak_storage::Storage>>,
    ) -> Self {
        Self {
            provider_config,
            gateway_config: Some(gateway_config),
            metrics_collector: Arc::new(crate::telemetry::MetricsCollector::default()),
            storage: Some(storage),
            pipeline: None,
            telemetry_store: None,
            chat_sessions: Some(Arc::new(crate::routes::chat_sessions::SessionStore::new())),
        }
    }

    /// Creates a new gateway state with a provider config, gateway config, and
    /// a pre-built pipeline (Sprint 38).
    ///
    /// When the pipeline is set, the chat handler delegates to
    /// `pipeline.execute()` instead of the old pass-through path.
    pub fn with_pipeline(
        provider_config: RemoteModelProviderConfig,
        gateway_config: crate::config::GatewayConfig,
        pipeline: Arc<crate::pipeline::GatewayPipeline>,
    ) -> Self {
        Self {
            provider_config,
            gateway_config: Some(gateway_config),
            metrics_collector: Arc::new(crate::telemetry::MetricsCollector::default()),
            storage: None,
            pipeline: Some(pipeline),
            telemetry_store: None,
            chat_sessions: Some(Arc::new(crate::routes::chat_sessions::SessionStore::new())),
        }
    }

    /// Opens a TelemetryStore from the storage path (UX-4206).
    pub fn open_telemetry_store(
        config: &crate::config::GatewayConfig,
    ) -> Option<Arc<std::sync::Mutex<crate::telemetry::TelemetryStore>>> {
        let path = crate::resolve_storage_path(config)?;
        let path_str = path.to_str()?;
        match crate::telemetry::TelemetryStore::open(path_str) {
            Ok(store) => {
                tracing::info!(path = %path.display(), "telemetry store opened");
                Some(Arc::new(std::sync::Mutex::new(store)))
            }
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "failed to open telemetry store");
                None
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Storage helpers
// ---------------------------------------------------------------------------

/// Resolves the storage database path from environment, config, or default.
///
/// Priority:
/// 1. `BRAINIAK_STORAGE_PATH` environment variable
/// 2. `config.storage.path` from YAML config
/// 3. `~/.brainiak/gateway.db` default
pub fn resolve_storage_path(config: &crate::config::GatewayConfig) -> Option<std::path::PathBuf> {
    // 1. Check BRAINIAK_STORAGE_PATH env var
    if let Ok(path) = std::env::var("BRAINIAK_STORAGE_PATH")
        && !path.is_empty()
    {
        return Some(std::path::PathBuf::from(path));
    }
    // 2. Check config.storage.path
    if let Some(ref path) = config.storage.path
        && !path.is_empty()
    {
        return Some(std::path::PathBuf::from(path));
    }
    // 3. Default: ~/.brainiak/gateway.db
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()?;
    Some(
        std::path::PathBuf::from(home)
            .join(".brainiak")
            .join("gateway.db"),
    )
}

/// Opens the storage database, returning `None` on failure (graceful fallback).
///
/// If the database cannot be opened, a warning is logged and the gateway
/// continues running in memory-only mode.
pub fn open_storage(
    config: &crate::config::GatewayConfig,
) -> Option<Arc<std::sync::Mutex<brainiak_storage::Storage>>> {
    let path = resolve_storage_path(config)?;
    tracing::info!(
        path = %path.display(),
        encrypted = config.storage.encrypted,
        retention_days = config.storage.retention_days,
        "storage configuration"
    );
    match brainiak_storage::Storage::open(path.to_str()?) {
        Ok(storage) => {
            tracing::info!(path = %path.display(), "storage opened");
            Some(Arc::new(std::sync::Mutex::new(storage)))
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to open storage — running in-memory only");
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Optional bearer-token authentication
// ---------------------------------------------------------------------------

/// Bearer token authentication configured from the environment.
#[derive(Debug, Clone)]
pub struct GatewayAuth {
    token: String,
}

impl GatewayAuth {
    /// Loads authentication from `BRAINIAK_GATEWAY_TOKEN` when set.
    pub fn from_env() -> Option<Self> {
        std::env::var("BRAINIAK_GATEWAY_TOKEN")
            .ok()
            .filter(|t| !t.is_empty())
            .map(Self::new)
    }

    /// Creates authentication with a fixed token.
    pub fn new(token: String) -> Self {
        Self { token }
    }

    /// Checks a raw `Authorization` header value for a matching Bearer token.
    ///
    /// The comparison is performed in constant time to avoid timing side-channels.
    pub fn validate_token(&self, header: &str) -> bool {
        let Some(token) = header.strip_prefix("Bearer ") else {
            return false;
        };
        constant_time_str_eq(token, &self.token)
    }
}

fn constant_time_str_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

async fn require_auth(
    Extension(auth): Extension<Arc<GatewayAuth>>,
    request: Request,
    next: Next,
) -> Response {
    let authorized = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .map(|h| auth.validate_token(h))
        .unwrap_or(false);

    if authorized {
        next.run(request).await
    } else {
        let body = json!({
            "error": { "message": "unauthorized", "type": "auth_error" }
        });
        (StatusCode::UNAUTHORIZED, Json(body)).into_response()
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Gateway error that converts to an HTTP response with proper status codes.
///
/// Each variant maps to a specific HTTP status code and error type string,
/// allowing Copilot to properly retry on rate limits (429) and timeouts (408).
pub enum GatewayError {
    /// 400 — The request was malformed or invalid.
    BadRequest(String),
    /// 401 — Authentication failed or is missing.
    Unauthorized(String),
    /// 429 — The upstream provider rate-limited the request.
    RateLimit(String),
    /// 408 — The upstream provider timed out.
    Timeout(String),
    /// 502 — The upstream provider returned a 5xx error.
    ProviderError(String),
    /// 500 — An internal gateway error occurred.
    Internal(String),
}

impl GatewayError {
    /// Creates a `BadRequest` error from a message.
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }

    /// Creates a `RateLimit` error from a message.
    pub fn rate_limit(msg: impl Into<String>) -> Self {
        Self::RateLimit(msg.into())
    }

    /// Creates a `Timeout` error from a message.
    pub fn timeout(msg: impl Into<String>) -> Self {
        Self::Timeout(msg.into())
    }

    /// Creates a `ProviderError` from a message.
    pub fn provider_error(msg: impl Into<String>) -> Self {
        Self::ProviderError(msg.into())
    }

    /// Creates an `Internal` error from a message.
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }

    /// Returns the error message string.
    pub fn message(&self) -> &str {
        match self {
            Self::BadRequest(msg) => msg,
            Self::Unauthorized(msg) => msg,
            Self::RateLimit(msg) => msg,
            Self::Timeout(msg) => msg,
            Self::ProviderError(msg) => msg,
            Self::Internal(msg) => msg,
        }
    }

    /// Returns the error type string used in the JSON response.
    pub fn error_type(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "invalid_request_error",
            Self::Unauthorized(_) => "auth_error",
            Self::RateLimit(_) => "rate_limit_error",
            Self::Timeout(_) => "timeout_error",
            Self::ProviderError(_) => "provider_error",
            Self::Internal(_) => "gateway_error",
        }
    }

    /// Returns the HTTP status code for this error.
    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::RateLimit(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::Timeout(_) => StatusCode::REQUEST_TIMEOUT,
            Self::ProviderError(_) => StatusCode::BAD_GATEWAY,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl std::fmt::Display for GatewayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.error_type(), self.message())
    }
}

impl std::fmt::Debug for GatewayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GatewayError::{}({:?})",
            self.error_type(),
            self.message()
        )
    }
}

impl std::error::Error for GatewayError {}

impl From<anyhow::Error> for GatewayError {
    fn from(err: anyhow::Error) -> Self {
        // Check if the error message indicates a rate limit or timeout
        let msg = err.to_string();
        let lower = msg.to_lowercase();
        if lower.contains("rate limit")
            || lower.contains("429")
            || lower.contains("too many requests")
        {
            Self::RateLimit(msg)
        } else if lower.contains("timeout") || lower.contains("timed out") || lower.contains("408")
        {
            Self::Timeout(msg)
        } else if lower.contains("unauthorized")
            || lower.contains("401")
            || lower.contains("api key")
        {
            Self::Unauthorized(msg)
        } else if lower.contains("bad request")
            || lower.contains("400")
            || lower.contains("invalid")
        {
            Self::BadRequest(msg)
        } else if lower.contains("500")
            || lower.contains("502")
            || lower.contains("503")
            || lower.contains("504")
            || lower.contains("server error")
        {
            Self::ProviderError(msg)
        } else {
            Self::Internal(msg)
        }
    }
}

impl From<serde_json::Error> for GatewayError {
    fn from(err: serde_json::Error) -> Self {
        Self::BadRequest(err.to_string())
    }
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let error_type = self.error_type();
        let message = self.message().to_string();
        // Opt-in crash reporting: only server-side failures (5xx) are reported.
        // Client errors (4xx) are expected traffic and never leave the machine.
        if status.is_server_error() {
            brainiak_telemetry::crash::report_error(&format!("gateway_{error_type}"), &message);
        }
        let body = json!({ "error": { "message": message, "type": error_type } });
        (status, Json(body)).into_response()
    }
}

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

/// Build the Axum router with CORS for the OpenAI-compatible gateway.
///
/// Endpoints:
/// - `GET  /health` — liveness probe
/// - `GET  /v1/models` — list available models (OpenAI-compatible)
/// - `POST /v1/chat/completions` — chat completion (streaming + non-streaming)
/// - `GET  /dashboard` — observability overview (Sprint 35)
/// - `GET  /metrics/models` — model stats & rankings
/// - `GET  /metrics/providers` — provider stats
/// - `GET  /metrics/redactions` — redaction counts
/// - `GET  /metrics/conversations` — conversation stats
/// - `GET  /metrics/context` — context injection stats
/// - `GET  /metrics/errors` — error stats
pub fn build_router(state: SharedState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:5173".parse::<HeaderValue>().unwrap(),
            "http://localhost:4173".parse::<HeaderValue>().unwrap(),
            "http://localhost:3000".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:5173".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:4173".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:3000".parse::<HeaderValue>().unwrap(),
            "tauri://localhost".parse::<HeaderValue>().unwrap(),
            "https://tauri.localhost".parse::<HeaderValue>().unwrap(),
            "http://tauri.localhost".parse::<HeaderValue>().unwrap(),
        ])
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
        ]);

    Router::new()
        .route("/health", get(routes::health))
        .route("/v1/models", get(routes::list_models))
        .route("/v1/chat/completions", post(routes::chat_completions))
        .route(
            "/v1/chat/sessions",
            post(routes::create_session).get(routes::list_sessions),
        )
        .route("/v1/chat/sessions/{id}", get(routes::get_session))
        .route("/v1/chat/sessions/{id}/turns", post(routes::start_turn))
        .route(
            "/v1/chat/sessions/{id}/turns/{turn_id}/cancel",
            post(routes::cancel_turn),
        )
        .route("/dashboard", get(routes::dashboard))
        .route("/metrics/models", get(routes::models))
        .route("/metrics/providers", get(routes::providers))
        .route("/metrics/redactions", get(routes::redactions))
        .route("/metrics/conversations", get(routes::conversations))
        .route("/metrics/context", get(routes::context))
        .route("/metrics/errors", get(routes::errors))
        .route("/request-log", get(routes::request_log))
        .route("/tool-events", get(routes::tool_events))
        .route("/routing-decisions", get(routes::routing_decisions))
        .layer(cors)
        .with_state(state)
}

#[cfg(test)]
mod tests_storage_path {
    use super::*;
    use crate::config::GatewayConfig;

    /// Serializes tests that mutate the `BRAINIAK_STORAGE_PATH` env var,
    /// preventing race conditions when `cargo test` runs in parallel.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn resolve_storage_path_uses_env_var() {
        let _guard = ENV_LOCK.lock().unwrap();
        let old = std::env::var("BRAINIAK_STORAGE_PATH").ok();
        // SAFETY: mutex prevents concurrent access to this env var.
        unsafe { std::env::set_var("BRAINIAK_STORAGE_PATH", "/tmp/env_override.db") };

        let config = GatewayConfig::default();
        let path = resolve_storage_path(&config).unwrap();
        assert_eq!(path, std::path::PathBuf::from("/tmp/env_override.db"));

        // Restore
        match old {
            Some(v) => unsafe { std::env::set_var("BRAINIAK_STORAGE_PATH", v) },
            None => unsafe { std::env::remove_var("BRAINIAK_STORAGE_PATH") },
        }
    }

    #[test]
    fn resolve_storage_path_uses_config_path() {
        let _guard = ENV_LOCK.lock().unwrap();
        let old = std::env::var("BRAINIAK_STORAGE_PATH").ok();
        // SAFETY: mutex prevents concurrent access to this env var.
        unsafe { std::env::remove_var("BRAINIAK_STORAGE_PATH") };

        let yaml = r#"
providers: {}
aliases: {}
storage:
  path: /tmp/config_path.db
"#;
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        let path = resolve_storage_path(&config).unwrap();
        assert_eq!(path, std::path::PathBuf::from("/tmp/config_path.db"));

        match old {
            Some(v) => unsafe { std::env::set_var("BRAINIAK_STORAGE_PATH", v) },
            None => unsafe { std::env::remove_var("BRAINIAK_STORAGE_PATH") },
        }
    }
}

/// Resolves the address the gateway should bind to.
///
/// A bare port (`8080`) is interpreted as `127.0.0.1:8080`. A full address
/// is returned as-is, allowing explicit `0.0.0.0` binding when required.
fn resolve_bind_addr(addr: &str) -> Result<SocketAddr> {
    if let Ok(socket) = addr.parse::<SocketAddr>() {
        return Ok(socket);
    }
    if let Ok(port) = addr.parse::<u16>() {
        return Ok(SocketAddr::from(([127, 0, 0, 1], port)));
    }
    anyhow::bail!("invalid bind address: {addr}")
}

/// Start the gateway server on the given address.
///
/// # Security
///
/// The gateway binds to `127.0.0.1` by default. Binding to `0.0.0.0`
/// requires passing a full `0.0.0.0:<port>` address.
pub async fn serve(state: SharedState, addr: &str) -> Result<()> {
    // Panic hook is installed unconditionally; it only sends when the user
    // opted in AND an endpoint is configured (see brainiak-telemetry::crash).
    brainiak_telemetry::crash::install_panic_hook();

    let bind_addr = resolve_bind_addr(addr)?;

    eprintln!("brainiak-gateway: listening on http://{bind_addr}");
    eprintln!(
        "brainiak-gateway: upstream provider = {}",
        state.provider_config.id
    );

    let app = build_router(state);
    let app = if let Some(auth) = GatewayAuth::from_env() {
        app.layer(middleware::from_fn(require_auth))
            .layer(Extension(Arc::new(auth)))
    } else {
        app
    };

    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
    use chrono::Utc;
    use std::net::{IpAddr, Ipv4Addr};
    use tower::ServiceExt;

    fn test_state() -> Arc<GatewayState> {
        let config = RemoteModelProviderConfig {
            id: "test-provider".to_string(),
            kind: ModelProviderKind::OpenAiCompatible,
            base_url: "http://localhost:9999/v1".to_string(),
            chat_path: "/chat/completions".to_string(),
            embed_path: "/embeddings".to_string(),
            models_path: Some("/models".to_string()),
            api_key_secret_ref: None,
            default_model: Some("test-model".to_string()),
            supports_tool_calls: true,
            supports_streaming: true,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: Utc::now(),
        };
        Arc::new(GatewayState::new(config))
    }

    #[test]
    fn bind_addr_defaults_to_loopback() {
        let addr = resolve_bind_addr("8080").unwrap();
        assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)));
        assert_eq!(addr.port(), 8080);
    }

    #[test]
    fn bind_addr_parses_full_address() {
        let addr = resolve_bind_addr("0.0.0.0:8080").unwrap();
        assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)));
        assert_eq!(addr.port(), 8080);
    }

    #[test]
    fn bind_addr_rejects_invalid_input() {
        assert!(resolve_bind_addr("not-an-address").is_err());
    }

    #[test]
    fn gateway_auth_validates_bearer_token() {
        let auth = GatewayAuth::new("secret-token".to_string());
        assert!(auth.validate_token("Bearer secret-token"));
        assert!(!auth.validate_token("Bearer wrong-token"));
        assert!(!auth.validate_token("Basic secret-token"));
        assert!(!auth.validate_token(""));
    }

    #[test]
    fn gateway_auth_from_env_requires_non_empty_value() {
        // SAFETY: tests run sequentially and no other thread reads this var.
        unsafe {
            std::env::set_var("BRAINIAK_GATEWAY_TOKEN", "");
        }
        assert!(GatewayAuth::from_env().is_none());
        unsafe {
            std::env::remove_var("BRAINIAK_GATEWAY_TOKEN");
        }
    }

    #[tokio::test]
    async fn auth_middleware_blocks_unauthenticated() {
        let state = test_state();
        let auth = GatewayAuth::new("secret".to_string());
        let app = build_router(state)
            .layer(middleware::from_fn(require_auth))
            .layer(Extension(Arc::new(auth)));

        let req = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn auth_middleware_accepts_valid_token() {
        let state = test_state();
        let auth = GatewayAuth::new("secret".to_string());
        let app = build_router(state)
            .layer(middleware::from_fn(require_auth))
            .layer(Extension(Arc::new(auth)));

        let req = Request::builder()
            .uri("/health")
            .header("authorization", "Bearer secret")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[test]
    fn gateway_error_rate_limit_returns_429() {
        let err = GatewayError::rate_limit("rate limited");
        assert_eq!(err.status_code(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(err.error_type(), "rate_limit_error");
        assert_eq!(err.message(), "rate limited");
    }

    #[test]
    fn gateway_error_timeout_returns_408() {
        let err = GatewayError::timeout("request timed out");
        assert_eq!(err.status_code(), StatusCode::REQUEST_TIMEOUT);
        assert_eq!(err.error_type(), "timeout_error");
    }

    #[test]
    fn gateway_error_bad_request_returns_400() {
        let err = GatewayError::bad_request("invalid model");
        assert_eq!(err.status_code(), StatusCode::BAD_REQUEST);
        assert_eq!(err.error_type(), "invalid_request_error");
    }

    #[test]
    fn gateway_error_unauthorized_returns_401() {
        let err = GatewayError::Unauthorized("missing api key".to_string());
        assert_eq!(err.status_code(), StatusCode::UNAUTHORIZED);
        assert_eq!(err.error_type(), "auth_error");
    }

    #[test]
    fn gateway_error_provider_error_returns_502() {
        let err = GatewayError::provider_error("upstream 500");
        assert_eq!(err.status_code(), StatusCode::BAD_GATEWAY);
        assert_eq!(err.error_type(), "provider_error");
    }

    #[test]
    fn gateway_error_internal_returns_500() {
        let err = GatewayError::internal("unexpected failure");
        assert_eq!(err.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(err.error_type(), "gateway_error");
    }

    #[test]
    fn gateway_error_from_anyhow_classifies_rate_limit() {
        let err: GatewayError = anyhow::anyhow!("rate limit exceeded").into();
        assert!(matches!(err, GatewayError::RateLimit(_)));
    }

    #[test]
    fn gateway_error_from_anyhow_classifies_timeout() {
        let err: GatewayError = anyhow::anyhow!("request timed out").into();
        assert!(matches!(err, GatewayError::Timeout(_)));
    }

    #[test]
    fn gateway_error_from_anyhow_classifies_unauthorized() {
        let err: GatewayError = anyhow::anyhow!("unauthorized: invalid api key").into();
        assert!(matches!(err, GatewayError::Unauthorized(_)));
    }

    #[test]
    fn gateway_error_from_anyhow_defaults_to_internal() {
        let err: GatewayError = anyhow::anyhow!("some unexpected error").into();
        assert!(matches!(err, GatewayError::Internal(_)));
    }

    #[test]
    fn gateway_error_into_response_returns_correct_status() {
        let err = GatewayError::rate_limit("too many requests");
        let response = err.into_response();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[test]
    fn gateway_error_display_includes_type_and_message() {
        let err = GatewayError::timeout("connection timed out");
        let display = format!("{}", err);
        assert!(display.contains("timeout_error"));
        assert!(display.contains("connection timed out"));
    }
}
