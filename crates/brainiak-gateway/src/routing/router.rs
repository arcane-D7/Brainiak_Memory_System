//! Smart provider/model router.
//!
//! The router selects the best provider and model for a given request based
//! on task type, privacy level, required capabilities, latency/cost targets,
//! and provider health.

use serde::{Deserialize, Serialize};

/// The kind of task being routed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    SimpleQuestion,
    Debug,
    CodeEdit,
    WebResearch,
    LargeContext,
    ToolUse,
    SecretHeavy,
}

/// Privacy classification for a request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyLevel {
    Public,
    Internal,
    Sensitive,
    Secret,
}

/// A request for routing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingRequest {
    pub task_type: TaskType,
    pub required_capabilities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_target_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_target: Option<f64>,
    pub privacy_level: PrivacyLevel,
    pub context_size: u32,
    pub tool_support_required: bool,
    pub websearch_required: bool,
}

/// Static information about an available provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub kind: String,
    pub base_url: String,
    pub supports_tools: bool,
    pub supports_streaming: bool,
    pub supports_websearch: bool,
    pub max_context: u32,
    pub avg_latency_ms: u64,
    pub cost_per_1k: f64,
    pub healthy: bool,
}

/// The result of a routing decision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub provider: String,
    pub model: String,
    pub reason: String,
    pub estimated_latency_ms: u64,
    pub estimated_cost: f64,
    pub fallback_chain: Vec<String>,
}

/// Smart router for provider/model selection.
#[derive(Debug, Clone, Default)]
pub struct ProviderRouter;

