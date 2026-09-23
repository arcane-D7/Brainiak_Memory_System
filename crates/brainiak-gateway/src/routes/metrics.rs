//! Internal observability dashboard endpoints for the gateway.
//!
//! These endpoints are intended for local dashboard consumption and return JSON
//! summaries of request metrics, model/provider performance, redactions,
//! conversations, context injection, and errors.

use axum::{
    extract::{Query, State},
    response::Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::SharedState;
use crate::telemetry::{ModelBenchmark, ModelStats, RequestMetrics};

/// Default number of recent requests to include in summaries.
const DEFAULT_RECENT_LIMIT: usize = 1000;

/// `GET /dashboard` — high-level gateway overview.
pub async fn dashboard(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);
    let (total_requests, errors) = aggregate_counts(&metrics);
    let providers = provider_counts(&metrics);
    let models = model_counts(&metrics);

    Json(json!({
        "total_requests": total_requests,
        "errors": errors,
        "providers": providers,
        "models": models,
        "avg_latency_ms": avg_latency(&metrics),
        "avg_tokens_per_second": avg_tokens_per_second(&metrics),
        "recent": metrics.len()
    }))
}

/// `GET /metrics/models` — per-model aggregated statistics and rankings.
pub async fn models(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);
    let stats = compute_model_stats(&metrics);
    let rankings = ModelBenchmark::generate_rankings(&stats);

    Json(json!({
        "stats": stats,
        "rankings": rankings
    }))
}

/// `GET /metrics/providers` — per-provider aggregated statistics.
pub async fn providers(State(state): State<SharedState>) -> Json<Value> {
    Json(json!(compute_provider_stats(
        &state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT)
    )))
}

/// `GET /metrics/redactions` — secret/PPI redaction counts.
pub async fn redactions(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);
    let total_secrets: u32 = metrics.iter().map(|m| m.secrets_redacted).sum();
    let by_workspace = group_by_key(
        &metrics,
        |m| m.workspace_id.clone().unwrap_or_default(),
        |m| m.secrets_redacted,
    );

    Json(json!({
        "total_secrets_redacted": total_secrets,
        "by_workspace": by_workspace
    }))
}

/// `GET /metrics/conversations` — conversation-level aggregation.
pub async fn conversations(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);
    let by_conversation = group_by_key(
        &metrics,
        |m| m.conversation_id.clone().unwrap_or_default(),
        |_m| 1_u32,
    );
    let unique_conversations = by_conversation.len();

    Json(json!({
        "unique_conversations": unique_conversations,
        "requests_by_conversation": by_conversation
    }))
}

/// `GET /metrics/context` — context injection statistics.
pub async fn context(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);
    let total_context: u32 = metrics.iter().map(|m| m.context_tokens_injected).sum();
    let avg_context = if metrics.is_empty() {
        0.0
    } else {
        total_context as f64 / metrics.len() as f64
    };

    Json(json!({
        "total_context_tokens_injected": total_context,
        "avg_context_tokens_per_request": avg_context,
        "total_skills_injected": metrics.iter().map(|m| m.skills_injected).sum::<u32>(),
        "total_tools_injected": metrics.iter().map(|m| m.tools_injected).sum::<u32>()
    }))
}

/// `GET /metrics/errors` — error statistics.
pub async fn errors(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);
    let mut by_type: HashMap<String, u32> = HashMap::new();
    let mut by_status: HashMap<u16, u32> = HashMap::new();

    for m in &metrics {
        if m.status_code >= 400 || m.error_type.is_some() {
            let key = m
                .error_type
                .clone()
                .unwrap_or_else(|| format!("http_{}", m.status_code));
            *by_type.entry(key).or_insert(0) += 1;
            *by_status.entry(m.status_code).or_insert(0) += 1;
        }
    }

    Json(json!({
        "total_errors": by_type.values().sum::<u32>(),
        "by_error_type": by_type,
        "by_status_code": by_status
    }))
}

