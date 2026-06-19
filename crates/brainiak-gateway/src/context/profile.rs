//! Project profiles — per-project configuration loaded from `brainiak.profiles.yaml`.
//!
//! Each project profile defines:
//! - `root` — the project root path
//! - `stack` — the technology stack (e.g. nextjs, rust, tauri)
//! - `rules` — rule files to include (e.g. AGENTS.md)
//! - `skills` — which skills to include/exclude
//! - `tools` — the tool profile to use
//!
//! The `id` field is populated from the YAML map key during loading.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Sub-config types
// ---------------------------------------------------------------------------

/// Skill filter — controls which skills are selected for a project.
///
/// `include` patterns are matched first (if non-empty, only matching skills
/// are selected). `exclude` patterns then remove matching skills. Both
/// support `*` wildcards (e.g. `ckm-*`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillFilter {
    /// Skill name patterns to include. If empty, all skills are included.
    #[serde(default)]
    pub include: Vec<String>,
    /// Skill name patterns to exclude. Applied after include filtering.
    #[serde(default)]
    pub exclude: Vec<String>,
}

/// Tool configuration for a project.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolConfig {
    /// The tool profile name (e.g. "web-dev", "systems-dev").
    #[serde(default)]
    pub profile: String,
}

// ---------------------------------------------------------------------------
// Project profile
// ---------------------------------------------------------------------------

/// A project profile — per-project stack, rules, skills, and tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectProfile {
    /// The profile ID — populated from the YAML map key.
    #[serde(skip)]
    pub id: String,
    /// The project root path.
    pub root: String,
    /// The technology stack (e.g. nextjs, turborepo, convex).
    #[serde(default)]
    pub stack: Vec<String>,
    /// Rule files to include (e.g. AGENTS.md, copilot-instructions.md).
    #[serde(default)]
    pub rules: Vec<String>,
    /// Skill filter — which skills to include/exclude.
    #[serde(default)]
    pub skills: SkillFilter,
    /// Tool configuration.
    #[serde(default)]
    pub tools: ToolConfig,
}

// ---------------------------------------------------------------------------
// Profiles config
// ---------------------------------------------------------------------------

/// The root profiles configuration loaded from `brainiak.profiles.yaml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfilesConfig {
    /// Map of project ID → project profile.
    #[serde(default)]
    pub projects: HashMap<String, ProjectProfile>,
}

impl ProfilesConfig {
    /// Loads the configuration from a YAML string.
    ///
    /// The `id` field of each [`ProjectProfile`] is populated from the
    /// YAML map key.
    pub fn from_yaml(yaml: &str) -> Result<Self, ProfileError> {
        let mut config: ProfilesConfig =
            serde_yaml::from_str(yaml).map_err(|e| ProfileError::Parse(e.to_string()))?;
        // Populate the id field from the map key.
        for (id, profile) in &mut config.projects {
            profile.id = id.clone();
        }
        Ok(config)
    }

    /// Loads the configuration from a file path.
    pub fn from_file(path: &str) -> Result<Self, ProfileError> {
        let contents = std::fs::read_to_string(path)
            .map_err(|e| ProfileError::Io(format!("failed to read {path}: {e}")))?;
        Self::from_yaml(&contents)
    }

    /// Returns the profile for the given project ID.
    pub fn get_profile(&self, id: &str) -> Option<&ProjectProfile> {
        self.projects.get(id)
    }

    /// Returns a list of all project IDs.
    pub fn list_profiles(&self) -> Vec<String> {
        self.projects.keys().cloned().collect()
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Profile configuration error.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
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
projects:
  home_app:
    root: "C:/Users/mafsc/Documents/Projects/home_app"
    stack:
      - nextjs
      - turborepo
      - convex
    rules:
      - AGENTS.md
      - .github/copilot-instructions.md
    skills:
      include:
        - frontend-patterns
        - backend-patterns
      exclude:
        - ckm-*
    tools:
      profile: "web-dev"

  brainiak:
    root: "C:/Users/mafsc/Documents/Projects/Brainiak_Memory_System"
    stack:
      - rust
      - react
      - tauri
    rules:
      - AGENTS.md
    skills:
      include:
        - rust-patterns
      exclude:
        - pdf
    tools:
      profile: "systems-dev"
"#;

    #[test]
    fn parses_yaml_config() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        assert_eq!(config.projects.len(), 2);
        assert!(config.projects.contains_key("home_app"));
        assert!(config.projects.contains_key("brainiak"));
    }

