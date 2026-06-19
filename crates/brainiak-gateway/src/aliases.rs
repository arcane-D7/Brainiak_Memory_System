//! Model alias resolver — maps Copilot-visible model names to provider + upstream model.
//!
//! Copilot sees simple model names like `brainiak/home_app/debug`.
//! Brainiak resolves these internally to:
//!
//! ```text
//! alias -> workspace profile -> provider -> upstream model
//!       -> context policy -> tool policy -> headers
//! ```
//!
//! This module provides the resolution logic using the gateway configuration.

use crate::config::{GatewayConfig, ModelConfig, ProviderConfig, ResolvedAlias};

/// Resolves a model alias to its full provider + model configuration.
///
/// Returns `None` if the alias is not found in the configuration.
///
/// # Arguments
///
/// * `config` - The gateway configuration containing providers and aliases
/// * `alias` - The model alias requested by Copilot (e.g. `brainiak/home_app/debug`)
pub fn resolve_alias(config: &GatewayConfig, alias: &str) -> Option<ResolvedAlias> {
    config.resolve_alias(alias)
}

/// Returns all available model aliases from the configuration.
///
/// These are the model names that should be returned by `GET /v1/models`.
pub fn list_aliases(config: &GatewayConfig) -> Vec<AliasInfo> {
    config
        .aliases
        .iter()
        .map(|(alias, cfg)| AliasInfo {
            id: alias.clone(),
            provider: cfg.provider.clone(),
            model: cfg.model.clone(),
            workspace_id: cfg.workspace_id.clone(),
        })
        .collect()
}

/// Information about a model alias — used for the models list endpoint.
#[derive(Debug, Clone)]
pub struct AliasInfo {
    pub id: String,
    pub provider: String,
    pub model: String,
    pub workspace_id: Option<String>,
}

/// Validates that all aliases in the config reference existing providers.
///
/// Returns a list of errors for any alias that references a non-existent provider.
pub fn validate_aliases(config: &GatewayConfig) -> Vec<String> {
    let mut errors = Vec::new();

    for (alias, cfg) in &config.aliases {
        if !config.providers.contains_key(&cfg.provider) {
            errors.push(format!(
                "alias '{alias}' references unknown provider '{}'",
                cfg.provider
            ));
        }
    }

    errors
}

/// Gets the model configuration for a resolved alias.
///
/// Returns `None` if the model is not configured for the provider.
pub fn get_model_config(resolved: &ResolvedAlias) -> Option<&ModelConfig> {
    resolved.model_config.as_ref()
}

/// Gets the provider configuration for a resolved alias.
pub fn get_provider_config(resolved: &ResolvedAlias) -> &ProviderConfig {
    &resolved.provider_config
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> GatewayConfig {
        let yaml = r#"
providers:
  umans:
    base_url: "https://api.umans.ai/v1"
    api_key_env: "UMANS_API_KEY"
    kind: "openai_compatible"
    models:
      kimi-debugger:
        upstream_model: "umans-kimi-k2.7"
        reasoning_effort: "medium"
  openrouter:
    base_url: "https://openrouter.ai/api/v1"
    api_key_env: "OPENROUTER_API_KEY"
    kind: "openrouter"
    models:
      deepseek-flash:
        upstream_model: "deepseek/deepseek-v4-flash:nitro"

aliases:
  brainiak/home_app/debug:
    provider: "umans"
    model: "kimi-debugger"
    workspace_id: "home_app"
  brainiak/llm-worker/fast:
    provider: "openrouter"
    model: "deepseek-flash"
"#;
        GatewayConfig::from_yaml(yaml).unwrap()
    }

    #[test]
    fn resolves_known_alias() {
        let config = test_config();
        let resolved = resolve_alias(&config, "brainiak/home_app/debug").unwrap();
        assert_eq!(resolved.provider_id, "umans");
        assert_eq!(resolved.upstream_model, "umans-kimi-k2.7");
        assert_eq!(resolved.workspace_id, Some("home_app".to_string()));
    }

    #[test]
    fn returns_none_for_unknown_alias() {
        let config = test_config();
        assert!(resolve_alias(&config, "brainiak/unknown/model").is_none());
    }

    #[test]
    fn lists_all_aliases() {
        let config = test_config();
        let aliases = list_aliases(&config);
        assert_eq!(aliases.len(), 2);

        let ids: Vec<&str> = aliases.iter().map(|a| a.id.as_str()).collect();
        assert!(ids.contains(&"brainiak/home_app/debug"));
        assert!(ids.contains(&"brainiak/llm-worker/fast"));
    }

    #[test]
    fn validates_aliases_with_no_errors() {
        let config = test_config();
        let errors = validate_aliases(&config);
        assert!(errors.is_empty());
    }

    #[test]
    fn detects_invalid_alias_provider() {
        let yaml = r#"
providers:
  umans:
    base_url: "https://api.umans.ai/v1"
    api_key_env: "UMANS_API_KEY"

aliases:
  brainiak/bad/alias:
    provider: "nonexistent_provider"
    model: "some-model"
"#;
        let config = GatewayConfig::from_yaml(yaml).unwrap();
        let errors = validate_aliases(&config);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("nonexistent_provider"));
    }

    #[test]
    fn gets_model_config_from_resolved() {
        let config = test_config();
        let resolved = resolve_alias(&config, "brainiak/home_app/debug").unwrap();
        let model_cfg = get_model_config(&resolved).unwrap();
        assert_eq!(model_cfg.upstream_model, "umans-kimi-k2.7");
        assert_eq!(model_cfg.reasoning_effort, Some("medium".to_string()));
    }

    #[test]
    fn gets_provider_config_from_resolved() {
        let config = test_config();
        let resolved = resolve_alias(&config, "brainiak/home_app/debug").unwrap();
        let provider_cfg = get_provider_config(&resolved);
        assert_eq!(provider_cfg.base_url, "https://api.umans.ai/v1");
    }
}
