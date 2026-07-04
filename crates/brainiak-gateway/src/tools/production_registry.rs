//! Production tool registry — real tool definitions for the gateway.
//!
//! This module provides a `build_production_registry()` function that
//! creates a `ToolRegistry` pre-populated with real tool definitions
//! (read_file, grep_search, list_dir, apply_patch, run_command).

use serde_json::json;

use super::registry::{ToolCategory, ToolDefinition, ToolRegistry};

/// Builds a production `ToolRegistry` with real tool definitions.
///
/// Registers 16 tools:
/// - `read_file` (FileSystem, read-only)
/// - `grep_search` (Search, read-only)
/// - `list_dir` (FileSystem, read-only)
/// - `apply_patch` (CodeEdit, destructive, requires approval)
/// - `run_command` (Command, destructive, requires approval)
/// - `write_file` (CodeEdit, destructive, requires approval)
/// - `search_workspace` (Search, read-only)
/// - `find_symbol` (Search, read-only)
/// - `outline_module` (FileSystem, read-only)
/// - `run_health_checks` (Command, read-only)
/// - `preview_patch` (CodeEdit, read-only)
/// - `git_status` (Command, read-only)
/// - `git_commit` (CodeEdit, destructive, requires approval)
/// - `git_diff` (FileSystem, read-only)
/// - `run_tests` (Command, read-only)
/// - `list_files` (FileSystem, read-only)
pub fn build_production_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();

    registry.register(ToolDefinition {
        name: "read_file".to_string(),
        description: "Read the contents of a workspace file with optional offset and limit."
            .to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "Relative file path to read"
                },
                "offset": {
                    "type": "integer",
                    "description": "Starting line offset (default 0)"
                },
                "limit": {
                    "type": "integer",
                    "description": "Max lines to return (default 100)"
                }
            },
            "required": ["file_path"]
        }),
        category: ToolCategory::FileSystem,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "grep_search".to_string(),
        description: "Search for a pattern in a file using text matching".to_string(),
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
                },
                "show_hidden": {
                    "type": "boolean",
                    "description": "Whether to show hidden files (starting with .)",
                    "default": false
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
        description: "Apply a unified diff patch to a file via the staging-with-validation flow (requires approval)".to_string(),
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
        description: "Run a shell command via brainiak-terminal with mirror logging and timeout (requires approval, allowlist enforced)".to_string(),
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

    // ── Bridged MCP tools (delegated to brainiak-mcp) ────────────────

    registry.register(ToolDefinition {
        name: "write_file".to_string(),
        description: "Write content to a file in the workspace (requires approval)".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "Relative file path to write"
                },
                "content": {
                    "type": "string",
                    "description": "Content to write to the file"
                },
                "create_if_missing": {
                    "type": "boolean",
                    "description": "Create the file if it doesn't exist",
                    "default": true
                }
            },
            "required": ["file_path", "content"]
        }),
        category: ToolCategory::CodeEdit,
        requires_approval: true,
        destructive: true,
    });

    registry.register(ToolDefinition {
        name: "search_workspace".to_string(),
        description: "Search the workspace for files and symbols matching a query".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query to match against workspace files"
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of results to return",
                    "default": 20
                }
            },
            "required": ["query"]
        }),
        category: ToolCategory::Search,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "find_symbol".to_string(),
        description: "Find where a symbol (function, class, type) is defined in the workspace"
            .to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Name of the symbol to find"
                },
                "kind": {
                    "type": "string",
                    "description": "Kind of symbol (function, struct, class, etc.)",
                    "default": null
                }
            },
            "required": ["name"]
        }),
        category: ToolCategory::Search,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "outline_module".to_string(),
        description: "Extract structural skeleton of a source file for navigation".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "Relative file path to outline"
                },
                "max_depth": {
                    "type": "integer",
                    "description": "Maximum nesting depth to display",
                    "default": 2
                }
            },
            "required": ["file_path"]
        }),
        category: ToolCategory::FileSystem,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "run_health_checks".to_string(),
        description: "Run workspace health checks (build, test, lint)".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "task_id": {
                    "type": "string",
                    "description": "Optional task identifier"
                },
                "staging_id": {
                    "type": "string",
                    "description": "Optional staging identifier"
                },
                "cwd": {
                    "type": "string",
                    "description": "Working directory for health checks"
                }
            },
            "required": []
        }),
        category: ToolCategory::Command,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "preview_patch".to_string(),
        description: "Preview the result of applying a patch without modifying files".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "patch": {
                    "type": "string",
                    "description": "Unified diff patch content to preview"
                }
            },
            "required": ["patch"]
        }),
        category: ToolCategory::CodeEdit,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "git_status".to_string(),
        description: "Get the current git repository status".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Optional path to a git repository"
                }
            },
            "required": []
        }),
        category: ToolCategory::Command,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "git_commit".to_string(),
        description:
            "Stage files and create a git commit with the given message (requires approval)"
                .to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "message": {
                    "type": "string",
                    "description": "Commit message"
                },
                "files": {
                    "type": "array",
                    "items": {
                        "type": "string"
                    },
                    "description": "Specific files to stage (default: all changes)"
                }
            },
            "required": ["message"]
        }),
        category: ToolCategory::CodeEdit,
        requires_approval: true,
        destructive: true,
    });

    registry.register(ToolDefinition {
        name: "git_diff".to_string(),
        description: "Show unstaged changes in the working directory".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Specific path to diff (default: entire repo)"
                }
            },
            "required": []
        }),
        category: ToolCategory::FileSystem,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "run_tests".to_string(),
        description: "Run tests using the detected test framework (cargo test, vitest, etc.)".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "framework": {
                    "type": "string",
                    "description": "Test framework (\"cargo\", \"vitest\", \"biome\"; defaults to auto-detect)"
                },
                "filter": {
                    "type": "string",
                    "description": "Test name filter to run specific tests"
                }
            },
            "required": []
        }),
        category: ToolCategory::Command,
        requires_approval: false,
        destructive: false,
    });

    registry.register(ToolDefinition {
        name: "list_files".to_string(),
        description: "List files matching a glob pattern".to_string(),
        parameters_schema: json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern like \"**/*.rs\""
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of results",
                    "default": 100
                }
            },
            "required": ["pattern"]
        }),
        category: ToolCategory::FileSystem,
        requires_approval: false,
        destructive: false,
    });

    registry
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_tool_schema;

    #[test]
    fn test_production_registry_has_16_tools() {
        let registry = build_production_registry();
        assert_eq!(registry.len(), 16);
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
    fn test_gateway_exposes_16_tools() {
        let registry = build_production_registry();
        assert_eq!(registry.len(), 16);
    }

    #[test]
    fn test_production_registry_contains_git_commit() {
        let registry = build_production_registry();
        let tool = registry.get("git_commit").unwrap();
        assert_eq!(tool.category, ToolCategory::CodeEdit);
        assert!(tool.destructive);
        assert!(tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_git_diff() {
        let registry = build_production_registry();
        let tool = registry.get("git_diff").unwrap();
        assert_eq!(tool.category, ToolCategory::FileSystem);
        assert!(!tool.destructive);
        assert!(!tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_run_tests() {
        let registry = build_production_registry();
        let tool = registry.get("run_tests").unwrap();
        assert_eq!(tool.category, ToolCategory::Command);
        assert!(!tool.destructive);
        assert!(!tool.requires_approval);
    }

    #[test]
    fn test_production_registry_contains_list_files() {
        let registry = build_production_registry();
        let tool = registry.get("list_files").unwrap();
        assert_eq!(tool.category, ToolCategory::FileSystem);
        assert!(!tool.destructive);
        assert!(!tool.requires_approval);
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
        for name in &["apply_patch", "run_command", "write_file"] {
            let tool = registry.get(name).unwrap();
            assert!(tool.requires_approval, "{} should require approval", name);
            assert!(tool.destructive, "{} should be destructive", name);
        }
    }

    // ── Shared schema consistency ──────────────────────────────────────

    /// Verify that every tool in the gateway registry has a matching
    /// entry in the shared `brainiak-tool-schema` crate.
    #[test]
    fn gateway_tools_have_shared_schema_entries() {
        let registry = build_production_registry();
        for name in registry.list_all() {
            let shared = brainiak_tool_schema::find_tool(&name);
            assert!(
                shared.is_some(),
                "Gateway tool '{name}' is missing from brainiak-tool-schema::TOOL_DEFINITIONS"
            );
        }
    }
}
