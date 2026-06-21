//! Internal observability dashboard endpoints for the gateway.
//!
//! These endpoints are intended for local dashboard consumption and return JSON
//! summaries of request metrics, model/provider performance, redactions,
//! conversations, context injection, and errors.

use axum::{extract::State, response::Json};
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
