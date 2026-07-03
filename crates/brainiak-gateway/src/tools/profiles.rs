//! Tool profile configuration — YAML-loadable profile definitions.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors returned by the profile manager.
#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("profile '{0}' not found")]
    NotFound(String),
    #[error("failed to load profile config: {0}")]
    IoError(#[from] std::io::Error),
    #[error("failed to parse profile YAML: {0}")]
    ParseError(#[from] serde_yaml::Error),
}

// ---------------------------------------------------------------------------
// ToolProfileConfig
// ---------------------------------------------------------------------------

/// A YAML-loadable mapping of profile names to their allowed tool lists.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolProfileConfig {
    /// Map of profile name to list of allowed tool names.
    #[serde(default)]
    pub profiles: HashMap<String, Vec<String>>,
}

impl ToolProfileConfig {
    /// Creates a new empty profile config.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a profile with its allowed tools.
    pub fn with_profile(mut self, name: impl Into<String>, tools: Vec<String>) -> Self {
        self.profiles.insert(name.into(), tools);
        self
    }

    /// Loads a profile config from a YAML file path.
    pub fn load_from_file(path: &Path) -> Result<Self, ProfileError> {
        let contents = fs::read_to_string(path)?;
        let config: ToolProfileConfig = serde_yaml::from_str(&contents)?;
        Ok(config)
    }

    /// Returns the tools allowed for a given profile name.
    pub fn get_tools(&self, profile_name: &str) -> Option<&Vec<String>> {
        self.profiles.get(profile_name)
    }

    /// Returns all profile names.
    pub fn profile_names(&self) -> Vec<String> {
        self.profiles.keys().cloned().collect()
    }

    /// Returns true if the config has no profiles.
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }
}

// ---------------------------------------------------------------------------
// ProfileManager
// ---------------------------------------------------------------------------

/// Manages tool profiles loaded from configuration.
#[derive(Debug, Clone, Default)]
pub struct ProfileManager {
    config: ToolProfileConfig,
}

impl ProfileManager {
    /// Creates a new profile manager with an empty config.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a profile manager from a config.
    pub fn from_config(config: ToolProfileConfig) -> Self {
        Self { config }
    }

    /// Loads profiles from a YAML file.
    pub fn load_from_file(path: &Path) -> Result<Self, ProfileError> {
        let config = ToolProfileConfig::load_from_file(path)?;
        Ok(Self::from_config(config))
    }

    /// Sets the profile config.
    pub fn set_config(&mut self, config: ToolProfileConfig) {
        self.config = config;
    }

    /// Gets the list of allowed tools for a profile by name.
    ///
    /// Checks the YAML config first. Falls back to hardcoded defaults
    /// when the profile is not configured in YAML.
    pub fn get_profile(&self, name: &str) -> Option<Vec<String>> {
        // Check YAML config first
        if let Some(tools) = self.config.get_tools(name) {
            return Some(tools.clone());
        }
        // Fall back to hardcoded defaults
        Self::default_profile_tools(name)
    }

    /// Default tool sets for each profile (used when no YAML config is loaded).
    fn default_profile_tools(name: &str) -> Option<Vec<String>> {
        let tools = match name {
            "readonly" => vec![
                "read_file",
                "grep_search",
                "list_dir",
                "search_workspace",
                "find_symbol",
                "outline_module",
                "git_status",
            ],
            "coder" => vec![
                "read_file",
                "grep_search",
                "apply_patch",
                "write_file",
                "preview_patch",
                "run_health_checks",
                "outline_module",
                "find_symbol",
                "search_workspace",
            ],
            "troubleshooter" => vec![
                "read_file",
                "run_command",
                "git_status",
                "run_health_checks",
                "search_workspace",
                "find_symbol",
            ],
            _ => return None,
        };
        Some(tools.into_iter().map(|s| s.to_string()).collect())
    }

    /// Lists all registered profile names.
    pub fn list_profiles(&self) -> Vec<String> {
        self.config.profile_names()
    }

    /// Returns true if no profiles are registered.
    pub fn is_empty(&self) -> bool {
        self.config.is_empty()
    }