    #[test]
    fn populates_id_from_key() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let home_app = config.get_profile("home_app").unwrap();
        assert_eq!(home_app.id, "home_app");
        let brainiak = config.get_profile("brainiak").unwrap();
        assert_eq!(brainiak.id, "brainiak");
    }

    #[test]
    fn parses_stack() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let home_app = config.get_profile("home_app").unwrap();
        assert_eq!(home_app.stack, vec!["nextjs", "turborepo", "convex"]);
    }

    #[test]
    fn parses_rules() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let home_app = config.get_profile("home_app").unwrap();
        assert_eq!(home_app.rules.len(), 2);
        assert!(home_app.rules.contains(&"AGENTS.md".to_string()));
    }

    #[test]
    fn parses_skill_filter() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let home_app = config.get_profile("home_app").unwrap();
        assert_eq!(
            home_app.skills.include,
            vec!["frontend-patterns", "backend-patterns"]
        );
        assert_eq!(home_app.skills.exclude, vec!["ckm-*"]);
    }

    #[test]
    fn parses_tool_config() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let home_app = config.get_profile("home_app").unwrap();
        assert_eq!(home_app.tools.profile, "web-dev");
    }

    #[test]
    fn returns_none_for_unknown_profile() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        assert!(config.get_profile("unknown").is_none());
    }

    #[test]
    fn lists_all_profiles() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let mut ids = config.list_profiles();
        ids.sort();
        assert_eq!(ids, vec!["brainiak", "home_app"]);
    }

    #[test]
    fn returns_error_for_invalid_yaml() {
        let result = ProfilesConfig::from_yaml("invalid: yaml: :");
        assert!(result.is_err());
    }

    #[test]
    fn handles_empty_config() {
        let config = ProfilesConfig::from_yaml("").unwrap();
        assert!(config.projects.is_empty());
    }

    #[test]
    fn handles_profile_with_defaults() {
        let yaml = r#"
projects:
  minimal:
    root: "/projects/minimal"
"#;
        let config = ProfilesConfig::from_yaml(yaml).unwrap();
        let profile = config.get_profile("minimal").unwrap();
        assert_eq!(profile.id, "minimal");
        assert_eq!(profile.root, "/projects/minimal");
        assert!(profile.stack.is_empty());
        assert!(profile.rules.is_empty());
        assert!(profile.skills.include.is_empty());
        assert!(profile.skills.exclude.is_empty());
        assert!(profile.tools.profile.is_empty());
    }

    #[test]
    fn loads_from_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("brainiak.profiles.yaml");
        std::fs::write(&path, TEST_YAML).unwrap();
        let config = ProfilesConfig::from_file(path.to_str().unwrap()).unwrap();
        assert_eq!(config.projects.len(), 2);
    }

    #[test]
    fn returns_error_for_missing_file() {
        let result = ProfilesConfig::from_file("/nonexistent/path/to/file.yaml");
        assert!(result.is_err());
    }

    #[test]
    fn round_trips_through_serialization() {
        let config = ProfilesConfig::from_yaml(TEST_YAML).unwrap();
        let yaml = serde_yaml::to_string(&config).unwrap();
        let reparsed = ProfilesConfig::from_yaml(&yaml).unwrap();
        assert_eq!(reparsed.projects.len(), 2);
        // id is serde(skip), so it won't be in the serialized form,
        // but from_yaml repopulates it.
        assert_eq!(reparsed.get_profile("home_app").unwrap().id, "home_app");
    }
}
