//! Shared tool schema definitions for the Brainiak Memory System.
//!
//! This crate provides a single source of truth for tool metadata used by
//! both the MCP server (`brainiak-mcp`) and the HTTP gateway
//! (`brainiak-gateway`).  Every tool that appears in either registry should
//! have a corresponding entry here.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

// ---------------------------------------------------------------------------
// ToolCategory
// ---------------------------------------------------------------------------

/// Category of a tool, used for grouping and policy enforcement.
///
/// This is a superset of the categories used by both the MCP and Gateway
/// registries so that every tool can be classified without loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    Filesystem,
    Search,
    Memory,
    Terminal,
    Git,
    Audit,
    Backup,
    Health,
    Graph,
    Knowledge,
    Context,
    Subagent,
    CodeEdit,
    Command,
}

// ---------------------------------------------------------------------------
// ToolSchema
// ---------------------------------------------------------------------------

/// Schema definition for a tool, shared between MCP and Gateway registries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSchema {
    pub name: &'static str,
    pub description: &'static str,
    pub category: ToolCategory,
    pub requires_approval: bool,
    pub destructive: bool,
    pub input_schema: serde_json::Value,
}

// ---------------------------------------------------------------------------
// Tool definitions
// ---------------------------------------------------------------------------

/// All shared tool schemas, referenced by both MCP and Gateway.
pub static TOOL_DEFINITIONS: LazyLock<Vec<ToolSchema>> = LazyLock::new(|| {
    vec![
        ToolSchema {
            name: "get_workspace_orientation",
            description: "Returns a high-level summary of the workspace: top files, entry points, exported symbols, import hubs, detected project_id (from CWD), and all available projects.",
            category: ToolCategory::Context,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":["workspace_id"]}),
        },
        ToolSchema {
            name: "search_workspace",
            description: "Searches for a text pattern across all indexed workspace files using BM25 ranking.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer","description":"Max results per kind (default 10)"}},"required":["workspace_id","query"]}),
        },
        ToolSchema {
            name: "find_symbol",
            description: "Finds where a symbol (function, class, type) is defined in the workspace.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"symbol":{"type":"string"}},"required":["workspace_id","symbol"]}),
        },
        ToolSchema {
            name: "find_file_by_intent",
            description: "Finds workspace files matching a natural-language description of the file's purpose.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"intent":{"type":"string"},"limit":{"type":"integer","description":"Max files to return (default 8)"}},"required":["workspace_id","intent"]}),
        },
        ToolSchema {
            name: "get_related_tests",
            description: "Returns test files related to a given source file or module name.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"target":{"type":"string"}},"required":["workspace_id","target"]}),
        },
        ToolSchema {
            name: "find_symbol_references",
            description: "Deterministic symbol navigation: finds definitions, references, and imports of a symbol using the indexed import graph and symbol table.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"symbol":{"type":"string"}},"required":["workspace_id","symbol"]}),
        },
        ToolSchema {
            name: "prepare_context_pack",
            description: "Prepares a ranked context pack for a coding task by extracting the most relevant snippets from the workspace index.",
            category: ToolCategory::Context,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"task":{"type":"string"}},"required":["workspace_id","task"]}),
        },
        ToolSchema {
            name: "search_workspace_memory",
            description: "Searches past decisions, summaries, and context episodes stored in workspace memory.",
            category: ToolCategory::Memory,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer","description":"Max episodes to return (default 20)"}},"required":["workspace_id","query"]}),
        },
        ToolSchema {
            name: "search_global_knowledge",
            description: "Searches the global cross-workspace knowledge base for patterns, conventions, and prior decisions.",
            category: ToolCategory::Knowledge,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer","description":"Max results (default 20)"}},"required":["query"]}),
        },
        ToolSchema {
            name: "record_memory_event",
            description: "Records an observation, decision, or event to workspace memory so future agents can retrieve it via search_workspace_memory.",
            category: ToolCategory::Memory,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string","description":"Auto-detected from CWD if omitted"},"project_id":{"type":"string","description":"Auto-detected from CWD if omitted"},"content":{"type":"string","description":"The content of the memory event to record"},"event_type":{"type":"string","description":"Tag for the event type"},"sensitivity":{"type":"string","description":"Sensitivity level: public, internal, or sensitive","enum":["public","internal","sensitive"]},"dedupe_key":{"type":"string","description":"Optional key to deduplicate events"}},"required":["content"]}),
        },
        ToolSchema {
            name: "consolidate_memory",
            description: "Consolidates raw memory events into searchable episodes and facts.",
            category: ToolCategory::Memory,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string","description":"Auto-detected from CWD if omitted"},"limit":{"type":"integer","description":"Max raw events to process (default 50)"},"dry_run":{"type":"boolean","description":"If true, compute counts without creating episodes/facts"}},"required":[]}),
        },
        ToolSchema {
            name: "search_event_memory",
            description: "(internal) Search the event memory table with optional event type and project filters.",
            category: ToolCategory::Memory,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"event_type":{"type":"string"},"project_id":{"type":"string"},"limit":{"type":"integer"}},"required":["workspace_id"]}),
        },
        ToolSchema {
            name: "upsert_memory_event",
            description: "(internal) Upsert a memory event using semantic similarity deduplication.",
            category: ToolCategory::Memory,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"content":{"type":"string"},"event_type":{"type":"string"},"sensitivity":{"type":"string"}},"required":["workspace_id","content"]}),
        },
        ToolSchema {
            name: "outline_module",
            description: "Extract structural skeleton of a source file for token-efficient navigation.",
            category: ToolCategory::Filesystem,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to outline"},"max_depth":{"type":"integer"}},"required":["workspace_id","file_path"]}),
        },
        ToolSchema {
            name: "replace_ast_node",
            description: "Replace an AST node in a source file by kind and name.",
            category: ToolCategory::CodeEdit,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to patch"},"node_kind":{"type":"string","description":"AST node kind (e.g. 'function', 'struct', 'class')"},"node_name":{"type":"string","description":"Name of the node to replace"},"replacement":{"type":"string","description":"New code to replace the node with"}},"required":["workspace_id","file_path","node_kind","node_name","replacement"]}),
        },
        ToolSchema {
            name: "insert_class_method",
            description: "Insert a method into a class or impl block at the specified position.",
            category: ToolCategory::CodeEdit,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to patch"},"class_name":{"type":"string","description":"Name of the class or impl to insert into"},"method_code":{"type":"string","description":"Method code to insert"},"position":{"type":"string","description":"'before_first', 'after_first', or 'end_of_class'"}},"required":["workspace_id","file_path","class_name","method_code","position"]}),
        },
        ToolSchema {
            name: "preview_patch",
            description: "Previews a diff/patch showing lines affected before applying it to the workspace.",
            category: ToolCategory::Filesystem,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"patch":{"type":"string","description":"Unified diff string to preview"}},"required":["workspace_id","patch"]}),
        },
        ToolSchema {
            name: "read_file",
            description: "Read the contents of a workspace file with optional offset and limit.",
            category: ToolCategory::Filesystem,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to read"},"offset":{"type":"integer","description":"Starting line offset (default 0)"},"limit":{"type":"integer","description":"Max lines to return (default 100)"}},"required":["workspace_id","file_path"]}),
        },
        ToolSchema {
            name: "write_file",
            description: "Write content to a workspace file. Protected paths require approval.",
            category: ToolCategory::CodeEdit,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to write"},"content":{"type":"string","description":"File content"},"create_if_missing":{"type":"boolean","description":"Create file if it doesn't exist (default true)"}},"required":["workspace_id","file_path","content"]}),
        },
        ToolSchema {
            name: "apply_patch",
            description: "Apply a unified diff patch to a specific file. Supports insertions and deletions.",
            category: ToolCategory::CodeEdit,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to patch"},"patch":{"type":"string","description":"Unified diff string to apply"},"health_token":{"type":"string","description":"Optional health token from a passing run_health_checks call"},"staging_id":{"type":"string","description":"Optional staging ID to promote from staging instead of direct apply"}},"required":["workspace_id","file_path","patch"]}),
        },
        ToolSchema {
            name: "run_health_checks",
            description: "Run language-specific health checks (cargo check, npm typecheck, etc.) in the workspace.",
            category: ToolCategory::Health,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"task_id":{"type":"string","description":"Identifier for the check run"},"cwd":{"type":"string","description":"Working directory for checks (default .)"},"staging_id":{"type":"string","description":"Staging ID from preview_patch to run checks in staging tree"}},"required":["workspace_id","task_id"]}),
        },
        ToolSchema {
            name: "parse_compiler_output",
            description: "Parse raw compiler, linter, or test output into structured JSON diagnostics.",
            category: ToolCategory::Filesystem,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"output":{"type":"string","description":"Raw compiler/linter output text"},"tool":{"type":"string","description":"Tool that produced the output: cargo_check, cargo_clippy, cargo_test, tsc, eslint, or unknown"}},"required":["workspace_id","output"]}),
        },
        ToolSchema {
            name: "terminal_run",
            description: "Run a command in the native shell with mirror logging and timeout support.",
            category: ToolCategory::Terminal,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"command":{"type":"string","description":"The command to execute"},"cwd":{"type":"string","description":"Working directory"},"timeout":{"type":"integer","description":"Timeout in seconds (0 = no timeout)","default":0},"background":{"type":"boolean","description":"Run in background","default":false}},"required":["command"]}),
        },
        ToolSchema {
            name: "terminal_output",
            description: "Get output from a terminal session with filtering support.",
            category: ToolCategory::Terminal,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"session_id":{"type":"string","description":"Session ID"},"lines":{"type":"integer","description":"Number of lines (0 = all)","default":100},"filter":{"type":"string","description":"Text filter (grep)"},"stream":{"type":"string","description":"Stream filter (stdout, stderr, all)","default":"all"}},"required":["session_id"]}),
        },
        ToolSchema {
            name: "terminal_list",
            description: "List all terminal sessions.",
            category: ToolCategory::Terminal,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"running_only":{"type":"boolean","description":"Show only running sessions","default":false}}}),
        },
        ToolSchema {
            name: "terminal_stop",
            description: "Stop a terminal session.",
            category: ToolCategory::Terminal,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"session_id":{"type":"string","description":"Session ID"},"signal":{"type":"string","description":"Signal (SIGTERM, SIGKILL)","default":"SIGTERM"}},"required":["session_id"]}),
        },
        ToolSchema {
            name: "run_doctor",
            description: "(internal) Run health checks on the Brainiak MCP server and its dependencies.",
            category: ToolCategory::Audit,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":[]}),
        },
        ToolSchema {
            name: "search_audit_log",
            description: "(internal) Search the workspace audit log.",
            category: ToolCategory::Audit,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer"}},"required":[]}),
        },
        ToolSchema {
            name: "list_subagents",
            description: "Lists all configured subagent profiles for the workspace, including their provider kind and capabilities.",
            category: ToolCategory::Subagent,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string","description":"Workspace identifier"}},"required":["workspace_id"]}),
        },
        ToolSchema {
            name: "configure_subagent",
            description: "(internal) Save or update a subagent profile for the workspace.",
            category: ToolCategory::Subagent,
            requires_approval: true,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"profile_id":{"type":"string"},"provider_kind":{"type":"string"},"profile":{"type":"string"}},"required":["workspace_id","profile_id"]}),
        },
        ToolSchema {
            name: "run_backup",
            description: "(internal) Create an encrypted workspace backup.",
            category: ToolCategory::Backup,
            requires_approval: true,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":["workspace_id"]}),
        },
        ToolSchema {
            name: "list_backups",
            description: "(internal) List encrypted backup files for the workspace from the local backup store.",
            category: ToolCategory::Backup,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":["workspace_id"]}),
        },
        ToolSchema {
            name: "git_status",
            description: "Get the current git repository status.",
            category: ToolCategory::Git,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"repo_path":{"type":"string"}},"required":[]}),
        },
        ToolSchema {
            name: "search_conversations",
            description: "(internal) Search conversation messages for a workspace.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer"}},"required":["workspace_id","query"]}),
        },
        ToolSchema {
            name: "grep_search",
            description: "Search for a pattern in a file using text matching.",
            category: ToolCategory::Search,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"pattern":{"type":"string","description":"The text pattern to search for"},"path":{"type":"string","description":"Relative path to the file to search in"}},"required":["pattern","path"]}),
        },
        ToolSchema {
            name: "list_dir",
            description: "List the contents of a directory within the workspace.",
            category: ToolCategory::Filesystem,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"path":{"type":"string","description":"Relative path to the directory within the workspace"},"show_hidden":{"type":"boolean","description":"Whether to show hidden files (starting with .)","default":false}},"required":["path"]}),
        },
        ToolSchema {
            name: "run_command",
            description: "Run a shell command via brainiak-terminal with mirror logging and timeout (requires approval, allowlist enforced).",
            category: ToolCategory::Command,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"command":{"type":"string","description":"The shell command to execute"}},"required":["command"]}),
        },
        ToolSchema {
            name: "git_commit",
            description: "Stage files and create a git commit with the given message (requires approval).",
            category: ToolCategory::Git,
            requires_approval: true,
            destructive: true,
            input_schema: serde_json::json!({"type":"object","properties":{"message":{"type":"string","description":"Commit message"},"files":{"type":"array","items":{"type":"string"},"description":"Specific files to stage (default: all changes)"}},"required":["message"]}),
        },
        ToolSchema {
            name: "git_diff",
            description: "Show unstaged changes in the working directory.",
            category: ToolCategory::Git,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"path":{"type":"string","description":"Specific path to diff (default: entire repo)"}},"required":[]}),
        },
        ToolSchema {
            name: "run_tests",
            description: "Run tests using the detected test framework (cargo test, vitest, etc.).",
            category: ToolCategory::Health,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"framework":{"type":"string","description":"Test framework (\"cargo\", \"vitest\", \"biome\"; defaults to auto-detect)"},"filter":{"type":"string","description":"Test name filter to run specific tests"}},"required":[]}),
        },
        ToolSchema {
            name: "list_files",
            description: "List files matching a glob pattern.",
            category: ToolCategory::Filesystem,
            requires_approval: false,
            destructive: false,
            input_schema: serde_json::json!({"type":"object","properties":{"pattern":{"type":"string","description":"Glob pattern like \"**/*.rs\""},"limit":{"type":"integer","description":"Maximum number of results","default":100}},"required":["pattern"]}),
        },
    ]
});

