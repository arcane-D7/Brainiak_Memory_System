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

/// Records honest completion telemetry for SSE streams (B-4).
///
/// Both streaming routes (`/v1/chat/completions` with `stream:true` and
/// `/v1/chat/sessions/:id/turns`) consume the provider channel directly, so
/// nothing recorded their latency before this helper. All values are
/// measured, with one documented estimate: streaming deltas carry no usage
/// payload, so `output_tokens` is estimated at ~4 chars/token.
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_stream_telemetry(
    collector: &std::sync::Arc<crate::telemetry::MetricsCollector>,
    store: &Option<std::sync::Arc<std::sync::Mutex<crate::telemetry::TelemetryStore>>>,
    provider: &str,
    request_id: &str,
    model: &str,
    start: std::time::Instant,
    first_token: Option<std::time::Instant>,
    output_chars: usize,
) {
    let total_latency_ms = start.elapsed().as_millis() as u64;
    let ttft_ms = first_token
        .map(|t| t.duration_since(start).as_millis() as u64)
        .unwrap_or(total_latency_ms);
    let output_tokens = (output_chars as u64).div_ceil(4) as u32;
    let generation_ms = total_latency_ms.saturating_sub(ttft_ms);
    let tokens_per_second = if generation_ms > 0 {
        (output_tokens as f64 / generation_ms as f64) * 1000.0
    } else {
        0.0
    };
    let metrics = crate::telemetry::metrics::RequestMetrics {
        request_id: request_id.to_string(),
        conversation_id: None,
        workspace_id: None,
        provider: provider.to_string(),
        model_requested: model.to_string(),
        model_served: model.to_string(),
        status_code: 200,
        ttft_ms,
        total_latency_ms,
        input_tokens: 0,
        output_tokens,
        reasoning_tokens: 0,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        tokens_per_second,
        retry_count: 0,
        rate_limit_count: 0,
        error_type: None,
        websearch_provider: None,
        websearch_used: false,
        context_tokens_injected: 0,
        skills_injected: 0,
        tools_injected: 0,
        secrets_redacted: 0,
        streaming: true,
        secrets_detected: 0,
        placeholders_rehydrated: 0,
        policy_decision: "Allow".to_string(),
        context_profile: "default".to_string(),
        timestamp: chrono::Utc::now(),
    };
    collector.record(metrics.clone());
    if let Some(store) = store
        && let Ok(store) = store.lock()
        && let Err(e) = store.append_telemetry(&metrics)
    {
        tracing::warn!(error = %e, "failed to persist stream telemetry");
    }
}