/// Query parameters for /request-log (UX-4207).
#[derive(Debug, Deserialize)]
pub struct RequestLogParams {
    pub limit: Option<u32>,
    pub offset: Option<u32>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

/// GET /request-log — paginated, filterable raw request log (UX-4207).
pub async fn request_log(
    State(state): State<SharedState>,
    Query(params): Query<RequestLogParams>,
) -> Json<Value> {
    let limit = params.limit.unwrap_or(50).min(500) as usize;
    let offset = params.offset.unwrap_or(0) as usize;
    let provider_filter = params.provider.as_deref();
    let model_filter = params.model.as_deref();

    // Try persistent store first, fall back to in-memory
    let metrics = if let Some(ref store) = state.telemetry_store {
        if let Ok(store) = store.lock() {
            if let Some(filter) = provider_filter {
                store
                    .list_telemetry_by_provider(filter, limit + offset)
                    .unwrap_or_default()
            } else if let Some(filter) = model_filter {
                store
                    .list_telemetry_by_model(filter, limit + offset)
                    .unwrap_or_default()
            } else {
                store.list_telemetry(limit + offset).unwrap_or_default()
            }
        } else {
            state.metrics_collector.get_recent(limit + offset)
        }
    } else {
        state.metrics_collector.get_recent(limit + offset)
    };

    // Apply offset and convert to JSON
    let total = metrics.len();
    let entries: Vec<Value> = metrics
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|m| {
            serde_json::json!({
                "request_id": m.request_id,
                "conversation_id": m.conversation_id,
                "workspace_id": m.workspace_id,
                "provider": m.provider,
                "model_requested": m.model_requested,
                "model_served": m.model_served,
                "status_code": m.status_code,
                "ttft_ms": m.ttft_ms,
                "total_latency_ms": m.total_latency_ms,
                "input_tokens": m.input_tokens,
                "output_tokens": m.output_tokens,
                "reasoning_tokens": m.reasoning_tokens,
                "tokens_per_second": m.tokens_per_second,
                "retry_count": m.retry_count,
                "rate_limit_count": m.rate_limit_count,
                "error_type": m.error_type,
                "streaming": m.streaming,
                "secrets_detected": m.secrets_detected,
                "secrets_redacted": m.secrets_redacted,
                "placeholders_rehydrated": m.placeholders_rehydrated,
                "policy_decision": m.policy_decision,
                "context_profile": m.context_profile,
                "tools_injected": m.tools_injected,
                "skills_injected": m.skills_injected,
                "context_tokens_injected": m.context_tokens_injected,
                "timestamp": m.timestamp,
            })
        })
        .collect();

    Json(serde_json::json!({
        "total": total,
        "offset": offset,
        "limit": limit,
        "entries": entries,
    }))
}

/// GET /tool-events — tool call history with success/failure counts (UX-4207).
pub async fn tool_events(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);

    let total_requests = metrics.len();
    let requests_with_tools: usize = metrics.iter().filter(|m| m.tools_injected > 0).count();
    let total_tools_injected: u32 = metrics.iter().map(|m| m.tools_injected).sum();
    let total_skills_injected: u32 = metrics.iter().map(|m| m.skills_injected).sum();
    let total_context_tokens: u32 = metrics.iter().map(|m| m.context_tokens_injected).sum();

    // Recent tool-related entries
    let recent: Vec<Value> = metrics
        .iter()
        .filter(|m| m.tools_injected > 0 || m.skills_injected > 0)
        .take(50)
        .map(|m| {
            serde_json::json!({
                "request_id": m.request_id,
                "timestamp": m.timestamp,
                "tools_injected": m.tools_injected,
                "skills_injected": m.skills_injected,
                "context_tokens_injected": m.context_tokens_injected,
                "provider": m.provider,
                "model_served": m.model_served,
                "status_code": m.status_code,
            })
        })
        .collect();

    Json(serde_json::json!({
        "summary": {
            "total_requests": total_requests,
            "requests_with_tools": requests_with_tools,
            "total_tools_injected": total_tools_injected,
            "total_skills_injected": total_skills_injected,
            "total_context_tokens_injected": total_context_tokens,
        },
        "recent": recent,
    }))
}

