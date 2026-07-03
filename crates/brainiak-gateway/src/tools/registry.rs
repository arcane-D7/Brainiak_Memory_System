//! Tool registry — defines available tools, categories, and profile-based access control.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::hash::Hash;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors returned by the tool registry.
#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("tool '{0}' not found")]
    ToolNotFound(String),
    #[error("tool '{0}' is not allowed for profile '{1}'")]
    ToolNotAllowed(String, String),
}

// ---------------------------------------------------------------------------
// ToolCategory
// ---------------------------------------------------------------------------

/// Categories of tools available in the gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    FileSystem,
    Search,
    CodeEdit,
    Command,
    Web,
    Git,
    Test,
    Memory,
    Network,
}

// ---------------------------------------------------------------------------
// ToolDefinition
// ---------------------------------------------------------------------------

/// Definition of a single tool available in the gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// Unique tool name (e.g. "read_file").
    pub name: String,
    /// Human-readable description of what the tool does.
    pub description: String,
    /// JSON Schema describing the tool's arguments.
    pub parameters_schema: Value,
    /// Category this tool belongs to.
    pub category: ToolCategory,
    /// Whether this tool requires explicit user approval before execution.
    pub requires_approval: bool,
    /// Whether this tool performs destructive operations.
    pub destructive: bool,
}

// ---------------------------------------------------------------------------
// ToolProfile
// ---------------------------------------------------------------------------

/// Predefined tool profiles that restrict which tools an agent can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ToolProfile {
    Readonly,
    Coder,
    Troubleshooter,
    WebDebug,
}

impl ToolProfile {
    /// Returns the list of tool names allowed for this profile.
    pub fn allowed_tools(&self) -> Vec<&'static str> {
        match self {
            Self::Readonly => vec![
                "read_file",
                "grep_search",
                "list_dir",
                "search_workspace",
                "find_symbol",
                "outline_module",
                "git_status",
                "git_diff",
                "list_files",
            ],
            Self::Coder => vec![
                "read_file",
                "grep_search",
                "apply_patch",
                "write_file",
                "preview_patch",
                "run_health_checks",
                "outline_module",
                "find_symbol",
                "search_workspace",
                "git_commit",
                "git_diff",
                "run_tests",
                "list_files",
            ],
            Self::Troubleshooter => vec![
                "read_file",
                "run_command",
                "git_status",
                "run_health_checks",
                "search_workspace",
                "find_symbol",
                "git_diff",
                "run_tests",
            ],
            Self::WebDebug => vec!["read_file", "grep_search", "list_dir", "list_files"],
        }
    }

    /// Returns a human-readable label for this profile.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Readonly => "Read-Only",
            Self::Coder => "Coder",
            Self::Troubleshooter => "Troubleshooter",
            Self::WebDebug => "Web Debug",
        }
    }
}

// ---------------------------------------------------------------------------
// ToolRegistry
// ---------------------------------------------------------------------------

/// Registry of available tools with profile-based access control.
#[derive(Debug, Clone, Default)]
pub struct ToolRegistry {
    tools: HashMap<String, ToolDefinition>,
}

impl ToolRegistry {
    /// Creates a new empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a tool definition.
    pub fn register(&mut self, definition: ToolDefinition) {
        self.tools.insert(definition.name.clone(), definition);
    }

    /// Retrieves a tool definition by name.
    pub fn get(&self, name: &str) -> Result<&ToolDefinition, RegistryError> {
        self.tools
            .get(name)
            .ok_or_else(|| RegistryError::ToolNotFound(name.to_string()))
    }

    /// Lists all tool names allowed for the given profile.
    pub fn list_for_profile(&self, profile: ToolProfile) -> Vec<String> {
        profile
            .allowed_tools()
            .into_iter()
            .filter(|name| self.tools.contains_key(*name))
            .map(|name| name.to_string())
            .collect()
    }

    /// Returns the JSON schemas for all tools allowed for the given profile.
    /// Returns references to avoid cloning data.
    pub fn schemas_for_profile(&self, profile: ToolProfile) -> Vec<(&str, &Value)> {
        profile
            .allowed_tools()
            .into_iter()
            .filter_map(|name| {
                self.tools
                    .get(name)
                    .map(|def| (name as &str, &def.parameters_schema))
            })
            .collect()
    }