// ---------------------------------------------------------------------------
// Helper: lookup a tool by name
// ---------------------------------------------------------------------------

/// Look up a `ToolSchema` by name. Returns `None` if not found.
pub fn find_tool(name: &str) -> Option<&'static ToolSchema> {
    TOOL_DEFINITIONS.iter().find(|t| t.name == name)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tool_definitions_not_empty() {
        assert!(
            !TOOL_DEFINITIONS.is_empty(),
            "TOOL_DEFINITIONS should not be empty"
        );
    }

    #[test]
    fn test_tool_names_unique() {
        let mut names: Vec<&str> = TOOL_DEFINITIONS.iter().map(|t| t.name).collect();
        names.sort();
        let mut duplicates = Vec::new();
        for pair in names.windows(2) {
            if pair[0] == pair[1] {
                duplicates.push(pair[0]);
            }
        }
        assert!(
            duplicates.is_empty(),
            "Duplicate tool names found: {:?}",
            duplicates
        );
    }

    #[test]
    fn test_tool_schemas_valid() {
        for tool in TOOL_DEFINITIONS.iter() {
            assert!(!tool.name.is_empty(), "Tool name should not be empty");
            assert!(
                !tool.description.is_empty(),
                "Tool description should not be empty for {}",
                tool.name
            );
            assert!(
                tool.input_schema.is_object(),
                "Input schema should be a JSON object for {}",
                tool.name
            );
        }
    }

    #[test]
    fn test_find_tool_returns_some_for_known_tools() {
        assert!(find_tool("read_file").is_some());
        assert!(find_tool("search_workspace").is_some());
        assert!(find_tool("apply_patch").is_some());
        assert!(find_tool("terminal_run").is_some());
    }

    #[test]
    fn test_find_tool_returns_none_for_unknown() {
        assert!(find_tool("nonexistent_tool_xyz").is_none());
    }

    #[test]
    fn test_all_tools_have_required_properties_in_schema() {
        for tool in TOOL_DEFINITIONS.iter() {
            let schema = &tool.input_schema;
            assert_eq!(
                schema["type"], "object",
                "tool {} schema must have type=object",
                tool.name
            );
            assert!(
                schema.get("properties").is_some(),
                "tool {} schema must have properties",
                tool.name
            );
        }
    }
}