impl ProviderRouter {
    /// Route a request to the best available provider and model.
    pub fn route(request: RoutingRequest, available_providers: &[ProviderInfo]) -> RoutingDecision {
        // Filter to healthy providers first.
        let mut candidates: Vec<&ProviderInfo> =
            available_providers.iter().filter(|p| p.healthy).collect();

        // Secret-heavy or Secret privacy requests should stay local.
        if request.privacy_level == PrivacyLevel::Secret
            || request.task_type == TaskType::SecretHeavy
        {
            candidates.retain(|p| p.kind == "local" || p.base_url == "local");
        }

        if request.tool_support_required {
            candidates.retain(|p| p.supports_tools);
        }

        if request.websearch_required || request.task_type == TaskType::WebResearch {
            candidates.retain(|p| p.supports_websearch);
        }

        if request.context_size > 0 {
            candidates.retain(|p| p.max_context >= request.context_size);
        }

        candidates.sort_by(|a, b| {
            let score_a = Self::score(&request, a);
            let score_b = Self::score(&request, b);
            score_a
                .partial_cmp(&score_b)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let chosen = candidates.first().copied().unwrap_or_else(|| {
            // No candidate matched all constraints; fall back to the first healthy provider.
            available_providers
                .iter()
                .find(|p| p.healthy)
                .unwrap_or(&available_providers[0])
        });

        let fallback_chain = candidates.iter().skip(1).map(|p| p.id.clone()).collect();

        RoutingDecision {
            provider: chosen.id.clone(),
            model: chosen.id.clone(),
            reason: format!(
                "selected for {:?} task with privacy {:?}",
                request.task_type, request.privacy_level
            ),
            estimated_latency_ms: chosen.avg_latency_ms,
            estimated_cost: Self::estimate_cost(&request, chosen),
            fallback_chain,
        }
    }

    fn score(request: &RoutingRequest, provider: &ProviderInfo) -> f64 {
        let mut score = 0.0;

        if let Some(target) = request.latency_target_ms {
            let penalty = if provider.avg_latency_ms > target {
                (provider.avg_latency_ms - target) as f64 * 0.1
            } else {
                0.0
            };
            score += penalty;
        }

        if let Some(target) = request.cost_target {
            let penalty = if provider.cost_per_1k > target {
                (provider.cost_per_1k - target) * 10.0
            } else {
                0.0
            };
            score += penalty;
        }

        score += provider.avg_latency_ms as f64 * 0.001;
        score += provider.cost_per_1k;

        // Debug and code editing tasks benefit from more capable models.
        if matches!(request.task_type, TaskType::Debug | TaskType::CodeEdit) {
            score -= provider.max_context as f64 * 0.000_01;
        }

        score
    }

    fn estimate_cost(request: &RoutingRequest, provider: &ProviderInfo) -> f64 {
        let tokens = ((request.context_size as f64) / 1000.0).max(1.0);
        provider.cost_per_1k * tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn providers() -> Vec<ProviderInfo> {
        vec![
            ProviderInfo {
                id: "local-llm".to_string(),
                kind: "local".to_string(),
                base_url: "local".to_string(),
                supports_tools: true,
                supports_streaming: true,
                supports_websearch: false,
                max_context: 32_000,
                avg_latency_ms: 150,
                cost_per_1k: 0.0,
                healthy: true,
            },
            ProviderInfo {
                id: "umans".to_string(),
                kind: "openai_compatible".to_string(),
                base_url: "https://api.umans.ai/v1".to_string(),
                supports_tools: true,
                supports_streaming: true,
                supports_websearch: true,
                max_context: 128_000,
                avg_latency_ms: 800,
                cost_per_1k: 0.005,
                healthy: true,
            },
            ProviderInfo {
                id: "openrouter".to_string(),
                kind: "openrouter".to_string(),
                base_url: "https://openrouter.ai/api/v1".to_string(),
                supports_tools: true,
                supports_streaming: true,
                supports_websearch: false,
                max_context: 64_000,
                avg_latency_ms: 400,
                cost_per_1k: 0.002,
                healthy: true,
            },
            ProviderInfo {
                id: "cheap".to_string(),
                kind: "openai_compatible".to_string(),
                base_url: "https://api.cheap.ai/v1".to_string(),
                supports_tools: false,
                supports_streaming: true,
                supports_websearch: false,
                max_context: 8_000,
                avg_latency_ms: 120,
                cost_per_1k: 0.0001,
                healthy: true,
            },
        ]
    }

    #[test]
    fn simple_question_prefers_fast_cheap_model() {
        let request = RoutingRequest {
            task_type: TaskType::SimpleQuestion,
            required_capabilities: vec![],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Public,
            context_size: 500,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        assert_eq!(decision.provider, "cheap");
    }

    #[test]
    fn debug_prefers_coding_model() {
        let request = RoutingRequest {
            task_type: TaskType::Debug,
            required_capabilities: vec!["code".to_string()],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Internal,
            context_size: 2_000,
            tool_support_required: true,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        assert_eq!(decision.provider, "umans");
    }

    #[test]
    fn web_research_requires_websearch() {
        let request = RoutingRequest {
            task_type: TaskType::WebResearch,
            required_capabilities: vec![],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Public,
            context_size: 1_000,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        assert_eq!(decision.provider, "umans");
        assert!(decision.fallback_chain.is_empty());
    }

    #[test]
    fn secret_request_stays_local() {
        let request = RoutingRequest {
            task_type: TaskType::CodeEdit,
            required_capabilities: vec![],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Secret,
            context_size: 1_000,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        assert_eq!(decision.provider, "local-llm");
    }

    #[test]
    fn large_context_filters_max_context() {
        let request = RoutingRequest {
            task_type: TaskType::LargeContext,
            required_capabilities: vec![],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Internal,
            context_size: 100_000,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        assert!(decision.provider == "umans" || decision.provider == "openrouter");
        assert!(decision.estimated_cost > 0.0);
    }

    #[test]
    fn latency_target_penalizes_slow_providers() {
        let request = RoutingRequest {
            task_type: TaskType::SimpleQuestion,
            required_capabilities: vec![],
            latency_target_ms: Some(200),
            cost_target: None,
            privacy_level: PrivacyLevel::Public,
            context_size: 500,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        assert!(decision.estimated_latency_ms <= 200);
        assert_eq!(decision.provider, "cheap");
    }

    #[test]
    fn unhealthy_providers_are_excluded() {
        let mut providers = providers();
        providers[3].healthy = false;
        let request = RoutingRequest {
            task_type: TaskType::SimpleQuestion,
            required_capabilities: vec![],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Public,
            context_size: 500,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers);
        assert_ne!(decision.provider, "cheap");
    }

    #[test]
    fn fallback_chain_is_populated() {
        let request = RoutingRequest {
            task_type: TaskType::SimpleQuestion,
            required_capabilities: vec![],
            latency_target_ms: None,
            cost_target: None,
            privacy_level: PrivacyLevel::Public,
            context_size: 500,
            tool_support_required: false,
            websearch_required: false,
        };
        let decision = ProviderRouter::route(request, &providers());
        // Expected order: cheap, local-llm, openrouter, umans
        assert!(!decision.fallback_chain.is_empty());
        assert!(!decision.fallback_chain.contains(&"cheap".to_string()));
    }
}
