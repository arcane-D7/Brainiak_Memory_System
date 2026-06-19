//! HTTP route handlers for the gateway.
//!
//! Endpoints:
//! - `GET  /health` — liveness probe
//! - `GET  /v1/models` — list available models (OpenAI-compatible)
//! - `POST /v1/chat/completions` — chat completion (streaming + non-streaming)

pub mod chat_completions;
pub mod health;
pub mod models;

pub use chat_completions::chat_completions;
pub use health::health;
pub use models::list_models;
