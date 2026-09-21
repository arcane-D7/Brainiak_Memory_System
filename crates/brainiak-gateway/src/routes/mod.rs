//! HTTP route handlers for the gateway.
//!
//! Endpoints:
//! - `GET  /health` — liveness probe
//! - `GET  /v1/models` — list available models (OpenAI-compatible)
//! - `POST /v1/chat/completions` — chat completion (streaming + non-streaming)

pub mod chat_completions;
pub mod chat_sessions;
pub mod health;
pub mod metrics;
pub mod models;

pub use chat_completions::chat_completions;
pub use chat_sessions::{cancel_turn, create_session, get_session, list_sessions, start_turn};
pub use health::health;
pub use metrics::{
    context, conversations, dashboard, errors, models, providers, redactions, request_log,
    routing_decisions, tool_events,
};
pub use models::list_models;
