//! Fallback management for provider/model failover.
//!
//! When a provider returns rate limits, server errors, or times out,
//! the fallback manager decides the next model to try and records the event.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Trigger that caused a fallback.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FallbackTrigger {
    RateLimit,
    ServerError5xx,
    Timeout,
    NetworkError,
}

/// A single fallback policy for a model.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FallbackPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_rate_limit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_5xx: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_timeout: Option<String>,
}

/// Fallback configuration keyed by model name.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FallbackConfig {
    #[serde(default)]
    pub policies: HashMap<String, FallbackPolicy>,
}

impl FallbackConfig {
    /// Loads fallback configuration from a YAML string.
    pub fn from_yaml(yaml: &str) -> Result<Self, serde_yaml::Error> {
        serde_yaml::from_str(yaml)
    }

    /// Returns the fallback policy for a given model, if any.
    pub fn policy_for(&self, model: &str) -> Option<&FallbackPolicy> {
        self.policies.get(model)
    }
}

/// A recorded fallback event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FallbackEvent {
    pub from_model: String,
    pub to_model: String,
    pub trigger: FallbackTrigger,
    pub timestamp: DateTime<Utc>,
    pub request_id: String,
}

/// Manages fallback policies and records fallback events.
#[derive(Debug, Clone)]
pub struct FallbackManager {
    config: FallbackConfig,
    events: std::sync::Arc<std::sync::Mutex<Vec<FallbackEvent>>>,
}

impl FallbackManager {
    /// Creates a new fallback manager from the given configuration.
    pub fn new(config: FallbackConfig) -> Self {
        Self {
            config,
            events: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }

    /// Determines whether a fallback model is configured for the given model and trigger.
    pub fn should_fallback(&self, model: &str, trigger: FallbackTrigger) -> Option<String> {
        let policy = self.config.policy_for(model)?;
        match trigger {
            FallbackTrigger::RateLimit => policy.on_rate_limit.clone(),
            FallbackTrigger::ServerError5xx => policy.on_5xx.clone(),
            FallbackTrigger::Timeout => policy.on_timeout.clone(),
            FallbackTrigger::NetworkError => {
                // Network errors are treated like server errors by default.
                policy.on_5xx.clone()
            }
        }
    }

    /// Records that a fallback occurred.
    pub fn record_fallback(&self, from_model: &str, to_model: &str, trigger: FallbackTrigger) {
        let event = FallbackEvent {
            from_model: from_model.to_string(),
            to_model: to_model.to_string(),
            trigger,
            timestamp: Utc::now(),
            request_id: uuid::Uuid::new_v4().to_string(),
        };
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
    }

    /// Returns a copy of all recorded fallback events.
    pub fn events(&self) -> Vec<FallbackEvent> {
        self.events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_yaml() -> &'static str {
        r#"
policies:
  umans-kimi-k2.7:
    on_rate_limit: "openrouter/deepseek-v4-flash"
    on_5xx: "local-llm"
    on_timeout: "openrouter/deepseek-v4-flash"
  openrouter/deepseek-v4-flash:
    on_rate_limit: "local-llm"
"#
    }

    #[test]
    fn loads_fallback_config_from_yaml() {
        let config = FallbackConfig::from_yaml(sample_yaml()).unwrap();
        assert_eq!(config.policies.len(), 2);
        let policy = config.policy_for("umans-kimi-k2.7").unwrap();
        assert_eq!(
            policy.on_rate_limit,
            Some("openrouter/deepseek-v4-flash".to_string())
        );
    }

    #[test]
    fn should_fallback_on_rate_limit() {
        let config = FallbackConfig::from_yaml(sample_yaml()).unwrap();
        let manager = FallbackManager::new(config);
        let next = manager.should_fallback("umans-kimi-k2.7", FallbackTrigger::RateLimit);
        assert_eq!(next, Some("openrouter/deepseek-v4-flash".to_string()));
    }

    #[test]
    fn should_fallback_on_5xx() {
        let config = FallbackConfig::from_yaml(sample_yaml()).unwrap();
        let manager = FallbackManager::new(config);
        let next = manager.should_fallback("umans-kimi-k2.7", FallbackTrigger::ServerError5xx);
        assert_eq!(next, Some("local-llm".to_string()));
    }

    #[test]
    fn should_fallback_on_network_error_uses_5xx_policy() {
        let config = FallbackConfig::from_yaml(sample_yaml()).unwrap();
        let manager = FallbackManager::new(config);
        let next = manager.should_fallback("umans-kimi-k2.7", FallbackTrigger::NetworkError);
        assert_eq!(next, Some("local-llm".to_string()));
    }

    #[test]
    fn should_not_fallback_without_policy() {
        let config = FallbackConfig::default();
        let manager = FallbackManager::new(config);
        let next = manager.should_fallback("unknown", FallbackTrigger::RateLimit);
        assert!(next.is_none());
    }

    #[test]
    fn records_fallback() {
        let config = FallbackConfig::default();
        let manager = FallbackManager::new(config);
        manager.record_fallback("model-a", "model-b", FallbackTrigger::RateLimit);
        let events = manager.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].from_model, "model-a");
        assert_eq!(events[0].to_model, "model-b");
        assert_eq!(events[0].trigger, FallbackTrigger::RateLimit);
        assert!(!events[0].request_id.is_empty());
    }

    #[test]
    fn serializes_and_deserializes_trigger() {
        let trigger = FallbackTrigger::ServerError5xx;
        let json = serde_json::to_string(&trigger).unwrap();
        assert_eq!(json, "\"server_error5xx\"");
        let parsed: FallbackTrigger = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, trigger);
    }
}
