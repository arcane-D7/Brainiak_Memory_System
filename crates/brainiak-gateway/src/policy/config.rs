//! YAML policy configuration (UX-4407).
//!
//! Allows policies to be configured declaratively via a YAML file
//! (`brainiak.policies.yaml`) instead of being hardcoded in the engine.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Config types
// ---------------------------------------------------------------------------

/// The root YAML policy configuration loaded from `brainiak.policies.yaml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PolicyYamlConfig {
    #[serde(default)]
    pub policies: PoliciesConfig,
}

/// The top-level `policies` section.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PoliciesConfig {
    /// Secret handling policies.
    #[serde(default)]
    pub secrets: SecretsConfig,
    /// Provider-specific policies.
    #[serde(default)]
    pub providers: ProvidersConfig,
    /// Tool-specific policies (tool name → action).
    #[serde(default)]
    pub tools: HashMap<String, ToolPolicy>,
    /// Routing policies based on request characteristics.
    #[serde(default)]
    pub routing: RoutingConfig,
}

/// Secret handling configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretsConfig {
    /// Default action for detected secrets.
    #[serde(default = "default_secret_action")]
    pub default: PolicyAction,
    /// Action for private keys.
    #[serde(default = "default_private_key_action")]
    pub private_keys: PolicyAction,
    /// Action for env files.
    #[serde(default = "default_secret_action")]
    pub env_files: PolicyAction,
    /// Action for database URLs.
    #[serde(default = "default_secret_action")]
    pub database_urls: PolicyAction,
}

impl Default for SecretsConfig {
    fn default() -> Self {
        Self {
            default: default_secret_action(),
            private_keys: default_private_key_action(),
            env_files: default_secret_action(),
            database_urls: default_secret_action(),
        }
    }
}

fn default_secret_action() -> PolicyAction {
    PolicyAction::Redact
}

fn default_private_key_action() -> PolicyAction {
    PolicyAction::Block
}

/// Provider-specific configuration.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProvidersConfig {
    /// Remote provider policies.
    #[serde(default)]
    pub remote: RemoteProviderConfig,
    /// Local provider policies.
    #[serde(default)]
    pub local: LocalProviderConfig,
}

/// Remote provider configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteProviderConfig {
    /// Whether redacted secrets can be sent to remote providers.
    #[serde(default = "default_true")]
    pub allow_redacted: bool,
    /// Whether raw secrets can be sent to remote providers.
    #[serde(default = "default_false")]
    pub allow_raw_secrets: bool,
}

impl Default for RemoteProviderConfig {
    fn default() -> Self {
        Self {
            allow_redacted: default_true(),
            allow_raw_secrets: default_false(),
        }
    }
}

/// Local provider configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalProviderConfig {
    /// Whether sensitive context can be sent to local providers.
    #[serde(default = "default_true")]
    pub allow_sensitive_context: bool,
}

impl Default for LocalProviderConfig {
    fn default() -> Self {
        Self {
            allow_sensitive_context: default_true(),
        }
    }
}

/// Routing configuration based on request characteristics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingConfig {
    /// Policy for requests with high secret content.
    #[serde(default)]
    pub secret_heavy: RoutingPolicy,
    /// Policy for requests with large context.
    #[serde(default)]
    pub large_context: RoutingPolicy,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            secret_heavy: RoutingPolicy {
                action: PolicyAction::LocalOnly,
                risk_threshold: 0.7,
                context_size_threshold: 0,
            },
            large_context: RoutingPolicy {
                action: PolicyAction::Summarize,
                risk_threshold: 0.5,
                context_size_threshold: 10_000,
            },
        }
    }
}

/// A routing policy with thresholds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingPolicy {
    /// The action to take when this routing policy triggers.
    pub action: PolicyAction,
    /// Risk score threshold (0.0 to 1.0).
    #[serde(default)]
    pub risk_threshold: f64,
    /// Context size threshold in characters (for large_context).
    #[serde(default)]
    pub context_size_threshold: usize,
}

impl Default for RoutingPolicy {
    fn default() -> Self {
        Self {
            action: PolicyAction::Allow,
            risk_threshold: 0.0,
            context_size_threshold: 0,
        }
    }
}

/// A tool-specific policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolPolicy {
    /// The action to take for this tool.
    pub action: PolicyAction,
}

/// The action a policy prescribes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    /// Allow the request.
    Allow,
    /// Block the request.
    Block,
    /// Redact secrets before forwarding.
    Redact,
    /// Route to local provider only.
    LocalOnly,
    /// Summarize the context before forwarding.
    Summarize,
    /// Ask for user approval.
    AskApproval,
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

// ---------------------------------------------------------------------------
// Loader
// ---------------------------------------------------------------------------

impl PolicyYamlConfig {
    /// Loads the configuration from a YAML string.
    pub fn from_yaml(yaml: &str) -> Result<Self, PolicyConfigError> {
        serde_yaml::from_str(yaml).map_err(|e| PolicyConfigError::Parse(e.to_string()))
    }

    /// Loads the configuration from a file path.
    pub fn from_file(path: &str) -> Result<Self, PolicyConfigError> {
        let contents = std::fs::read_to_string(path)
            .map_err(|e| PolicyConfigError::Io(format!("failed to read {path}: {e}")))?;
        Self::from_yaml(&contents)
    }