/// GET /routing-decisions — provider/model selection reasoning (UX-4207).
pub async fn routing_decisions(State(state): State<SharedState>) -> Json<Value> {
    let metrics = state.metrics_collector.get_recent(DEFAULT_RECENT_LIMIT);

    // Provider distribution
    let provider_counts: HashMap<String, u32> =
        metrics.iter().fold(HashMap::new(), |mut acc, m| {
            *acc.entry(m.provider.clone()).or_insert(0) += 1;
            acc
        });

    // Model distribution
    let model_counts: HashMap<String, u32> = metrics.iter().fold(HashMap::new(), |mut acc, m| {
        *acc.entry(m.model_served.clone()).or_insert(0) += 1;
        acc
    });

    // Policy decision distribution
    let policy_counts: HashMap<String, u32> = metrics.iter().fold(HashMap::new(), |mut acc, m| {
        *acc.entry(m.policy_decision.clone()).or_insert(0) += 1;
        acc
    });

    // Fallback stats
    let total_retries: u32 = metrics.iter().map(|m| m.retry_count).sum();
    let total_rate_limits: u32 = metrics.iter().map(|m| m.rate_limit_count).sum();
    let requests_with_fallback: usize = metrics.iter().filter(|m| m.retry_count > 0).count();

    // Recent routing entries
    let recent: Vec<Value> = metrics
        .iter()
        .take(50)
        .map(|m| {
            serde_json::json!({
                "request_id": m.request_id,
                "timestamp": m.timestamp,
                "provider": m.provider,
                "model_requested": m.model_requested,
                "model_served": m.model_served,
                "policy_decision": m.policy_decision,
                "retry_count": m.retry_count,
                "rate_limit_count": m.rate_limit_count,
                "status_code": m.status_code,
                "total_latency_ms": m.total_latency_ms,
            })
        })
        .collect();

    Json(serde_json::json!({
        "provider_distribution": provider_counts,
        "model_distribution": model_counts,
        "policy_decision_distribution": policy_counts,
        "fallback_stats": {
            "total_retries": total_retries,
            "total_rate_limits": total_rate_limits,
            "requests_with_fallback": requests_with_fallback,
        },
        "recent": recent,
    }))
}

fn aggregate_counts(metrics: &[RequestMetrics]) -> (usize, u32) {
    let total = metrics.len();
    let errors = metrics
        .iter()
        .filter(|m| m.status_code >= 400 || m.error_type.is_some())
        .count() as u32;
    (total, errors)
}

fn provider_counts(metrics: &[RequestMetrics]) -> HashMap<String, u32> {
    group_by_key(metrics, |m| m.provider.clone(), |_m| 1_u32)
}

fn model_counts(metrics: &[RequestMetrics]) -> HashMap<String, u32> {
    group_by_key(metrics, |m| m.model_served.clone(), |_m| 1_u32)
}

fn avg_latency(metrics: &[RequestMetrics]) -> f64 {
    if metrics.is_empty() {
        0.0
    } else {
        metrics
            .iter()
            .map(|m| m.total_latency_ms as f64)
            .sum::<f64>()
            / metrics.len() as f64
    }
}

fn avg_tokens_per_second(metrics: &[RequestMetrics]) -> f64 {
    if metrics.is_empty() {
        0.0
    } else {
        metrics.iter().map(|m| m.tokens_per_second).sum::<f64>() / metrics.len() as f64
    }
}

fn group_by_key<K, V, F, G>(metrics: &[RequestMetrics], key_fn: F, value_fn: G) -> HashMap<K, V>
where
    K: std::hash::Hash + Eq + Clone,
    V: std::ops::AddAssign + Default + Copy,
    F: Fn(&RequestMetrics) -> K,
    G: Fn(&RequestMetrics) -> V,
{
    let mut map = HashMap::new();
    for m in metrics {
        *map.entry(key_fn(m)).or_insert(V::default()) += value_fn(m);
    }
    map
}

