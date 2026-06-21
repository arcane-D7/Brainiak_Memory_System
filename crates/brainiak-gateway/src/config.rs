//! Provider configuration loader — reads `brainiak.providers.yaml`.
//!
//! This module parses the YAML configuration that defines providers,
//! their capabilities, custom headers, and model aliases.
//!
//! API keys are NEVER stored in the YAML — they are read from environment
//! variables referenced by `api_key_env`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Config types
// ---------------------------------------------------------------------------

/// The root configuration loaded from `brainiak.providers.yaml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GatewayConfig {
    #[serde(default)]
    pub providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    pub aliases: HashMap<String, AliasConfig>,
    #[serde(default)]
    pub storage: StorageConfig,
}

/// Configuration for a single provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub base_url: String,
    pub api_key_env: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub default_headers: HashMap<String, String>,
    #[serde(default)]
    pub models: HashMap<String, ModelConfig>,
}

fn default_kind() -> String {
    "openai_compatible".to_string()
}

/// Configuration for a specific model within a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub upstream_model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub websearch_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_completion_tokens: Option<u32>,
}

/// Configuration for a model alias.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AliasConfig {
    pub provider: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Loader
// ---------------------------------------------------------------------------

impl GatewayConfig {
    /// Loads the configuration from a YAML string.
    pub fn from_yaml(yaml: &str) -> Result<Self, ConfigError> {
        serde_yaml::from_str(yaml).map_err(|e| ConfigError::Parse(e.to_string()))
    }

    /// Loads the configuration from a file path.
    pub fn from_file(path: &str) -> Result<Self, ConfigError> {
        let contents = std::fs::read_to_string(path)
            .map_err(|e| ConfigError::Io(format!("failed to read {path}: {e}")))?;
        Self::from_yaml(&contents)
    }

    /// Resolves an alias to its provider + model configuration.
    ///
    /// Returns `None` if the alias is not found.
    pub fn resolve_alias(&self, alias: &str) -> Option<ResolvedAlias> {
        let alias_cfg = self.aliases.get(alias)?;
        let provider_cfg = self.providers.get(&alias_cfg.provider)?;

        Some(ResolvedAlias {
            provider_id: alias_cfg.provider.clone(),
            model_alias: alias.to_string(),
            upstream_model: provider_cfg
                .models
                .get(&alias_cfg.model)
                .map(|m| m.upstream_model.clone())
                .unwrap_or_else(|| alias_cfg.model.clone()),
            model_config: provider_cfg.models.get(&alias_cfg.model).cloned(),
            provider_config: provider_cfg.clone(),
            workspace_id: alias_cfg.workspace_id.clone(),
        })
    }

    /// Resolves the API key for a provider from the environment variable.
    ///
    /// Returns `None` if the environment variable is not set.
    pub fn resolve_api_key(&self, provider_id: &str) -> Option<String> {
        let provider = self.providers.get(provider_id)?;
        std::env::var(&provider.api_key_env).ok()
    }
}

/// A resolved alias — contains all the information needed to route a request.
#[derive(Debug, Clone)]
pub struct ResolvedAlias {
    pub provider_id: String,
    pub model_alias: String,
    pub upstream_model: String,
    pub model_config: Option<ModelConfig>,
    pub provider_config: ProviderConfig,
    pub workspace_id: Option<String>,
}

/// Storage configuration for the gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    /// Path to the SQLite database file.
    /// Default: ~/.brainiak/gateway.db
    /// Can be overridden by `BRAINIAK_STORAGE_PATH` env var.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Whether the database is encrypted (UX-4402).
    /// When true, the gateway expects an encrypted SQLite database.
    /// Default: false
    #[serde(default)]
    pub encrypted: bool,
    /// Data retention period in days (UX-4402).
    /// Records older than this are eligible for cleanup.
    /// Default: 30 days
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            path: None,
            encrypted: false,
            retention_days: default_retention_days(),
        }
    }
}

fn default_retention_days() -> u32 {
    30
}