    /// Returns all registered tool names.
    pub fn list_all(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    /// Returns the total number of registered tools.
    pub fn len(&self) -> usize {
        self.tools.len()
    }

    /// Returns true if no tools are registered.
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_tool(name: &str, category: ToolCategory) -> ToolDefinition {
        ToolDefinition {
            name: name.to_string(),
            description: format!("Test tool: {name}"),
            parameters_schema: Value::Object(serde_json::Map::new()),
            category,
            requires_approval: false,
            destructive: false,
        }
    }

    #[test]
    fn test_tool_category_serialization() {
        assert_eq!(
            serde_json::to_string(&ToolCategory::FileSystem).unwrap(),
            "\"file_system\""
        );
        assert_eq!(
            serde_json::to_string(&ToolCategory::Network).unwrap(),
            "\"network\""
        );
    }

    #[test]
    fn test_tool_profile_allowed_tools() {
        let readonly: Vec<String> = ToolProfile::Readonly
            .allowed_tools()
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(
            readonly,
            vec![
                "read_file",
                "grep_search",
                "list_dir",
                "search_workspace",
                "find_symbol",
                "outline_module",
                "git_status",
                "git_diff",
                "list_files",
            ]
        );

        let coder: Vec<String> = ToolProfile::Coder
            .allowed_tools()
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(
            coder,
            vec![
                "read_file",
                "grep_search",
                "apply_patch",
                "write_file",
                "preview_patch",
                "run_health_checks",
                "outline_module",
                "find_symbol",
                "search_workspace",
                "git_commit",
                "git_diff",
                "run_tests",
                "list_files",
            ]
        );

        let troubleshooter: Vec<String> = ToolProfile::Troubleshooter
            .allowed_tools()
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(
            troubleshooter,
            vec![
                "read_file",
                "run_command",
                "git_status",
                "run_health_checks",
                "search_workspace",
                "find_symbol",
                "git_diff",
                "run_tests",
            ]
        );

        let webdebug: Vec<String> = ToolProfile::WebDebug
            .allowed_tools()
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(
            webdebug,
            vec!["read_file", "grep_search", "list_dir", "list_files"]
        );
    }

    #[test]
    fn test_tool_profile_label() {
        assert_eq!(ToolProfile::Readonly.label(), "Read-Only");
        assert_eq!(ToolProfile::Coder.label(), "Coder");
        assert_eq!(ToolProfile::Troubleshooter.label(), "Troubleshooter");
        assert_eq!(ToolProfile::WebDebug.label(), "Web Debug");
    }

    #[test]
    fn test_registry_register_and_get() {
        let mut registry = ToolRegistry::new();
        let tool = make_test_tool("read_file", ToolCategory::FileSystem);
        registry.register(tool);

        let retrieved = registry.get("read_file").unwrap();
        assert_eq!(retrieved.name, "read_file");

        assert!(registry.get("nonexistent").is_err());
    }

    #[test]
    fn test_registry_list_for_profile() {
        let mut registry = ToolRegistry::new();
        registry.register(make_test_tool("read_file", ToolCategory::FileSystem));
        registry.register(make_test_tool("grep_search", ToolCategory::Search));
        registry.register(make_test_tool("apply_patch", ToolCategory::CodeEdit));
        registry.register(make_test_tool("browser_open", ToolCategory::Web));
        registry.register(make_test_tool("search_workspace", ToolCategory::Search));
        registry.register(make_test_tool("find_symbol", ToolCategory::Search));
        registry.register(make_test_tool("outline_module", ToolCategory::FileSystem));
        registry.register(make_test_tool("git_status", ToolCategory::Command));
        registry.register(make_test_tool("write_file", ToolCategory::CodeEdit));
        registry.register(make_test_tool("preview_patch", ToolCategory::CodeEdit));
        registry.register(make_test_tool("run_health_checks", ToolCategory::Command));

        let readonly_tools = registry.list_for_profile(ToolProfile::Readonly);
        assert_eq!(
            readonly_tools,
            vec![
                "read_file",
                "grep_search",
                "search_workspace",
                "find_symbol",
                "outline_module",
                "git_status"
            ]
        );

        let coder_tools = registry.list_for_profile(ToolProfile::Coder);
        assert_eq!(
            coder_tools,
            vec![
                "read_file",
                "grep_search",
                "apply_patch",
                "write_file",
                "preview_patch",
                "run_health_checks",
                "outline_module",
                "find_symbol",
                "search_workspace"
            ]
        );

        let webdebug_tools = registry.list_for_profile(ToolProfile::WebDebug);
        assert_eq!(webdebug_tools, vec!["read_file", "grep_search"]);
    }

    #[test]
    fn test_registry_schemas_for_profile() {
        let mut registry = ToolRegistry::new();
        let mut schema = serde_json::Map::new();
        schema.insert("type".to_string(), Value::String("object".to_string()));
        let tool = ToolDefinition {
            name: "read_file".to_string(),
            description: "Read a file".to_string(),
            parameters_schema: Value::Object(schema),
            category: ToolCategory::FileSystem,
            requires_approval: false,
            destructive: false,
        };
        registry.register(tool);

        let schemas = registry.schemas_for_profile(ToolProfile::Readonly);
        assert_eq!(schemas.len(), 1);
        assert_eq!(schemas[0].0, "read_file");
    }

    #[test]
    fn test_registry_len_and_is_empty() {
        let mut registry = ToolRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);

        registry.register(make_test_tool("test", ToolCategory::Memory));
        assert!(!registry.is_empty());
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn test_registry_list_all() {
        let mut registry = ToolRegistry::new();
        registry.register(make_test_tool("alpha", ToolCategory::Network));
        registry.register(make_test_tool("beta", ToolCategory::Memory));

        let all = registry.list_all();
        assert_eq!(all.len(), 2);
        assert!(all.contains(&"alpha".to_string()));
        assert!(all.contains(&"beta".to_string()));
    }

    #[test]
    fn test_registry_error_message() {
        let registry = ToolRegistry::new();
        let err = registry.get("missing").unwrap_err();
        assert_eq!(err.to_string(), "tool 'missing' not found");
    }
}