#[derive(Debug, Serialize, Deserialize)]
struct ProviderStats {
    provider: String,
    requests: u32,
    errors: u32,
    avg_latency_ms: f64,
    avg_tokens_per_second: f64,
    rate_limits: u32,
    retries: u32,
}

fn compute_provider_stats(metrics: &[RequestMetrics]) -> Vec<ProviderStats> {
    let mut grouped: HashMap<String, Vec<&RequestMetrics>> = HashMap::new();
    for m in metrics {
        grouped.entry(m.provider.clone()).or_default().push(m);
    }

    grouped
        .into_iter()
        .map(|(provider, group)| {
            let n = group.len() as u64;
            let errors = group
                .iter()
                .filter(|m| m.status_code >= 400 || m.error_type.is_some())
                .count() as u32;
            let avg_latency = if n == 0 {
                0.0
            } else {
                group.iter().map(|m| m.total_latency_ms as f64).sum::<f64>() / n as f64
            };
            let avg_tps = if n == 0 {
                0.0
            } else {
                group.iter().map(|m| m.tokens_per_second).sum::<f64>() / n as f64
            };
            ProviderStats {
                provider,
                requests: group.len() as u32,
                errors,
                avg_latency_ms: avg_latency,
                avg_tokens_per_second: avg_tps,
                rate_limits: group.iter().map(|m| m.rate_limit_count).sum(),
                retries: group.iter().map(|m| m.retry_count).sum(),
            }
        })
        .collect()
}

fn compute_model_stats(metrics: &[RequestMetrics]) -> Vec<ModelStats> {
    let mut grouped: HashMap<(String, String), Vec<&RequestMetrics>> = HashMap::new();
    for m in metrics {
        grouped
            .entry((m.provider.clone(), m.model_served.clone()))
            .or_default()
            .push(m);
    }

    grouped
        .into_iter()
        .map(|((provider, model), group)| {
            let n = group.len() as u64;
            let errors = group
                .iter()
                .filter(|m| m.status_code >= 400 || m.error_type.is_some())
                .count() as u32;
            let error_rate = if group.is_empty() {
                0.0
            } else {
                errors as f64 / group.len() as f64
            };
            let latencies: Vec<u64> = group.iter().map(|m| m.total_latency_ms).collect();
            let p50 = percentile(&latencies, 0.5);
            let p95 = percentile(&latencies, 0.95);
            let avg_tps = if n == 0 {
                0.0
            } else {
                group.iter().map(|m| m.tokens_per_second).sum::<f64>() / n as f64
            };
            let avg_context = if n == 0 {
                0.0
            } else {
                group
                    .iter()
                    .map(|m| m.context_tokens_injected as f64)
                    .sum::<f64>()
                    / n as f64
            };

            ModelStats {
                model,
                provider,
                p50_latency_ms: p50,
                p95_latency_ms: p95,
                avg_tokens_per_second: avg_tps,
                error_rate,
                rate_limit_rate: if group.is_empty() {
                    0.0
                } else {
                    group.iter().filter(|m| m.rate_limit_count > 0).count() as f64
                        / group.len() as f64
                },
                cost_per_1k_requests: 0.0,
                avg_injected_context: avg_context,
                total_requests: group.len() as u32,
            }
        })
        .collect()
}