    /// Returns the default configuration (used when no YAML file is provided).
    pub fn defaults() -> Self {
        Self::default()
    }

    /// Looks up the policy action for a specific tool name.
    pub fn tool_action(&self, tool_name: &str) -> Option<&PolicyAction> {
        self.policies.tools.get(tool_name).map(|tp| &tp.action)
    }
}

/// Configuration error type.
#[derive(Debug, thiserror::Error)]
pub enum PolicyConfigError {
    #[error("parse error: {0}")]
    Parse(String),
    #[error("io error: {0}")]
    Io(String),
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_YAML: &str = r#"
policies:
  secrets:
    default: redact
    private_keys: block
    env_files: redact
    database_urls: redact

  providers:
    remote:
      allow_redacted: true
      allow_raw_secrets: false
    local:
      allow_sensitive_context: true

  tools:
    delete_file:
      action: ask_approval
    read_env:
      action: redact
    deploy:
      action: ask_approval
    run_command:
      action: ask_approval

  routing:
    secret_heavy:
      action: local_only
      risk_threshold: 0.7
    large_context:
      action: summarize
      risk_threshold: 0.5
      context_size_threshold: 10000
"#;

    #[test]
    fn parses_yaml_config() {
        let config = PolicyYamlConfig::from_yaml(TEST_YAML).unwrap();
        assert_eq!(config.policies.secrets.default, PolicyAction::Redact);
        assert_eq!(config.policies.secrets.private_keys, PolicyAction::Block);
        assert_eq!(config.policies.secrets.env_files, PolicyAction::Redact);
        assert_eq!(config.policies.secrets.database_urls, PolicyAction::Redact);
    }

    #[test]
    fn parses_provider_config() {
        let config = PolicyYamlConfig::from_yaml(TEST_YAML).unwrap();
        assert!(config.policies.providers.remote.allow_redacted);
        assert!(!config.policies.providers.remote.allow_raw_secrets);
        assert!(config.policies.providers.local.allow_sensitive_context);
    }

    #[test]
    fn parses_tool_policies() {
        let config = PolicyYamlConfig::from_yaml(TEST_YAML).unwrap();
        assert_eq!(
            config.tool_action("delete_file"),
            Some(&PolicyAction::AskApproval)
        );
        assert_eq!(config.tool_action("read_env"), Some(&PolicyAction::Redact));
        assert_eq!(
            config.tool_action("deploy"),
            Some(&PolicyAction::AskApproval)
        );
        assert_eq!(
            config.tool_action("run_command"),
            Some(&PolicyAction::AskApproval)
        );
        assert_eq!(config.tool_action("unknown_tool"), None);
    }

    #[test]
    fn parses_routing_config() {
        let config = PolicyYamlConfig::from_yaml(TEST_YAML).unwrap();
        assert_eq!(
            config.policies.routing.secret_heavy.action,
            PolicyAction::LocalOnly
        );
        assert!((config.policies.routing.secret_heavy.risk_threshold - 0.7).abs() < 0.001);
        assert_eq!(
            config.policies.routing.large_context.action,
            PolicyAction::Summarize
        );
        assert_eq!(
            config.policies.routing.large_context.context_size_threshold,
            10000
        );
    }

    #[test]
    fn defaults_are_sensible() {
        let config = PolicyYamlConfig::defaults();
        assert_eq!(config.policies.secrets.default, PolicyAction::Redact);
        assert_eq!(config.policies.secrets.private_keys, PolicyAction::Block);
        assert!(config.policies.providers.remote.allow_redacted);
        assert!(!config.policies.providers.remote.allow_raw_secrets);
        assert!(config.policies.providers.local.allow_sensitive_context);
        assert_eq!(
            config.policies.routing.secret_heavy.action,
            PolicyAction::LocalOnly
        );
        assert_eq!(
            config.policies.routing.large_context.action,
            PolicyAction::Summarize
        );
    }

    #[test]
    fn empty_yaml_uses_defaults() {
        let config = PolicyYamlConfig::from_yaml("").unwrap();
        assert_eq!(config.policies.secrets.default, PolicyAction::Redact);
        assert_eq!(config.policies.secrets.private_keys, PolicyAction::Block);
    }

    #[test]
    fn invalid_yaml_returns_error() {
        let result = PolicyYamlConfig::from_yaml("policies:\n  secrets:\n    default: [invalid");
        assert!(result.is_err());
    }

    #[test]
    fn policy_action_serialization() {
        assert_eq!(
            serde_yaml::to_string(&PolicyAction::Allow).unwrap().trim(),
            "allow"
        );
        assert_eq!(
            serde_yaml::to_string(&PolicyAction::Block).unwrap().trim(),
            "block"
        );
        assert_eq!(
            serde_yaml::to_string(&PolicyAction::Redact).unwrap().trim(),
            "redact"
        );
        assert_eq!(
            serde_yaml::to_string(&PolicyAction::LocalOnly)
                .unwrap()
                .trim(),
            "local_only"
        );
        assert_eq!(
            serde_yaml::to_string(&PolicyAction::Summarize)
                .unwrap()
                .trim(),
            "summarize"
        );
        assert_eq!(
            serde_yaml::to_string(&PolicyAction::AskApproval)
                .unwrap()
                .trim(),
            "ask_approval"
        );
    }
}
