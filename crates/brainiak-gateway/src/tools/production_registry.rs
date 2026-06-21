//! Production tool registry — real tool definitions for the gateway.
//!
//! This module provides a `build_production_registry()` function that
//! creates a `ToolRegistry` pre-populated with real tool definitions
//! (read_file, grep_search, list_dir, apply_patch, run_command).

use serde_json::json;

use super::registry::{ToolCategory, ToolDefinition, ToolRegistry};

/// Builds a production `ToolRegistry` with real tool definitions.
///
/// Registers 5 tools:
/// - `read_file` (FileSystem, read-only)
/// - `grep_search` (Search, read-only)
/// - `list_dir` (FileSystem, read-only)
/// - `apply_patch` (CodeEdit, destructive, requires approval)
/// - `run_command` (Command, destructive, requires approval)
pub fn build_production_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();

    registry.register(ToolDefinition {
        name: "read_file".to_string(),
        description: "Read the content of a file within the workspace".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Relative path to the file within the workspace"
                }
            },
            "required": ["path"]
        }),
        category: ToolCategory::FileSystem,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "grep_search".to_string(),
        description: "Search for a pattern in files using text matching".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "The text pattern to search for"
                },
                "path": {
                    "type": "string",
                    "description": "Relative path to the file to search in"
                }
            },
            "required": ["pattern", "path"]
        }),
        category: ToolCategory::Search,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "list_dir".to_string(),
        description: "List the contents of a directory within the workspace".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Relative path to the directory within the workspace"
                }
            },
            "required": ["path"]
        }),
        category: ToolCategory::FileSystem,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "apply_patch".to_string(),
        description: "Apply a unified diff patch to a file (requires approval)".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Relative path to the file to patch"
                },
                "patch": {
                    "type": "string",
                    "description": "The unified diff patch content to apply"
                }
            },
            "required": ["path", "patch"]
        }),
        category: ToolCategory::CodeEdit,
        requires_approval: true,
        destructive: true,
    });

    registry.register(ToolDefinition {
        name: "run_command".to_string(),
        description: "Run a shell command within the workspace (requires approval)".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The shell command to execute"
                }
            },
            "required": ["command"]
        }),
        category: ToolCategory::Command,
        requires_approval: true,
        destructive: true,
    });

    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_production_registry_has_5_tools() {
        let registry = build_production_registry();
        assert_eq!(registry.len(), 5);
    }

    #[test]
    fn test_production_registry_contains_read_file() {
        let registry = build_production_registry();
        let tool = registry.get("read_file").unwrap();
        assert_eq!(tool.category, ToolCategory::FileSystem);
        assert!(!tool.destructive);
        assert!(!tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_grep_search() {
        let registry = build_production_registry();
        let tool = registry.get("grep_search").unwrap();
        assert_eq!(tool.category, ToolCategory::Search);
        assert!(!tool.destructive);
        assert!(!tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_list_dir() {
        let registry = build_production_registry();
        let tool = registry.get("list_dir").unwrap();
        assert_eq!(tool.category, ToolCategory::FileSystem);
        assert!(!tool.destructive);
        assert!(!tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_apply_patch() {
        let registry = build_production_registry();
        let tool = registry.get("apply_patch").unwrap();
        assert_eq!(tool.category, ToolCategory::CodeEdit);
        assert!(tool.destructive);
        assert!(tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_run_command() {
        let registry = build_production_registry();
        let tool = registry.get("run_command").unwrap();
        assert_eq!(tool.category, ToolCategory::Command);
        assert!(tool.destructive);
        assert!(tool.requires_approval);
    }

    #[test]
    fn test_production_registry_schemas_have_required_fields() {
        let registry = build_production_registry();
        for name in registry.list_all() {
            let tool = registry.get(&name).unwrap();
            let schema = &tool.parameters_schema;
            assert_eq!(
                schema["type"], "object",
                "tool {} schema must have type=object",
                name
            );
            assert!(
                schema.get("properties").is_some(),
                "tool {} schema must have properties",
                name
            );
            assert!(
                schema.get("required").is_some(),
                "tool {} schema must have required",
                name
            );
        }
    }

    #[test]
    fn test_production_registry_read_only_tools_dont_require_approval() {
        let registry = build_production_registry();
        for name in &["read_file", "grep_search", "list_dir"] {
            let tool = registry.get(name).unwrap();
            assert!(
                !tool.requires_approval,
                "{} should not require approval",
                name
            );
            assert!(!tool.destructive, "{} should not be destructive", name);
        }
    }

    #[test]
    fn test_production_registry_destructive_tools_require_approval() {
        let registry = build_production_registry();
        for name in &["apply_patch", "run_command"] {
            let tool = registry.get(name).unwrap();
            assert!(tool.requires_approval, "{} should require approval", name);
            assert!(tool.destructive, "{} should be destructive", name);
        }
    }
}