/// Configuration error type.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("parse error: {0}")]
    Parse(String),
    #[error("io error: {0}")]
    Io(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_YAML: &str = r#"
providers:
  umans:
    base_url: "https://api.umans.ai/v1"
    api_key_env: "UMANS_API_KEY"
    kind: "openai_compatible"
    default_headers:
      X-Umans-Websearch-Provider: "native"
    models:
      kimi-debugger:
        upstream_model: "umans-kimi-k2.7"
        reasoning_effort: "medium"
        websearch_provider: "native"
        max_completion_tokens: 12000

  openrouter:
    base_url: "https://openrouter.ai/api/v1"
    api_key_env: "OPENROUTER_API_KEY"
    kind: "openrouter"
    default_headers:
      HTTP-Referer: "http://localhost"
    models:
      deepseek-flash:
        upstream_model: "deepseek/deepseek-v4-flash:nitro"
        max_completion_tokens: 16000

aliases:
  brainiak/home_app/debug:
    provider: "umans"
    model: "kimi-debugger"
    workspace_id: "home_app"
  brainiak/llm-worker/fast:
    provider: "openrouter"
    model: "deepseek-flash"
"#;

    #[test]
    fn parses_yaml_config() {
        let config = GatewayConfig::from_yaml(TEST_YAML).unwrap();
        assert_eq!(config.providers.len(), 2);
        assert!(config.providers.contains_key("umans"));
        assert!(config.providers.contains_key("openrouter"));
    }

    #[test]
    fn resolves_known_alias() {
        let config = GatewayConfig::from_yaml(TEST_YAML).unwrap();
        let resolved = config.resolve_alias("brainiak/home_app/debug").unwrap();
        assert_eq!(resolved.provider_id, "umans");
        assert_eq!(resolved.upstream_model, "umans-kimi-k2.7");
        assert_eq!(resolved.workspace_id, Some("home_app".to_string()));

        let model_cfg = resolved.model_config.unwrap();
        assert_eq!(model_cfg.reasoning_effort, Some("medium".to_string()));
        assert_eq!(model_cfg.websearch_provider, Some("native".to_string()));
    }

    #[test]
    fn returns_none_for_unknown_alias() {
        let config = GatewayConfig::from_yaml(TEST_YAML).unwrap();
        assert!(config.resolve_alias("brainiak/unknown/model").is_none());
    }

    #[test]
    fn resolves_api_key_from_env() {
        // SAFETY: This is a test — no other threads are accessing this env var.
        unsafe { std::env::set_var("TEST_UMANS_KEY", "test-key-value") };
        let yaml = r#"
providers:
  test_provider:
    base_url: "https://api.test.com"
    api_key_env: "TEST_UMANS_KEY"
"#;
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        let key = config.resolve_api_key("test_provider").unwrap();
        assert_eq!(key, "test-key-value");
        // SAFETY: This is a test — no other threads are accessing this env var.
        unsafe { std::env::remove_var("TEST_UMANS_KEY") };
    }

    #[test]
    fn returns_none_for_missing_env_var() {
        let yaml = r#"
providers:
  test_provider:
    base_url: "https://api.test.com"
    api_key_env: "NONEXISTENT_VAR_12345"
"#;
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        assert!(config.resolve_api_key("test_provider").is_none());
    }

    #[test]
    fn returns_none_for_unknown_provider() {
        let config = GatewayConfig::from_yaml(TEST_YAML).unwrap();
        assert!(config.resolve_api_key("unknown_provider").is_none());
    }

    #[test]
    fn parses_empty_yaml() {
        let config = GatewayConfig::from_yaml("").unwrap();
        assert!(config.providers.is_empty());
        assert!(config.aliases.is_empty());
    }

    #[test]
    fn fails_on_invalid_yaml() {
        let result = GatewayConfig::from_yaml("providers: [invalid");
        assert!(result.is_err());
    }

    #[test]
    fn parses_storage_config_defaults() {
        let yaml = r#"
providers: {}
aliases: {}
storage:
  path: /tmp/test.db
"#;
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        assert_eq!(config.storage.path.as_deref(), Some("/tmp/test.db"));
        assert!(!config.storage.encrypted);
        assert_eq!(config.storage.retention_days, 30);
    }

    #[test]
    fn parses_storage_config_encrypted() {
        let yaml = r#"
providers: {}
aliases: {}
storage:
  path: /tmp/encrypted.db
  encrypted: true
  retention_days: 90
"#;
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        assert_eq!(config.storage.path.as_deref(), Some("/tmp/encrypted.db"));
        assert!(config.storage.encrypted);
        assert_eq!(config.storage.retention_days, 90);
    }

    #[test]
    fn storage_config_defaults_when_absent() {
        let yaml = "providers: {}\naliases: {}\n";
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        assert!(config.storage.path.is_none());
        assert!(!config.storage.encrypted);
        assert_eq!(config.storage.retention_days, 30);
    }
}
