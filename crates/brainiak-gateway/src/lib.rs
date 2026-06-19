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
pub mod providers;
pub mod routes;
pub mod routing;
pub mod sanitizer;
pub mod security;
pub mod telemetry;
pub mod tools;

use anyhow::Result;
use axum::{
    Router,
    http::{HeaderValue, Method, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::{get, post},
};
use brainiak_core::RemoteModelProviderConfig;
use serde_json::json;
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
}

pub type SharedState = Arc<GatewayState>;

impl GatewayState {
    /// Creates a new gateway state with a provider config and no gateway config.
    pub fn new(provider_config: RemoteModelProviderConfig) -> Self {
        Self {
            provider_config,
            gateway_config: None,
            metrics_collector: Arc::new(crate::telemetry::MetricsCollector::default()),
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
        }
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Gateway error that converts to an HTTP response.
pub struct GatewayError(pub anyhow::Error);

impl From<anyhow::Error> for GatewayError {
    fn from(err: anyhow::Error) -> Self {
        GatewayError(err)
    }
}

impl From<serde_json::Error> for GatewayError {
    fn from(err: serde_json::Error) -> Self {
        GatewayError(anyhow::anyhow!("{err}"))
    }
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let body = json!({ "error": { "message": self.0.to_string(), "type": "gateway_error" } });
        (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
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
        .route("/dashboard", get(routes::dashboard))
        .route("/metrics/models", get(routes::models))
        .route("/metrics/providers", get(routes::providers))
        .route("/metrics/redactions", get(routes::redactions))
        .route("/metrics/conversations", get(routes::conversations))
        .route("/metrics/context", get(routes::context))
        .route("/metrics/errors", get(routes::errors))
        .layer(cors)
        .with_state(state)
}

/// Start the gateway server on the given address.
///
/// # Security
///
/// The gateway binds to `127.0.0.1` by default. Binding to `0.0.0.0`
/// requires explicit configuration (Sprint 37 will enforce this).
pub async fn serve(state: SharedState, addr: &str) -> Result<()> {
    eprintln!("brainiak-gateway: listening on http://{addr}");
    eprintln!(
        "brainiak-gateway: upstream provider = {}",
        state.provider_config.id
    );
    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