    /// Returns the total number of profiles.
    pub fn len(&self) -> usize {
        self.config.profiles.len()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_config_new() {
        let config = ToolProfileConfig::new();
        assert!(config.is_empty());
        assert_eq!(config.profile_names().len(), 0);
    }

    #[test]
    fn test_profile_config_with_profile() {
        let config = ToolProfileConfig::new().with_profile(
            "readonly",
            vec!["read_file".to_string(), "grep_search".to_string()],
        );

        assert!(!config.is_empty());
        assert_eq!(config.profile_names().len(), 1);

        let tools = config.get_tools("readonly").unwrap();
        assert_eq!(tools.len(), 2);
    }

    #[test]
    fn test_profile_config_yaml_roundtrip() {
        let yaml = r#"
profiles:
  readonly:
    - read_file
    - grep_search
  coder:
    - read_file
    - apply_patch
"#;
        let config: ToolProfileConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.profile_names().len(), 2);
        assert_eq!(config.get_tools("readonly").unwrap().len(), 2);
        assert_eq!(config.get_tools("coder").unwrap().len(), 2);

        let serialized = serde_yaml::to_string(&config).unwrap();
        let deserialized: ToolProfileConfig = serde_yaml::from_str(&serialized).unwrap();
        assert_eq!(deserialized.profile_names().len(), 2);
    }

    #[test]
    fn test_profile_config_get_nonexistent() {
        let config = ToolProfileConfig::new();
        assert!(config.get_tools("missing").is_none());
    }

    #[test]
    fn test_profile_manager_new() {
        let manager = ProfileManager::new();
        assert!(manager.is_empty());
        assert_eq!(manager.len(), 0);
    }

    #[test]
    fn test_profile_manager_from_config() {
        let config = ToolProfileConfig::new().with_profile(
            "coder",
            vec!["read_file".to_string(), "apply_patch".to_string()],
        );
        let manager = ProfileManager::from_config(config);

        assert!(!manager.is_empty());
        assert_eq!(manager.len(), 1);
        assert_eq!(manager.list_profiles(), vec!["coder"]);
    }

    #[test]
    fn test_profile_manager_get_profile() {
        let config =
            ToolProfileConfig::new().with_profile("readonly", vec!["read_file".to_string()]);
        let manager = ProfileManager::from_config(config);

        let tools = manager.get_profile("readonly").unwrap();
        assert_eq!(tools, vec!["read_file"]);
    }

    #[test]
    fn test_profile_manager_get_nonexistent() {
        let manager = ProfileManager::new();
        let tools = manager.get_profile("missing");
        assert!(tools.is_none());
    }

    #[test]
    fn test_default_profiles_work_without_yaml() {
        let manager = ProfileManager::new();
        let readonly = manager.get_profile("readonly").unwrap();
        assert!(readonly.contains(&"read_file".to_string()));
        assert!(readonly.contains(&"search_workspace".to_string()));

        let coder = manager.get_profile("coder").unwrap();
        assert!(coder.contains(&"apply_patch".to_string()));
        assert!(coder.contains(&"write_file".to_string()));
    }

    #[test]
    fn test_custom_yaml_filters_tools() {
        let config = ToolProfileConfig::new()
            .with_profile("custom", vec!["read_file".into(), "grep_search".into()]);
        let manager = ProfileManager::from_config(config);

        let custom = manager.get_profile("custom").unwrap();
        assert_eq!(custom.len(), 2);
        assert!(custom.contains(&"read_file".to_string()));
        assert!(custom.contains(&"grep_search".to_string()));
        assert!(!custom.contains(&"run_command".to_string()));
    }

    #[test]
    fn test_yaml_overrides_default() {
        let config = ToolProfileConfig::new().with_profile("readonly", vec!["read_file".into()]); // Only read_file
        let manager = ProfileManager::from_config(config);

        let readonly = manager.get_profile("readonly").unwrap();
        assert_eq!(readonly.len(), 1); // YAML overrides default
    }

    #[test]
    fn test_profile_manager_list_profiles() {
        let config = ToolProfileConfig::new()
            .with_profile("a", vec![])
            .with_profile("b", vec![])
            .with_profile("c", vec![]);
        let manager = ProfileManager::from_config(config);

        let profiles = manager.list_profiles();
        assert_eq!(profiles.len(), 3);
        assert!(profiles.contains(&"a".to_string()));
        assert!(profiles.contains(&"b".to_string()));
        assert!(profiles.contains(&"c".to_string()));
    }

    #[test]
    fn test_profile_manager_set_config() {
        let mut manager = ProfileManager::new();
        assert!(manager.is_empty());

        let config = ToolProfileConfig::new().with_profile("test", vec!["run_test".to_string()]);
        manager.set_config(config);

        assert_eq!(manager.len(), 1);
        assert_eq!(manager.get_profile("test").unwrap(), vec!["run_test"]);
    }
}