fn percentile(sorted_input: &[u64], p: f64) -> u64 {
    if sorted_input.is_empty() {
        return 0;
    }
    let mut sorted = sorted_input.to_vec();
    sorted.sort_unstable();
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn sample(id: &str, provider: &str, model: &str, status: u16, latency: u64) -> RequestMetrics {
        RequestMetrics {
            request_id: id.to_string(),
            conversation_id: None,
            workspace_id: Some("ws".to_string()),
            provider: provider.to_string(),
            model_requested: model.to_string(),
            model_served: model.to_string(),
            status_code: status,
            ttft_ms: latency / 5,
            total_latency_ms: latency,
            input_tokens: 50,
            output_tokens: 50,
            reasoning_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            tokens_per_second: 100.0,
            retry_count: 0,
            rate_limit_count: 0,
            error_type: if status >= 400 {
                Some("rate_limit".to_string())
            } else {
                None
            },
            websearch_provider: None,
            websearch_used: false,
            context_tokens_injected: 100,
            skills_injected: 0,
            tools_injected: 0,
            secrets_redacted: 1,
            streaming: false,
            secrets_detected: 0,
            placeholders_rehydrated: 0,
            policy_decision: "Allow".to_string(),
            context_profile: "default".to_string(),
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn aggregate_counts_basic() {
        let m = vec![
            sample("r1", "openai", "gpt-4o", 200, 100),
            sample("r2", "openai", "gpt-4o", 429, 200),
        ];
        let (total, errors) = aggregate_counts(&m);
        assert_eq!(total, 2);
        assert_eq!(errors, 1);
    }

    #[test]
    fn provider_stats_grouped() {
        let m = vec![
            sample("r1", "openai", "gpt-4o", 200, 100),
            sample("r2", "openai", "gpt-4o", 200, 300),
            sample("r3", "anthropic", "claude", 500, 500),
        ];
        let stats = compute_provider_stats(&m);
        assert_eq!(stats.len(), 2);
        let openai = stats.iter().find(|s| s.provider == "openai").unwrap();
        assert_eq!(openai.requests, 2);
        assert_eq!(openai.avg_latency_ms, 200.0);
    }

    #[test]
    fn model_stats_computed() {
        let m = vec![
            sample("r1", "openai", "gpt-4o", 200, 100),
            sample("r2", "openai", "gpt-4o", 200, 300),
            sample("r3", "openai", "gpt-4o", 500, 500),
        ];
        let stats = compute_model_stats(&m);
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].total_requests, 3);
        assert_eq!(stats[0].error_rate, 1.0 / 3.0);
        assert_eq!(stats[0].p50_latency_ms, 300);
    }

    #[test]
    fn group_by_key_sums() {
        let m = vec![
            sample("r1", "openai", "gpt-4o", 200, 100),
            sample("r2", "anthropic", "claude", 200, 100),
        ];
        let counts = provider_counts(&m);
        assert_eq!(counts.get("openai"), Some(&1));
        assert_eq!(counts.get("anthropic"), Some(&1));
    }

    #[test]
    fn percentile_basic() {
        assert_eq!(percentile(&[100, 200, 300], 0.5), 200);
        assert_eq!(percentile(&[100, 200, 300, 400], 0.95), 400);
    }
}

#[cfg(test)]
mod tests_ux4207 {
    use super::*;
    use crate::GatewayState;
    use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
    use chrono::Utc;
    use std::sync::Arc;

    fn make_state() -> Arc<GatewayState> {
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

    #[tokio::test]
    async fn test_request_log_returns_paginated_results() {
        let state = make_state();
        let params = RequestLogParams {
            limit: Some(10),
            offset: Some(0),
            provider: None,
            model: None,
        };
        let result = request_log(State(state), Query(params)).await;
        let json = result.0;
        assert!(json["total"].as_u64().is_some());
        assert!(json["entries"].is_array());
    }

    #[tokio::test]
    async fn test_tool_events_returns_summary() {
        let state = make_state();
        let result = tool_events(State(state)).await;
        let json = result.0;
        assert!(json["summary"].is_object());
        assert!(json["summary"]["total_requests"].as_u64().is_some());
    }

    #[tokio::test]
    async fn test_routing_decisions_returns_distributions() {
        let state = make_state();
        let result = routing_decisions(State(state)).await;
        let json = result.0;
        assert!(json["provider_distribution"].is_object());
        assert!(json["model_distribution"].is_object());
        assert!(json["fallback_stats"].is_object());
    }
}
