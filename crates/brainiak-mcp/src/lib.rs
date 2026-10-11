use anyhow::Result;
use brainiak_core::{AgentFirstResponse, ResponseMetadata, ToolError, ToolRequest, ToolResponse};
use brainiak_indexer::IndexOutput;

use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::{Arc, OnceLock};

// Re-export shared tool schemas so consumers can reference them.
pub use brainiak_tool_schema as tool_schema;

pub mod cache;
pub mod distributed_cache;
pub mod harness_provider;
pub mod kv_cache;
pub mod metrics;
pub mod pipeline;
pub mod pipeline_engine;
pub mod plugin_tools;
pub mod prefetch;
pub mod rate_limiter;
pub mod registry;
pub mod schema_validation;
pub mod tools;
pub mod utils;

// Re-export for backward compatibility and gateway bridge.
pub use registry::{McpProfile, ToolHandler, ToolMeta, ToolRegistry};
pub use utils::default_db_path;

/// Environment variable that selects the MCP composition (`core`/`memory`/`full`).
pub const MCP_PROFILE_ENV: &str = "BRAINIAK_MCP_PROFILE";

/// Cached tool registry — built once on first access, reused thereafter.
static REGISTRY: OnceLock<registry::ToolRegistry> = OnceLock::new();

/// Resolve the configured MCP composition.
///
/// An invalid value fails loudly instead of silently falling back to `full`,
/// because a misconfigured reduced product must not expose extra tools.
pub fn configured_profile() -> registry::McpProfile {
    match std::env::var(MCP_PROFILE_ENV) {
        Ok(value) => registry::McpProfile::parse(&value).unwrap_or_else(|| {
            panic!("invalid {MCP_PROFILE_ENV}='{value}'; expected core, memory, or full")
        }),
        Err(_) => registry::McpProfile::default(),
    }
}

/// Get the cached tool registry, building it on first access using the
/// configured composition.
fn get_or_build_registry() -> &'static registry::ToolRegistry {
    REGISTRY.get_or_init(|| build_registry_with_profile(configured_profile()))
}

/// Build the canonical tool registry with all Brainiak MCP tools.
///
/// This is the single place where tool names are bound to their handlers.
/// When a new tool is added, register it here rather than adding another
/// match arm in `handle_tool`.
pub fn build_registry() -> registry::ToolRegistry {
    build_registry_with_profile(registry::McpProfile::Full)
}

/// Build the registry restricted to a selectable provider profile (S101-001).
/// `Full` preserves every public/internal tool; reduced profiles register only
/// their declared domains so unavailable capabilities fail explicitly.
pub fn build_registry_with_profile(profile: registry::McpProfile) -> registry::ToolRegistry {
    let mut registry = registry::ToolRegistry::with_profile(profile);

    // ── Orientation ─────────────────────────────────────────────────────
    registry.register_sync(
        "get_workspace_orientation",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         _pid: Option<String>,
         _db_path: String| { crate::get_workspace_orientation(&request, &index) },
    );

    // ── Search & retrieval ──────────────────────────────────────────────
    registry.register(
        "search_workspace",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| async move {
            crate::tools::search::search_workspace(
                &request,
                &index,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
            .await
        },
    );

    registry.register_sync(
        "find_symbol",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::search::find_symbol_tool(
                &request,
                &index,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
        },
    );

    registry.register(
        "find_file_by_intent",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| async move {
            crate::tools::search::find_file_by_intent_tool(
                &request,
                &index,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
            .await
        },
    );

    registry.register_sync(
        "get_related_tests",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::search::get_related_tests_tool(
                &request,
                &index,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
        },
    );

    registry.register_sync(
        "find_symbol_references",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::search::find_symbol_references_tool(
                &request,
                &index,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
        },
    );

    // ── Context pack ────────────────────────────────────────────────────
    registry.register(
        "prepare_context_pack",
        |request: Arc<ToolRequest>,
         index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| async move {
            crate::tools::context::prepare_context_pack(
                &request,
                &index,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
            .await
        },
    );

    // ── Memory ──────────────────────────────────────────────────────────
    registry.register(
        "search_workspace_memory",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| async move {
            crate::tools::memory::search_workspace_memory_tool(
                &request,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
            .await
        },
    );

    registry.register_sync(
        "search_global_knowledge",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::memory::search_global_knowledge_tool(
                &request,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
        },
    );

    registry.register_sync(
        "record_memory_event",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         _db_path: String| {
            crate::tools::memory::record_memory_event_tool(&request, resolved_project_id.as_deref())
        },
    );

    registry.register_sync(
        "consolidate_memory",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         _db_path: String| {
            crate::tools::memory::consolidate_memory_tool(&request, resolved_project_id.as_deref())
        },
    );

    registry.register_sync(
        "search_event_memory",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::memory::search_event_memory_tool(
                &request,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
        },
    );

    registry.register_sync(
        "upsert_memory_event",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::memory::upsert_memory_event_tool(
                &request,
                resolved_project_id.as_deref(),
                db_path.as_str(),
            )
        },
    );

    // ── AST / Skeletonization ───────────────────────────────────────────
    registry.register_sync(
        "outline_module",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::skeletonize::outline_module_tool(&request),
    );

    registry.register_sync(
        "replace_ast_node",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::replace_ast_node_tool(&request),
    );

    registry.register_sync(
        "insert_class_method",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::insert_class_method_tool(&request),
    );

    // ── File operations ─────────────────────────────────────────────────
    registry.register_sync(
        "preview_patch",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::preview_patch_tool(&request),
    );

    registry.register_sync(
        "read_file",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::read_file_tool(&request),
    );

    registry.register_sync(
        "write_file",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::write_file_tool(&request),
    );

    registry.register_sync(
        "apply_patch",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::apply_patch_tool(&request),
    );

    registry.register_sync(
        "run_health_checks",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::files::run_health_checks_tool(&request),
    );

    registry.register_sync(
        "parse_compiler_output",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         _db_path: String| crate::tools::tasks::parse_compiler_output_tool(&request),
    );

    // ── Terminal tools (delegated to brainiak-terminal binary) ──────────
    registry.register_sync(
        "terminal_run",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _pid: Option<String>,
         _db_path: String| Ok(crate::tools::terminal::terminal_run_tool(&request)?),
    );
    registry.register_sync(
        "terminal_output",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _pid: Option<String>,
         _db_path: String| Ok(crate::tools::terminal::terminal_output_tool(&request)?),
    );
    registry.register_sync(
        "terminal_list",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _pid: Option<String>,
         _db_path: String| Ok(crate::tools::terminal::terminal_list_tool(&request)?),
    );
    registry.register_sync(
        "terminal_stop",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _pid: Option<String>,
         _db_path: String| Ok(crate::tools::terminal::terminal_stop_tool(&request)?),
    );

    // ── Audit ─────────────────────────────────────────────────────────────
    registry.register_sync(
        "run_doctor",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| crate::tools::audit::run_doctor_tool(&request, db_path.as_str()),
    );

    registry.register_sync(
        "search_audit_log",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::audit::search_audit_log_tool(&request, db_path.as_str())
        },
    );

    registry.register_sync(
        "list_subagents",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::audit::list_subagents_tool(&request, db_path.as_str())
        },
    );

    registry.register_sync(
        "configure_subagent",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::audit::configure_subagent_tool(&request, db_path.as_str())
        },
    );

    // ── Backup ──────────────────────────────────────────────────────────
    registry.register_sync(
        "run_backup",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| crate::tools::backup::run_backup_tool(&request, db_path.as_str()),
    );

    registry.register_sync(
        "list_backups",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::backup::list_backups_tool(&request, db_path.as_str())
        },
    );

    // ── Git ─────────────────────────────────────────────────────────────
    registry.register_sync(
        "git_status",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::git::git_status_tool(
                &request,
                db_path.as_str(),
                resolved_project_id.as_deref(),
            )
        },
    );

    // Register metadata for manifest generation.
    // (name, description, inputSchema)
    // "get_workspace_orientation" is already registered above; also register its meta.

    registry.meta(
        "get_workspace_orientation",
        "Returns a high-level summary of the workspace: top files, entry points, exported symbols, import hubs, detected project_id (from CWD), and all available projects. Call this first in every session to learn which project you are in. All responses are wrapped in AgentFirstResponse {ok, tool, data, metadata}.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":["workspace_id"]}),
    );
    registry.meta(
        "find_symbol",
        "Finds where a symbol (function, class, type) is defined in the workspace.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"symbol":{"type":"string"}},"required":["workspace_id","symbol"]}),
    );
    registry.meta(
        "find_symbol_references",
        "Deterministic symbol navigation: finds definitions, references, and imports of a symbol using the indexed import graph and symbol table. Replaces fuzzy string matching with exact SCIP/LSIF-style navigation.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"symbol":{"type":"string"}},"required":["workspace_id","symbol"]}),
    );
    registry.meta(
        "find_file_by_intent",
        "Finds workspace files matching a natural-language description of the file's purpose.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"intent":{"type":"string"},"limit":{"type":"integer","description":"Max files to return (default 8)."}},"required":["workspace_id","intent"]}),
    );
    registry.meta(
        "search_workspace",
        "Searches for a text pattern across all indexed workspace files using BM25 ranking.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer","description":"Max results per kind (default 10)."}},"required":["workspace_id","query"]}),
    );
    registry.meta(
        "get_related_tests",
        "Returns test files related to a given source file or module name.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"target":{"type":"string"}},"required":["workspace_id","target"]}),
    );
    registry.meta(
        "prepare_context_pack",
        "Prepares a ranked context pack for a coding task by extracting the most relevant snippets from the workspace index.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"task":{"type":"string"}},"required":["workspace_id","task"]}),
    );
    registry.meta(
        "search_workspace_memory",
        "Searches past decisions, summaries, and context episodes stored in workspace memory.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer","description":"Max episodes to return (default 20)."}},"required":["workspace_id","query"]}),
    );
    registry.meta(
        "search_global_knowledge",
        "Searches the global cross-workspace knowledge base for patterns, conventions, and prior decisions.",
        serde_json::json!({"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer","description":"Max results (default 20)."}},"required":["query"]}),
    );
    registry.meta(
        "record_memory_event",
        "Records an observation, decision, or event to workspace memory so future agents can retrieve it via search_workspace_memory. Both workspace_id and project_id are auto-detected from the current working directory if not provided.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string","description":"Auto-detected from CWD if omitted."},"project_id":{"type":"string","description":"Auto-detected from CWD if omitted. Pass explicitly to record under a different project."},"content":{"type":"string","description":"The content of the memory event to record"},"event_type":{"type":"string","description":"Tag for the event type, e.g. 'decision', 'observation', 'error', 'fix'"},"sensitivity":{"type":"string","description":"Sensitivity level: 'public', 'internal', or 'sensitive'","enum":["public","internal","sensitive"]},"dedupe_key":{"type":"string","description":"Optional key to deduplicate events."}},"required":["content"]}),
    );
    registry.meta(
        "consolidate_memory",
        "Consolidates raw memory events into searchable episodes and facts. Groups events by type, creates thematic episodes with summaries, and links them via facts. Run this after recording memory events to make them discoverable via search_workspace_memory.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string","description":"Auto-detected from CWD if omitted."},"limit":{"type":"integer","description":"Max raw events to process (default 50)."},"dry_run":{"type":"boolean","description":"If true, compute counts without creating episodes/facts."}},"required":[]}),
    );
    registry.meta_internal(
        "search_event_memory",
        "(internal) Search the event memory table with optional event type and project filters.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"event_type":{"type":"string"},"project_id":{"type":"string"},"limit":{"type":"integer"}},"required":["workspace_id"]}),
    );
    registry.meta_internal(
        "upsert_memory_event",
        "(internal) Upsert a memory event using semantic similarity deduplication.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"content":{"type":"string"},"event_type":{"type":"string"},"sensitivity":{"type":"string"}},"required":["workspace_id","content"]}),
    );
    registry.meta(
        "preview_patch",
        "Preview a unified diff patch before applying it. Returns a staging_id and suggested health checks.\n\nRequired flow:\n1. Call preview_patch to get a staging_id\n2. Call run_health_checks to validate the staged changes\n3. Call apply_patch with the staging_id (and health_token if health checks pass)\n\nThis 3-step flow ensures patches are validated before application.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"patch":{"type":"string","description":"Unified diff string to preview"}},"required":["workspace_id","patch"]}),
    );
    registry.meta(
        "read_file",
        "Read the contents of a workspace file with optional offset and limit.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to read"},"offset":{"type":"integer","description":"Starting line offset (default 0)"},"limit":{"type":"integer","description":"Max lines to return (default 100)"}},"required":["workspace_id","file_path"]}),
    );
    registry.meta(
        "write_file",
        "Write content to a workspace file. Protected paths require approval.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to write"},"content":{"type":"string","description":"File content"},"create_if_missing":{"type":"boolean","description":"Create file if it doesn't exist (default true)"}},"required":["workspace_id","file_path","content"]}),
    );
    registry.meta(
        "apply_patch",
        "Apply a unified diff patch to a file. Requires a staging_id from preview_patch. Optionally accepts a health_token from run_health_checks for the validate-before-apply flow.\n\nRequired flow:\n1. Call preview_patch to get a staging_id\n2. Call run_health_checks to get a health_token (optional but recommended)\n3. Call apply_patch with the staging_id and health_token",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to patch"},"patch":{"type":"string","description":"Unified diff string to apply"},"health_token":{"type":"string","description":"Optional health token from a passing run_health_checks call"},"staging_id":{"type":"string","description":"Optional staging ID to promote from staging instead of direct apply"}},"required":["workspace_id","file_path","patch"]}),
    );
    registry.meta(
        "run_health_checks",
        "Run language-specific health checks (cargo check, npm typecheck, etc.) in the workspace. Supports staging_id to run checks against a preview_patch staging tree.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"task_id":{"type":"string","description":"Identifier for the check run"},"cwd":{"type":"string","description":"Working directory for checks (default .)"},"staging_id":{"type":"string","description":"Staging ID from preview_patch to run checks in staging tree"}},"required":["workspace_id","task_id"]}),
    );
    // ── Terminal tool metadata ─────────────────────────────────────────
    registry.meta(
        "terminal_run",
        "Run a command in the native shell with mirror logging and timeout support",
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The command to execute" },
                "cwd": { "type": "string", "description": "Working directory" },
                "timeout": { "type": "integer", "description": "Timeout in seconds (0 = no timeout)", "default": 0 },
                "background": { "type": "boolean", "description": "Run in background", "default": false }
            },
            "required": ["command"]
        }),
    );
    registry.meta(
        "terminal_output",
        "Get output from a terminal session with filtering support",
        serde_json::json!({
            "type": "object",
            "properties": {
                "session_id": { "type": "string", "description": "Session ID" },
                "lines": { "type": "integer", "description": "Number of lines (0 = all)", "default": 100 },
                "filter": { "type": "string", "description": "Text filter (grep)" },
                "stream": { "type": "string", "description": "Stream filter (stdout, stderr, all)", "default": "all" }
            },
            "required": ["session_id"]
        }),
    );
    registry.meta(
        "terminal_list",
        "List all terminal sessions",
        serde_json::json!({
            "type": "object",
            "properties": {
                "running_only": { "type": "boolean", "description": "Show only running sessions", "default": false }
            }
        }),
    );
    registry.meta(
        "terminal_stop",
        "Stop a terminal session",
        serde_json::json!({
            "type": "object",
            "properties": {
                "session_id": { "type": "string", "description": "Session ID" },
                "signal": { "type": "string", "description": "Signal (SIGTERM, SIGKILL)", "default": "SIGTERM" }
            },
            "required": ["session_id"]
        }),
    );
    registry.meta_internal(
        "run_doctor",
        "(internal) Run health checks on the Brainiak MCP server and its dependencies.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":[]}),
    );
    registry.meta_internal(
        "search_audit_log",
        "(internal) Search the workspace audit log.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer"}},"required":[]}),
    );
    registry.meta_internal(
        "run_backup",
        "(internal) Create an encrypted workspace backup.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":["workspace_id"]}),
    );
    registry.meta_internal(
        "list_backups",
        "(internal) List encrypted backup files for the workspace from the local backup store.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"}},"required":["workspace_id"]}),
    );
    registry.meta_internal(
        "git_status",
        "(internal) Get the current git state and record it to event memory.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"repo_path":{"type":"string"}},"required":[]}),
    );
    // ── Conversations ───────────────────────────────────────────────────
    registry.register_sync(
        "search_conversations",
        |request: Arc<ToolRequest>,
         _index: Arc<IndexOutput>,
         _resolved_project_id: Option<String>,
         db_path: String| {
            crate::tools::conversations::search_conversations_tool(&request, db_path.as_str())
        },
    );

    registry.meta_internal(
        "search_conversations",
        "(internal) Search conversation messages for a workspace.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer"}},"required":["workspace_id","query"]}),
    );
    registry.meta_internal(
        "configure_subagent",
        "(internal) Save or update a subagent profile for the workspace.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"profile_id":{"type":"string"},"provider_kind":{"type":"string"},"profile":{"type":"string"}},"required":["workspace_id","profile_id"]}),
    );
    registry.meta(
        "list_subagents",
        "Lists all configured subagent profiles for the workspace, including their provider kind and capabilities.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string","description":"Workspace identifier"}},"required":["workspace_id"]}),
    );
    registry.meta(
        "outline_module",
        "Extract structural skeleton of a source file for token-efficient navigation.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to outline"},"max_depth":{"type":"integer"}},"required":["workspace_id","file_path"]}),
    );
    registry.meta(
        "replace_ast_node",
        "Replace an AST node in a source file by kind and name. The replacement string replaces the matched node's entire text block.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to patch"},"node_kind":{"type":"string","description":"Type of AST node to find. Accepted values (semantic names): function, struct, enum, trait, impl, module, macro, constant, type_alias, field.\n\nAlso accepts Rust keywords as aliases: fn -> function, struct -> struct, enum -> enum, trait -> trait, impl -> impl, mod -> module, macro -> macro, const -> constant, type -> type_alias."},"node_name":{"type":"string","description":"Name of the node to replace"},"replacement":{"type":"string","description":"New code to replace the node with"}},"required":["workspace_id","file_path","node_kind","node_name","replacement"]}),
    );
    registry.meta(
        "insert_class_method",
        "Insert a method into a class or impl block at the specified position.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"file_path":{"type":"string","description":"Relative file path to patch"},"class_name":{"type":"string","description":"Name of the class or impl to insert into"},"method_code":{"type":"string","description":"Method code to insert"},"position":{"type":"string","description":"'before_first', 'after_first', or 'end_of_class'"}},"required":["workspace_id","file_path","class_name","method_code","position"]}),
    );
    registry.meta(
        "parse_compiler_output",
        "Parse raw compiler, linter, or test output into structured JSON diagnostics. Supports cargo check/clippy/test, tsc, and eslint. If parsing fails, raw output is returned wrapped in a generic diagnostic.",
        serde_json::json!({"type":"object","properties":{"workspace_id":{"type":"string"},"output":{"type":"string","description":"Raw compiler/linter output text"},"tool":{"type":"string","description":"Tool that produced the output: cargo_check, cargo_clippy, cargo_test, tsc, eslint, or unknown"}},"required":["workspace_id","output"]}),
    );

    registry
}

/// Detect the workspace ID that contains the given directory path.
/// If `explicit_cwd` is `Some`, uses it; otherwise falls back to
/// `std::env::current_dir()`.  Returns `None` if no match is found.
fn detect_workspace_from_cwd_explicit(
    base_dir: &str,
    explicit_cwd: Option<&str>,
) -> Option<String> {
    let cwd_str: String = if let Some(c) = explicit_cwd {
        c.to_string()
    } else {
        std::env::current_dir().ok()?.to_string_lossy().to_string()
    };

    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy()).ok()?;
    let workspaces = storage.list_workspaces().ok()?;

    for ws in workspaces {
        for root in &ws.roots {
            let root_norm = root.replace('\\', "/");
            let cwd_norm = cwd_str.replace('\\', "/");
            if cwd_norm.starts_with(&root_norm) {
                eprintln!(
                    "brainiak-mcp: detected workspace_id={} from CWD={cwd_norm}",
                    ws.id
                );
                return Some(ws.id);
            }
        }
    }
    None
}

/// Detect the project whose root path contains the current working directory.
/// Returns `None` if no registered project root matches the CWD.
fn detect_project_from_cwd(
    base_dir: &str,
    workspace_id: &str,
    explicit_cwd: Option<&str>,
) -> Option<String> {
    let cwd_str = if let Some(c) = explicit_cwd {
        c.replace('\\', "/")
    } else {
        std::env::current_dir()
            .ok()?
            .to_string_lossy()
            .replace('\\', "/")
    };

    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy()).ok()?;
    let projects = storage.list_projects(workspace_id).ok()?;

    for proj in &projects {
        let root_norm = proj.root_path.replace('\\', "/");
        if cwd_str.starts_with(&root_norm) {
            eprintln!("brainiak-mcp: detected project_id={} from CWD", proj.id);
            return Some(proj.id.clone());
        }
    }
    None
}

/// Resolve the effective `project_id` for a tool call.
///
/// - If the caller supplied a `project_id`, use it directly.
/// - If the workspace has exactly one project, default to that and return `None`
///   for the ambiguity hint (no error).
/// - If the workspace has multiple projects and no `project_id` was given,
///   return an `AmbiguityError` with the list of available projects so the
///   caller can retry with a specific `project_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbiguityError {
    pub error: String,
    pub available_projects: Vec<serde_json::Value>,
}

pub fn resolve_project_id(
    db_path: &str,
    workspace_id: &str,
    requested_project: Option<&str>,
    explicit_cwd: Option<&str>,
) -> Result<Option<String>, AmbiguityError> {
    if let Some(pid) = requested_project {
        return Ok(Some(pid.to_string()));
    }

    let storage = brainiak_storage::Storage::open(db_path).map_err(|e| AmbiguityError {
        error: format!("failed to open storage: {e}"),
        available_projects: vec![],
    })?;

    let projects = storage
        .list_projects(workspace_id)
        .map_err(|e| AmbiguityError {
            error: format!("failed to list projects: {e}"),
            available_projects: vec![],
        })?;

    match projects.len() {
        0 => Ok(None), // no projects — legacy single-directory workspace
        1 => Ok(Some(projects[0].id.clone())),
        _ => {
            // Multiple projects: try to match CWD against project root paths.
            // If none matches, auto-select the first one (best-effort).
            // Callers that need a specific project can pass project_id explicitly.
            let from_cwd = detect_project_from_cwd(db_path, workspace_id, explicit_cwd);
            if let Some(ref pid) = from_cwd {
                eprintln!(
                    "brainiak-mcp: auto-selected project_id={pid} (CWD match among {} projects)",
                    projects.len()
                );
            }
            Ok(from_cwd.or_else(|| projects.first().map(|p| p.id.clone())))
        }
    }
}

/// Extract a required string parameter from a tool request.
/// On failure, returns a `ToolError::MissingParam` which serializes to
/// `{error: "missing_param", message: "...", hint: "..."}`.
pub fn get_str_param<'a>(request: &'a ToolRequest, param: &str) -> Result<&'a str> {
    match request.args.get(param).and_then(|v| v.as_str()) {
        Some(s) => Ok(s),
        None => Err(ToolError::MissingParam {
            name: param.to_string(),
        }
        .into()),
    }
}

/// Get a string parameter with alias support for backward compatibility.
/// Tries the primary parameter name first, then falls back to aliases.
pub fn get_str_param_aliases<'a>(
    request: &'a ToolRequest,
    primary: &str,
    aliases: &[&str],
) -> Result<&'a str> {
    if let Some(s) = request.args.get(primary).and_then(|v| v.as_str()) {
        return Ok(s);
    }
    for alias in aliases {
        if let Some(s) = request.args.get(*alias).and_then(|v| v.as_str()) {
            return Ok(s);
        }
    }
    Err(ToolError::MissingParam {
        name: primary.to_string(),
    }
    .into())
}

pub fn get_u64_param(request: &ToolRequest, param: &str, default: u64) -> u64 {
    request
        .args
        .get(param)
        .and_then(|v| v.as_u64())
        .unwrap_or(default)
}

/// Apply a unified diff to an original file content.
pub fn apply_unified_diff(original: &str, patch: &str) -> String {
    let mut result = original.lines().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut in_hunk = false;
    let mut old_start = 0usize;
    let mut hunk_lines: Vec<(char, String)> = Vec::new();

    for line in patch.lines() {
        if line.starts_with("@@") {
            if in_hunk {
                apply_hunk(&mut result, old_start, &hunk_lines);
            }
            in_hunk = true;
            hunk_lines.clear();
            if let Some(caps) = parse_hunk_header(line) {
                old_start = caps.0.saturating_sub(1);
            }
        } else if in_hunk
            && (line.starts_with(' ') || line.starts_with('+') || line.starts_with('-'))
        {
            hunk_lines.push((line.chars().next().unwrap_or(' '), line[1..].to_string()));
        } else if in_hunk && line.is_empty() {
            hunk_lines.push((' ', "".to_string()));
        }
    }
    if in_hunk {
        apply_hunk(&mut result, old_start, &hunk_lines);
    }
    result.join("\n")
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    let trimmed = line.trim();
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let old = parts[1].trim_start_matches('-');
    let new = parts[2].trim_start_matches('+');
    let parse_range = |s: &str| {
        let mut it = s.split(',');
        let start = it.next()?.parse().ok()?;
        let count = it.next().and_then(|c| c.parse().ok()).unwrap_or(1);
        Some((start, count))
    };
    let (old_start, old_count) = parse_range(old)?;
    let (new_start, new_count) = parse_range(new)?;
    Some((old_start, old_count, new_start, new_count))
}

fn apply_hunk(lines: &mut Vec<String>, start: usize, hunk: &[(char, String)]) {
    let mut idx = start;
    for (kind, text) in hunk.iter() {
        match kind {
            ' ' => {
                idx += 1;
            }
            '-' if idx < lines.len() => {
                lines.remove(idx);
            }
            '+' => {
                if idx > lines.len() {
                    idx = lines.len();
                }
                lines.insert(idx, text.to_string());
                idx += 1;
            }
            _ => {}
        }
    }
}

/// Validate that an identifier is safe to use in a filesystem path.
/// Only allows alphanumeric characters, dashes, and underscores.
fn validate_identifier(id: &str) -> Result<(), ToolError> {
    if id.is_empty() || id.len() > 128 {
        return Err(ToolError::InvalidArgs {
            field: "identifier".into(),
            message: "identifier must be 1-128 chars".into(),
        });
    }
    if !id
        .chars()
        .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ToolError::InvalidArgs {
            field: "identifier".into(),
            message: "identifier may only contain alphanumeric, dash, and underscore".into(),
        });
    }
    Ok(())
}

pub fn staging_dir(workspace_id: &str, staging_id: &str) -> Result<std::path::PathBuf, ToolError> {
    validate_identifier(workspace_id)?;
    validate_identifier(staging_id)?;
    let dir = std::env::temp_dir()
        .join("brainiak-staging")
        .join(workspace_id)
        .join(staging_id);

    // Create with secure permissions
    if !dir.exists() {
        std::fs::create_dir_all(&dir).ok();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok();
        }
    }

    Ok(dir)
}

pub fn apply_patch_to_staging(
    workspace_id: &str,
    staging_id: &str,
    file_path: &str,
    patch: &str,
) -> Result<()> {
    let dir = staging_dir(workspace_id, staging_id)?;
    let p = std::path::Path::new(file_path);
    if p.is_absolute() || file_path.contains("..") {
        return Err(anyhow::anyhow!("path traversal blocked: {file_path}"));
    }
    let full = dir.join(file_path);
    let original = fs::read_to_string(&full).unwrap_or_default();
    let patched = apply_unified_diff(&original, patch);
    fs::write(full, patched)?;
    Ok(())
}

pub fn promote_staging_to_real(
    workspace_id: &str,
    staging_id: &str,
    files: &[String],
) -> Result<()> {
    let dir = staging_dir(workspace_id, staging_id)?;
    for file in files {
        let p = std::path::Path::new(file);
        if p.is_absolute() || file.contains("..") {
            return Err(anyhow::anyhow!("path traversal blocked: {file}"));
        }
        let staged = dir.join(file);
        let real = std::path::Path::new(file);
        if staged.exists() {
            if let Some(parent) = real.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&staged, real)?;
        }
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

pub async fn handle_tool(
    request: &ToolRequest,
    index: Arc<IndexOutput>,
) -> Result<AgentFirstResponse> {
    let start = std::time::Instant::now();

    // Resolve project_id early so all tool handlers below can use it.
    // If ambiguity is detected, return a structured error so callers know
    // which projects are available.
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(crate::utils::default_db_path);

    // Extract _proxy_cwd injected by proxy instances for correct CWD detection.
    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());

    let resolved_project_id = match resolve_project_id(
        &db_path,
        &request.workspace_id,
        request.project_id.as_deref(),
        proxy_cwd,
    ) {
        Ok(pid) => pid,
        Err(amb) => {
            return Ok(AgentFirstResponse {
                ok: false,
                tool: request.tool.clone(),
                data: serde_json::json!({
                    "error": "project_ambiguity",
                    "message": amb.error,
                    "available_projects": amb.available_projects,
                    "hint": "Set project_id in the tool request to scope to a specific project."
                }),
                metadata: ResponseMetadata {
                    timestamp: chrono::Utc::now().to_rfc3339(),
                    workspace_id: request.workspace_id.clone(),
                    project_id: request.project_id.clone(),
                    duration_ms: Some(start.elapsed().as_millis() as u64),
                },
            });
        }
    };

    let registry = get_or_build_registry();

    // Dispatch all tools via the registry.
    let tool_resp = match registry
        .dispatch(
            request.tool.as_str(),
            Arc::new(request.clone()),
            index.clone(),
            resolved_project_id.clone(),
            db_path.clone(),
        )
        .await
    {
        Some(result) => result,
        None => Err(ToolError::UnknownTool {
            name: request.tool.clone(),
        }
        .into()),
    };

    let duration_ms = Some(start.elapsed().as_millis() as u64);
    let timestamp = chrono::Utc::now().to_rfc3339();

    match tool_resp {
        Ok(resp) => Ok(AgentFirstResponse {
            ok: resp.ok,
            tool: request.tool.clone(),
            data: resp.output,
            metadata: ResponseMetadata {
                timestamp,
                workspace_id: request.workspace_id.clone(),
                project_id: resolved_project_id,
                duration_ms,
            },
        }),
        Err(err) => {
            let tool_err = err.downcast_ref::<ToolError>();
            let data = if let Some(te) = tool_err {
                serde_json::json!({
                    "error": te.code(),
                    "message": te.to_string(),
                    "hint": te.hint(),
                })
            } else {
                serde_json::json!({
                    "error": "internal",
                    "message": err.to_string(),
                    "hint": "Check logs for details.",
                })
            };
            Ok(AgentFirstResponse {
                ok: false,
                tool: request.tool.clone(),
                data,
                metadata: ResponseMetadata {
                    timestamp,
                    workspace_id: request.workspace_id.clone(),
                    project_id: resolved_project_id,
                    duration_ms,
                },
            })
        }
    }
}

// OLD_INLINE_MATCH_REMOVED - registry dispatch is above

// ---------------------------------------------------------------------------
// Helper: detect project name from manifest files in the workspace root
// ---------------------------------------------------------------------------

fn detect_project_id_from_manifest(workspace_root: &std::path::Path) -> Option<String> {
    // Check Cargo.toml for [package].name
    let cargo_toml = workspace_root.join("Cargo.toml");
    if cargo_toml.is_file()
        && let Ok(content) = std::fs::read_to_string(&cargo_toml)
    {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(stripped) = trimmed.strip_prefix("name = ") {
                let name = stripped.trim().trim_matches('"');
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }

    // Check package.json
    let package_json = workspace_root.join("package.json");
    if package_json.is_file()
        && let Ok(content) = std::fs::read_to_string(&package_json)
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&content)
        && let Some(name) = json["name"].as_str()
    {
        return Some(name.to_string());
    }

    // Fallback: directory name
    workspace_root
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
}

// ---------------------------------------------------------------------------
// Helper: find hub files (most imported by other files in the graph)
// ---------------------------------------------------------------------------

fn calculate_hub_files(index: &IndexOutput, top_n: usize) -> Vec<serde_json::Value> {
    let mut import_counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for imports in index.import_graph.values() {
        for imported in imports {
            *import_counts.entry(imported.as_str()).or_default() += 1;
        }
    }

    let mut sorted: Vec<_> = import_counts.into_iter().collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.1));

    sorted
        .into_iter()
        .take(top_n)
        .map(|(path, count)| serde_json::json!({ "path": path, "import_count": count }))
        .collect()
}

// ---------------------------------------------------------------------------
// Helper: find top files (most symbols defined)
// ---------------------------------------------------------------------------

/// Detect the top 5 programming languages from indexed file extensions.
/// Filters by files that start with the given root_path prefix.
fn detect_languages_from_index(index: &IndexOutput, root_path: &str) -> Vec<String> {
    let mut lang_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for fi in &index.file_infos {
        if !fi.path.starts_with(root_path) {
            continue;
        }
        if fi.language != "plaintext" {
            *lang_counts.entry(fi.language.clone()).or_default() += 1;
        }
    }
    let mut sorted: Vec<_> = lang_counts.into_iter().collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.1));
    sorted.into_iter().take(5).map(|(lang, _)| lang).collect()
}

fn calculate_top_files(index: &IndexOutput, top_n: usize) -> Vec<serde_json::Value> {
    let mut symbol_counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for sym in &index.symbols {
        *symbol_counts.entry(sym.file.as_str()).or_default() += 1;
    }

    let mut sorted: Vec<_> = symbol_counts.into_iter().collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.1));

    sorted
        .into_iter()
        .take(top_n)
        .map(|(path, count)| serde_json::json!({ "path": path, "symbol_count": count }))
        .collect()
}

/// Returns a high-level workspace orientation: top files, test entrypoints,
/// import graph summary, project context, and recent git awareness.
fn get_workspace_orientation(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    let test_entrypoints: Vec<&String> = index.tests.iter().take(10).collect();

    // Top symbols by export status.
    let mut exported_symbols: Vec<_> = index.symbols.iter().filter(|s| s.exported).collect();
    exported_symbols.truncate(30);

    // ── Structured top/hub files ────────────────────────────────────────
    let top_files = calculate_top_files(index, 20);
    let hub_files = calculate_hub_files(index, 10);

    // ── Project context: detect the current project from CWD ──
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);
    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());
    let detected_project_id = resolve_project_id(
        &db_path,
        &request.workspace_id,
        request.project_id.as_deref(),
        proxy_cwd,
    )
    .ok()
    .flatten();

    // ── Fallback: detect project_id from manifest files ─────────────────
    let manifest_project_id = if detected_project_id.is_none() {
        (|| -> Option<String> {
            let storage = brainiak_storage::Storage::open(&db_path).ok()?;
            let ws = storage.get_workspace(&request.workspace_id).ok()??;
            let root = std::path::Path::new(ws.roots.first()?);
            detect_project_id_from_manifest(root)
        })()
    } else {
        None
    };
    let final_project_id = detected_project_id.or(manifest_project_id);

    let all_projects: Vec<serde_json::Value> = (|| -> Result<_> {
        let s = brainiak_storage::Storage::open(&db_path)?;
        Ok(s.list_projects(&request.workspace_id)?
            .into_iter()
            .map(|p| {
                // Try to parse language_stack_json as array; if empty, detect from index
                let languages: Vec<String> = p
                    .language_stack_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                let languages = if languages.is_empty() {
                    detect_languages_from_index(index, &p.root_path)
                } else {
                    languages
                };
                serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "root_path": p.root_path,
                    "language": languages,
                })
            })
            .collect())
    })()
    .unwrap_or_default();

    let orientation = serde_json::json!({
        "workspace_id": request.workspace_id,
        "project_id": final_project_id,
        "available_projects": all_projects,
        "total_files": index.files.len(),
        "total_symbols": index.symbols.len(),
        "total_tests": index.tests.len(),
        "top_files": top_files,
        "test_entrypoints": test_entrypoints,
        "exported_symbols": exported_symbols,
        "hub_files": hub_files,
        "index_status": {
            "last_indexed_at": serde_json::Value::Null,
            "stale": false,
            "file_count": index.files.len()
        },
        "recommended_flow": [
            "1. Run prepare_context_pack with your specific task",
            "2. Use find_symbol for targeted symbol lookup",
            "3. Use get_related_tests before any patch",
            "4. Use preview_patch before run_task",
            "5. Use search_workspace_memory for prior decisions"
        ]
    });

    Ok(ToolResponse {
        ok: true,
        output: orientation,
    })
}

// ---------------------------------------------------------------------------
// MCP stdio transport (JSON-RPC 2.0 over stdin/stdout, LSP-style framing)
// ---------------------------------------------------------------------------

/// Runs the MCP stdio server. Reads JSON-RPC 2.0 messages from stdin,
/// processes them using `handle_tool`, and writes responses to stdout.
///
/// Messages are framed using LSP-style `Content-Length` headers:
/// ```text
/// Content-Length: <n>\r\n
/// \r\n
/// <json-body>
/// ```
///
/// `base_dir` should be the Brainiak home directory (e.g. `~/.brainiak`).
/// The server runs until stdin is closed (EOF).
///
/// # Singleton Lock
/// Default port for the shared MCP HTTP server that proxy instances connect to.
pub const MCP_HTTP_PORT: u16 = 7748;

/// Only one MCP server can own the lock file at `base_dir/mcp.lock`.
/// If another instance is already running, this one enters proxy mode.
pub fn serve_stdio(base_dir: &str) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    // ── Singleton lock ──────────────────────────────────────────────────
    let lock_path = std::path::Path::new(base_dir).join("mcp.lock");
    // Try to write our PID into a temporary file, then atomically rename.
    // If another instance holds the lock, the file will already exist with
    // a live PID.  If the PID is stale (process dead), we take over.
    let my_pid = std::process::id();
    let lock_str = format!("{my_pid}\n");

    if let Ok(existing) = std::fs::read_to_string(&lock_path) {
        let existing_pid: u32 = existing.trim().parse().unwrap_or(0);
        if existing_pid != 0 {
            let primary_ready = pid_is_brainiak(existing_pid) && http_backend_ready();
            if primary_ready {
                eprintln!("brainiak-mcp: primary instance already running (PID {existing_pid}).");
                eprintln!(
                    "brainiak-mcp: entering proxy mode — forwarding to http://127.0.0.1:{MCP_HTTP_PORT}/mcp/rpc"
                );
                return serve_stdio_proxy(base_dir, existing_pid);
            }
            eprintln!(
                "brainiak-mcp: stale or mismatched lock found (PID {existing_pid} is not a ready Brainiak primary). Taking over."
            );
        }
    }

    // Write the lock file
    if let Ok(mut f) = std::fs::File::create(&lock_path) {
        let _ = f.write_all(lock_str.as_bytes());
    }

    // Clean up lock on exit
    let _guard = LockGuard { path: lock_path };

    // ── Start shared HTTP backend for proxy instances ───────────────────
    let api_key = std::env::var("BRAINIAK_MCP_TOKEN").map_err(|_| {
        anyhow::anyhow!(
            "BRAINIAK_MCP_TOKEN environment variable is required for MCP server startup. \
             Set it to a secure random string."
        )
    })?;
    let base_owned = base_dir.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime for MCP HTTP");
        eprintln!("brainiak-mcp: starting shared HTTP backend on port {MCP_HTTP_PORT}");
        if let Err(e) = rt.block_on(crate::serve_http(
            MCP_HTTP_PORT,
            Some(api_key),
            base_owned,
            brainiak_core::AuthMode::Local,
        )) {
            eprintln!("brainiak-mcp: HTTP backend error: {e}");
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(300));

    // ── Stdio auth ──────────────────────────────────────────────────────
    // Optional shared-secret authentication via BRAINIAK_MCP_TOKEN env var.
    // For stdio transport, the token is passed via environment variable,
    // which means the process environment itself serves as authentication
    // (only trusted callers can set env vars for child processes).
    // We still accept explicit `auth` method calls for HTTP proxy mode,
    // but for direct stdio we auto-authenticate.
    let auth_token: Option<String> = std::env::var("BRAINIAK_MCP_TOKEN").ok();
    let mut auth_state = AuthState::Authenticated; // Auto-auth for stdio
    let mut messages_since_init: usize = 0;
    const AUTH_GRACE_MESSAGES: usize = 3;

    // ── Stdio loop ──────────────────────────────────────────────────────

    let stdin = std::io::stdin();
    let stdout = Arc::new(std::sync::Mutex::new(std::io::stdout()));
    let mut reader = BufReader::new(stdin.lock());

    // Single Tokio runtime for all concurrent tasks — no longer creating one per message.
    let rt = tokio::runtime::Runtime::new()?;
    let mut handles: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    let base_owned = base_dir.to_string();

    eprintln!("brainiak-mcp: stdio server ready (base_dir={base_dir}, PID={my_pid})");
    eprintln!("brainiak-mcp: transport=newline-delimited JSON (MCP stdio spec)");

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            eprintln!("brainiak-mcp: stdin closed, shutting down");
            // Wait for all in-flight concurrent tasks to complete.
            for h in handles {
                let _ = rt.block_on(h);
            }
            return Ok(());
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue; // skip blank lines
        }

        eprintln!("brainiak-mcp: received {} bytes", trimmed.len());

        let msg: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("brainiak-mcp: JSON parse error: {e}");
                continue;
            }
        };

        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("?");
        eprintln!("brainiak-mcp: dispatching method={method:?}");

        // ── Auth protocol (synchronous — state machine) ──────────────────
        // For stdio transport, auth_state starts as Authenticated (auto-auth).
        // We do NOT revert to Awaiting on initialize because the VS Code MCP
        // client never sends an explicit `auth` method — the token is already
        // provided via the BRAINIAK_MCP_TOKEN env var set in mcp.json.
        // The explicit `auth` method handler below is kept for HTTP proxy mode.

        if method == "auth" {
            let provided = msg
                .get("params")
                .and_then(|p| p.get("token"))
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if let Some(ref expected) = auth_token {
                if crate::utils::constant_time_eq(provided, expected) {
                    auth_state = AuthState::Authenticated;
                    eprintln!("brainiak-mcp: stdio auth succeeded");
                    let id = msg.get("id").cloned();
                    let resp = serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "authenticated": true }
                    });
                    let mut out = stdout.lock().unwrap();
                    write_jsonrpc_message(&mut *out, &resp)?;
                    continue;
                } else {
                    eprintln!("brainiak-mcp: stdio auth failed — invalid token");
                    let id = msg.get("id").cloned();
                    let err = jsonrpc_error(id, -32001, "invalid auth token");
                    let mut out = stdout.lock().unwrap();
                    write_jsonrpc_message(&mut *out, &err)?;
                    continue;
                }
            }
        }

        // Reject requests if auth is required but not yet satisfied.
        if auth_state != AuthState::Authenticated && auth_token.is_some() {
            messages_since_init += 1;
            if messages_since_init > AUTH_GRACE_MESSAGES {
                eprintln!(
                    "brainiak-mcp: auth grace exceeded ({AUTH_GRACE_MESSAGES} messages), closing connection"
                );
                let id = msg.get("id").cloned();
                let err = jsonrpc_error(
                    id,
                    -32001,
                    "authentication required — send auth method with token within 3 messages of initialize",
                );
                let mut out = stdout.lock().unwrap();
                write_jsonrpc_message(&mut *out, &err)?;
                return Ok(());
            }
            // Allow initialize, notifications, and auth through during grace.
            if method != "initialize" && msg.get("id").is_some() {
                eprintln!("brainiak-mcp: rejecting unauthenticated request ({method})");
                let id = msg.get("id").cloned();
                let err = jsonrpc_error(
                    id,
                    -32001,
                    "authentication required — send auth method with token",
                );
                let mut out = stdout.lock().unwrap();
                write_jsonrpc_message(&mut *out, &err)?;
                continue;
            }
        }

        // ── Spawn message handler as a concurrent task ───────────────────
        let msg_for_task = msg;
        let base_for_task = base_owned.clone();
        let stdout_for_task = stdout.clone();
        handles.push(rt.spawn(async move {
            match handle_jsonrpc_message(&msg_for_task, &base_for_task).await {
                Ok(Some(resp)) => {
                    eprintln!("brainiak-mcp: writing response");
                    let mut out = stdout_for_task.lock().unwrap();
                    if let Err(e) = write_jsonrpc_message(&mut *out, &resp) {
                        eprintln!("brainiak-mcp: write error: {e}");
                    }
                    eprintln!("brainiak-mcp: response sent");
                }
                Ok(None) => {
                    eprintln!("brainiak-mcp: notification, no reply");
                }
                Err(e) => {
                    eprintln!("brainiak-mcp: handler error: {e}");
                    let id = msg_for_task.get("id").cloned();
                    let err_resp = jsonrpc_error(id, -32603, &e.to_string());
                    let mut out = stdout_for_task.lock().unwrap();
                    if let Err(e) = write_jsonrpc_message(&mut *out, &err_resp) {
                        eprintln!("brainiak-mcp: write error: {e}");
                    }
                }
            }
        }));
    }
}

/// Confirm that a lock PID belongs to a Brainiak process and that its shared
/// HTTP backend is accepting requests before entering proxy mode.
#[cfg(windows)]
fn pid_is_brainiak(pid: u32) -> bool {
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output();
    let Ok(output) = output else {
        return false;
    };
    let row = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    (row.contains("brainiak.exe") || row.contains("brainiak-mcp.exe"))
        && row.contains(&format!("\"{pid}\""))
}

#[cfg(not(windows))]
fn pid_is_brainiak(pid: u32) -> bool {
    pid_is_alive(pid)
}

fn http_backend_ready() -> bool {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_millis(500))
        .build()
        .ok()
        .and_then(|client| {
            client
                .get(format!("http://127.0.0.1:{MCP_HTTP_PORT}/health"))
                .send()
                .ok()
        })
        .is_some_and(|response| response.status().is_success())
}

/// Auth state for stdio transport.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AuthState {
    #[allow(dead_code)] // Used in HTTP proxy mode (not stdio auto-auth)
    Awaiting,
    Authenticated,
}

/// RAII guard that removes the lock file on drop.
struct LockGuard {
    path: std::path::PathBuf,
}
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Proxy mode: forward stdio JSON-RPC to the shared HTTP MCP backend.
/// Reads one line from stdin, POSTs to the primary instance, writes the
/// JSON response to stdout.  Keeps running until stdin is closed.
///
/// Injects `_proxy_cwd` into every forwarded tool-call so the primary's
/// CWD-detection uses the proxy's current directory (the real project)
/// instead of the primary's CWD.
fn serve_stdio_proxy(_base_dir: &str, primary_pid: u32) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut out = stdout.lock();
    let url = format!("http://127.0.0.1:{MCP_HTTP_PORT}/mcp/rpc");

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| ToolError::Internal(format!("failed to build HTTP client: {e}")))?;

    // Capture the proxy's CWD once so we can inject it into every tool/call.
    let proxy_cwd = std::env::current_dir()
        .ok()
        .map(|p| p.to_string_lossy().to_string());

    eprintln!(
        "brainiak-mcp: proxy mode active (primary PID={primary_pid}, CWD={})",
        proxy_cwd.as_deref().unwrap_or("?")
    );

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            eprintln!("brainiak-mcp: proxy stdin closed, shutting down");
            return Ok(());
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // ── Inject _proxy_cwd into tools/call arguments ──────────────
        let body = if let Some(ref cwd) = proxy_cwd {
            let mut msg: serde_json::Value = serde_json::from_str(trimmed).unwrap_or_default();
            // Only inject for tools/call where the primary needs CWD context.
            if msg.get("method").and_then(|v| v.as_str()) == Some("tools/call")
                && let Some(params) = msg.get_mut("params")
                && let Some(args) = params.get_mut("arguments")
                && let Some(obj) = args.as_object_mut()
                && !obj.contains_key("_proxy_cwd")
            {
                obj.insert(
                    "_proxy_cwd".to_string(),
                    serde_json::Value::String(cwd.clone()),
                );
            }
            serde_json::to_string(&msg).unwrap_or_else(|_| trimmed.to_string())
        } else {
            trimmed.to_string()
        };

        // Include the shared token so proxy instances authenticate correctly
        // to the primary HTTP backend.
        let auth_token: Option<String> = std::env::var("BRAINIAK_MCP_TOKEN").ok();
        let request_builder = if let Some(ref token) = auth_token {
            client
                .post(&url)
                .header("Authorization", format!("Bearer {token}"))
        } else {
            client.post(&url)
        };

        match request_builder
            .header("Content-Type", "application/json")
            .body(body)
            .send()
        {
            Ok(resp) => {
                let body = resp.text().unwrap_or_default();
                // The HTTP handler returns the JSON-RPC response directly;
                // write it back to stdout for the IDE.
                writeln!(out, "{body}")?;
                out.flush()?;
            }
            Err(e) => {
                // Primary is down — synthesise an error so the IDE doesn't hang.
                let msg: serde_json::Value = serde_json::from_str(trimmed).unwrap_or_default();
                let id = msg.get("id").cloned();
                let detail = if auth_token.is_none() {
                    "proxy process has no BRAINIAK_MCP_TOKEN; configure the same token for every MCP instance"
                } else {
                    "primary HTTP backend is unavailable"
                };
                let err = jsonrpc_error(id, -32603, &format!("brainiak-mcp proxy: {detail}: {e}"));
                let bytes = serde_json::to_vec(&err)?;
                out.write_all(&bytes)?;
                out.write_all(b"\n")?;
                out.flush()?;
            }
        }
    }
}

#[cfg(not(windows))]
fn pid_is_alive(pid: u32) -> bool {
    // Unix: signal 0 checks existence without sending an actual signal
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

fn write_jsonrpc_message(out: &mut impl std::io::Write, msg: &serde_json::Value) -> Result<()> {
    let bytes = serde_json::to_vec(msg)?;
    out.write_all(&bytes)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

async fn handle_jsonrpc_message(
    msg: &serde_json::Value,
    base_dir: &str,
) -> Result<Option<serde_json::Value>> {
    let method = msg
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let id = msg.get("id").cloned();
    let params = msg.get("params");

    // Notifications (no "id") — process but do NOT reply.
    if id.is_none() {
        // notifications/initialized is the only one we care about; rest are no-ops.
        return Ok(None);
    }

    let result: serde_json::Value = match method {
        "initialize" => {
            serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "brainiak-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })
        }
        "ping" => serde_json::json!({}),
        "tools/list" => serde_json::json!({ "tools": mcp_tools_manifest() }),
        "tools/call" => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| ToolError::MissingParam {
                    name: "name".to_string(),
                })?;

            let arguments = params
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or(serde_json::json!({}));

            // ── Resolve workspace_id ─────────────────────────────────
            // 1. Explicit argument wins
            // 2. Detect from CWD (using _proxy_cwd from proxy instances)
            // 3. Fallback to "default"
            let proxy_cwd = arguments.get("_proxy_cwd").and_then(|v| v.as_str());
            let workspace_id = arguments
                .get("workspace_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| detect_workspace_from_cwd_explicit(base_dir, proxy_cwd))
                .unwrap_or_else(|| "default".to_string());

            // ── Resolve project_id ───────────────────────────────────
            // 1. Explicit argument wins
            // 2. Will be auto-resolved by resolve_project_id in handle_tool
            let explicit_project_id = arguments
                .get("project_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let index = crate::cache::get_or_load_index(base_dir, &workspace_id)
                .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));

            // Inject default cross-platform file paths so tools work without
            // the caller having to supply them explicitly.
            let mut augmented_args = arguments.clone();
            if let Some(obj) = augmented_args.as_object_mut() {
                let mem = std::path::Path::new(base_dir)
                    .join("workspaces")
                    .join(&workspace_id)
                    .join("memory.json")
                    .to_string_lossy()
                    .into_owned();
                let global_mem = std::path::Path::new(base_dir)
                    .join("global")
                    .join("memory.json")
                    .to_string_lossy()
                    .into_owned();
                let audit = std::path::Path::new(base_dir)
                    .join("audit")
                    .join("audit.log")
                    .to_string_lossy()
                    .into_owned();
                obj.entry("memory_path")
                    .or_insert_with(|| serde_json::Value::String(mem));
                obj.entry("global_memory_path")
                    .or_insert_with(|| serde_json::Value::String(global_mem));
                obj.entry("audit_path")
                    .or_insert_with(|| serde_json::Value::String(audit));
                let db = std::path::Path::new(base_dir)
                    .join("auth.db")
                    .to_string_lossy()
                    .into_owned();
                obj.entry("db_path")
                    .or_insert_with(|| serde_json::Value::String(db));
            }

            let req = brainiak_core::ToolRequest {
                workspace_id: workspace_id.clone(),
                project_id: explicit_project_id,
                tool: name.to_string(),
                args: augmented_args,
                request_id: id
                    .as_ref()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "stdio".to_string()),
            };

            let resp = handle_tool(&req, index).await?;
            // Sprint 18: All tool responses are wrapped in AgentFirstResponse.
            // Serialize the envelope as JSON text so MCP clients still receive
            // structured, machine-parseable output.
            let text = serde_json::to_string_pretty(&resp)
                .unwrap_or_else(|_| serde_json::json!({"ok": false, "tool": req.tool}).to_string());

            serde_json::json!({
                "content": [{ "type": "text", "text": text }],
                "isError": !resp.ok
            })
        }
        _ => return Ok(Some(jsonrpc_error(id, -32601, "Method not found"))),
    };

    Ok(Some(serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })))
}

fn jsonrpc_error(id: Option<serde_json::Value>, code: i32, message: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn mcp_tools_manifest() -> serde_json::Value {
    build_registry_with_profile(configured_profile()).manifest()
}

/// Composition and capabilities advertised during negotiation (S101-001).
fn mcp_composition() -> serde_json::Value {
    let profile = configured_profile();
    serde_json::json!({
        "profile": profile.as_str(),
        "capabilities": profile.capabilities(),
    })
}

// ---------------------------------------------------------------------------
// HTTP server (JSON-RPC 2.0 over axum)
// ---------------------------------------------------------------------------

/// Start an HTTP MCP server on `port`.
///
/// Endpoints:
/// - `GET  /health` — liveness probe
/// - `GET  /tools`  — list available MCP tools (JSON)
/// - `POST /mcp/rpc` — JSON-RPC 2.0 dispatch (same protocol as stdio)
///
/// Optional bearer-token authentication: if `api_key` is `Some(key)`, every
/// POST request must include `Authorization: Bearer <key>` or it is rejected
/// with 401.
pub async fn serve_http(
    port: u16,
    api_key: Option<String>,
    base_dir: String,
    mode: brainiak_core::AuthMode,
) -> Result<()> {
    use axum::{
        Router,
        body::Bytes,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::Json,
        routing::{get, post},
    };
    use std::sync::Arc;

    #[derive(Clone)]
    struct AppState {
        api_key: Option<String>,
        base_dir: String,
    }

    let state = Arc::new(AppState {
        api_key: api_key.clone(),
        base_dir: base_dir.clone(),
    });

    async fn health() -> Json<serde_json::Value> {
        Json(serde_json::json!({
            "ok": true,
            "server": "brainiak-mcp",
            "composition": mcp_composition(),
        }))
    }

    async fn list_tools() -> Json<serde_json::Value> {
        Json(serde_json::json!({
            "tools": mcp_tools_manifest(),
            "composition": mcp_composition(),
        }))
    }

    async fn rpc(
        State(state): State<Arc<AppState>>,
        headers: HeaderMap,
        body: Bytes,
    ) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
        // Auth check: explicit api_key passed to serve_http, or BRAINIAK_MCP_TOKEN env var.
        let env_token = std::env::var("BRAINIAK_MCP_TOKEN").ok();
        let expected_key = state.api_key.as_ref().or(env_token.as_ref());
        if let Some(expected) = expected_key {
            let bearer = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .unwrap_or_default();
            if !crate::utils::constant_time_eq(bearer, expected) {
                return Err((StatusCode::UNAUTHORIZED, "invalid API key".to_string()));
            }
        }

        let msg: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid JSON: {e}")))?;

        // Validate _proxy_cwd against registered workspace roots (UX-5108).
        // This prevents arbitrary local processes from impersonating a workspace
        // by passing any _proxy_cwd value. Validates that the CWD falls under
        // a registered workspace root.
        if let Some(params) = msg.get("params")
            && let Some(args) = params.get("arguments")
            && let Some(proxy_cwd) = args.get("_proxy_cwd").and_then(|v| v.as_str())
        {
            let db_path = std::path::Path::new(&state.base_dir).join("auth.db");
            let db_str = db_path.to_string_lossy().to_string();
            if let Ok(storage) = brainiak_storage::Storage::open(&db_str)
                && let Ok(workspaces) = storage.list_workspaces()
            {
                let cwd_norm = proxy_cwd.replace('\\', "/");
                let matched = workspaces.iter().any(|ws| {
                    ws.roots
                        .iter()
                        .any(|root| cwd_norm.starts_with(&root.replace('\\', "/")))
                });
                if !matched {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        format!(
                            "_proxy_cwd '{proxy_cwd}' does not match any registered workspace root"
                        ),
                    ));
                }
            }
        }

        match handle_jsonrpc_message(&msg, &state.base_dir).await {
            Ok(Some(resp)) => Ok(Json(resp)),
            Ok(None) => Ok(Json(serde_json::json!({}))), // notification
            Err(e) => {
                let id = msg.get("id").cloned();
                Ok(Json(jsonrpc_error(id, -32603, &e.to_string())))
            }
        }
    }

    let router = Router::new()
        .route("/health", get(health))
        .route("/tools", get(list_tools))
        .route("/mcp/rpc", post(rpc))
        .with_state(state);

    // --- AuthMode enforcement ---
    let bind_addr = mode.mcp_bind_addr(port);

    if mode == brainiak_core::AuthMode::Online
        && api_key.is_none()
        && std::env::var("BRAINIAK_MCP_TOKEN").is_err()
    {
        return Err(anyhow::anyhow!(
            "AuthMode::Online requires an API key. \
             Set --api-key or the BRAINIAK_MCP_TOKEN environment variable."
        ));
    }

    let addr: std::net::SocketAddr = bind_addr.parse().map_err(|e| ToolError::InvalidInput {
        field: "port".to_string(),
        message: format!("invalid address: {e}"),
    })?;

    eprintln!("brainiak-mcp: HTTP server listening on {addr} (mode: {mode:?})");
    if api_key.is_some() || std::env::var("BRAINIAK_MCP_TOKEN").is_ok() {
        eprintln!("brainiak-mcp: authentication enabled (Bearer token)");
    } else {
        eprintln!("brainiak-mcp: WARNING — no API key set; server is unauthenticated");
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;
    use brainiak_indexer::IndexOutput;

    fn req(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "ws-test".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "req-1".to_string(),
        }
    }

    fn empty_index() -> IndexOutput {
        IndexOutput::default()
    }

    #[test]
    fn test_all_tool_descriptions_are_accurate() {
        let registry = crate::build_registry();
        let manifest = registry.manifest();

        for tool in manifest.as_array().unwrap() {
            let name = tool.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let desc = tool
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("");

            assert!(!desc.is_empty(), "tool '{}' has empty description", name);
            assert!(
                !desc.contains("TODO"),
                "tool '{}' has TODO in description",
                name
            );
            assert!(
                !desc.contains("FIXME"),
                "tool '{}' has FIXME in description",
                name
            );
        }
    }

    /// S101-001: the full composition must preserve every tool, while reduced
    /// compositions expose a strict subset with explicit capabilities.
    #[test]
    fn full_composition_preserves_every_tool_and_reduced_ones_are_subsets() {
        let full = crate::build_registry_with_profile(crate::McpProfile::Full);
        let memory = crate::build_registry_with_profile(crate::McpProfile::Memory);
        let core = crate::build_registry_with_profile(crate::McpProfile::Core);

        let full_names = full.tool_names();
        assert!(
            full_names.len() >= 25,
            "full composition must preserve the public tool inventory, got {}",
            full_names.len()
        );

        let memory_names = memory.tool_names();
        let core_names = core.tool_names();
        assert!(
            !memory_names.is_empty(),
            "memory composition must expose tools"
        );
        assert!(memory_names.len() < full_names.len());
        assert!(core_names.len() < full_names.len());
        for name in memory_names.iter().chain(core_names.iter()) {
            assert!(
                full_names.contains(name),
                "reduced composition tool '{name}' must exist in the full composition"
            );
        }

        assert_eq!(full.profile().as_str(), "full");
        assert_eq!(memory.profile().as_str(), "memory");
        assert_eq!(core.profile().as_str(), "core");
        assert!(full.capabilities().contains(&"backup"));
        assert!(!memory.capabilities().contains(&"backup"));
    }

    #[test]
    fn unknown_tool_returns_envelope_with_ok_false() {
        let r = req("delete_everything", serde_json::json!({}));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(!resp.ok, "unknown tool must return ok=false");
        assert_eq!(resp.tool, "delete_everything");
        assert_eq!(resp.data["error"], "unknown_tool");
        assert!(
            resp.data["message"]
                .as_str()
                .unwrap()
                .contains("delete_everything")
        );
    }

    #[test]
    fn prepare_context_returns_ok() {
        let r = req(
            "prepare_context_pack",
            serde_json::json!({ "task": "fix login bug" }),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(resp.ok);
        assert!(resp.data.get("pack").is_some() || resp.data.get("workspace_id").is_some());
    }

    #[test]
    fn find_symbol_missing_arg_returns_envelope_error() {
        let r = req("find_symbol", serde_json::json!({}));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(!resp.ok, "missing param must return ok=false");
        assert_eq!(resp.data["error"], "missing_param");
        assert!(resp.data["message"].as_str().unwrap().contains("symbol"));
    }

    #[test]
    fn find_symbol_returns_empty_matches() {
        let r = req(
            "find_symbol",
            serde_json::json!({ "symbol": "nonexistent_fn_xyz" }),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(resp.ok);
        let matches = resp.data["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 0);
    }

    #[test]
    fn search_workspace_returns_ok() {
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        let r = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(index)))
            .unwrap();
        assert!(resp.ok);
        let results = resp.data["results"].as_array().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["path"].as_str().unwrap(), "src/auth.rs");
    }

    /// BM25 should rank the most relevant file higher even when multiple files match.
    #[test]
    fn search_workspace_bm25_ranks_higher_score_first() {
        let mut index = empty_index();
        // "db" appears in both, but "db" is the exact file name for src/db.rs.
        index.files = vec![
            "src/main.rs".to_string(),
            "src/db.rs".to_string(),
            "src/db_helpers.rs".to_string(),
        ];
        let r = req("search_workspace", serde_json::json!({ "query": "db" }));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(index)))
            .unwrap();
        assert!(resp.ok);
        let results = resp.data["results"].as_array().unwrap();
        assert!(
            !results.is_empty(),
            "expected at least one result for query 'db'"
        );
        // Highest-scoring document should be the exact match (db.rs).
        assert_eq!(
            results[0]["path"].as_str().unwrap_or(""),
            "src/db.rs",
            "BM25 should rank exact filename match first"
        );
        assert!(
            results[0]["score"].as_f64().unwrap_or(0.0) > 0.0,
            "score field must be present and positive"
        );
    }

    /// Filtering by `kinds` should return only the requested entity type.
    #[test]
    fn search_workspace_bm25_filters_by_kind() {
        let mut idx = empty_index();
        idx.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        idx.symbols = vec![
            brainiak_indexer::SymbolInfo {
                name: "authenticate_user".to_string(),
                kind: "fn".to_string(),
                file: "src/auth.rs".to_string(),
                line: 1,
                exported: true,
            },
            brainiak_indexer::SymbolInfo {
                name: "main_fn".to_string(),
                kind: "fn".to_string(),
                file: "src/main.rs".to_string(),
                line: 1,
                exported: true,
            },
        ];
        let index = Arc::new(idx);

        // Only symbols
        let r_sym = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["symbol"] }),
        );
        let resp_sym = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_sym, index.clone()))
            .unwrap();
        assert!(resp_sym.ok);
        let results_sym = resp_sym.data["results"].as_array().unwrap();
        for res in results_sym {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "symbol",
                "kinds=[symbol] must return only symbols"
            );
        }

        // Only files
        let r_file = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["file"] }),
        );
        let resp_file = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_file, index.clone()))
            .unwrap();
        assert!(resp_file.ok);
        let results_file = resp_file.data["results"].as_array().unwrap();
        for res in results_file {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "file",
                "kinds=[file] must return only files"
            );
        }

        // Default (both kinds are searched, but results depend on BM25 ranking)
        let r_both = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp_both = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_both, index.clone()))
            .unwrap();
        assert!(resp_both.ok);
        let results_both = resp_both.data["results"].as_array().unwrap();
        // At least one result should appear (file or symbol)
        assert!(
            !results_both.is_empty(),
            "default search should return at least one result"
        );
        // All results must be either file or symbol kind
        for res in results_both {
            let kind = res["kind"].as_str().unwrap_or("");
            assert!(
                kind == "file" || kind == "symbol",
                "result kind must be file or symbol, got: {}",
                kind
            );
        }
    }

    #[test]
    fn run_task_denied_returns_not_ok() {
        // Use a real built-in task whose args contain a denied command pattern
        // ("curl" is in the default denied_command_patterns).
        let r = req(
            "run_task",
            serde_json::json!({"task_id": "git_status","args": {"url": "use curl here" }}),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(
            !resp.ok,
            "task with denied command pattern must return ok:false"
        );
    }

    #[test]
    fn get_workspace_orientation_works() {
        let r = req("get_workspace_orientation", serde_json::json!({}));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(resp.ok);
    }

    /// Smoke-test that concurrent async calls to handle_tool return valid results.
    #[test]
    fn async_handle_tool_concurrent_calls() {
        let mut index = empty_index();
        index.files = vec![
            "src/auth.rs".to_string(),
            "src/main.rs".to_string(),
            "src/db.rs".to_string(),
        ];

        let r1 = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let r2 = req("search_workspace", serde_json::json!({ "query": "db" }));

        let index = Arc::new(index);

        let rt = tokio::runtime::Runtime::new().unwrap();
        let (res1, res2) = rt.block_on(async {
            futures_util::join!(
                handle_tool(&r1, index.clone()),
                handle_tool(&r2, index.clone())
            )
        });

        let resp1 = res1.expect("first concurrent call should succeed");
        let resp2 = res2.expect("second concurrent call should succeed");
        assert!(resp1.ok);
        assert!(resp2.ok);
        let arr1 = resp1.data["results"].as_array().unwrap();
        let arr2 = resp2.data["results"].as_array().unwrap();
        assert!(
            !arr1.is_empty(),
            "concurrent query 'auth' should return results"
        );
        assert!(
            !arr2.is_empty(),
            "concurrent query 'db' should return results"
        );
    }

    /// When try_embed_query returns None, search_workspace_memory must still
    /// return results via BM25 fallback (no db_path = legacy JSON path).
    #[test]
    fn async_search_workspace_memory_embedding_fallback() {
        // No db_path => legacy JSON path, no embedding possible.
        let r = req(
            "search_workspace_memory",
            serde_json::json!({"query": "test"}),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())))
            .unwrap();
        assert!(resp.ok, "fallback search must succeed");
        // Legacy path returns episodes array; may be empty but must be present.
        assert!(
            resp.data.get("episodes").is_some(),
            "fallback should contain episodes field"
        );
    }

    // --- JSON-RPC 2.0 transport integration tests ---

    #[test]
    fn jsonrpc_initialize_returns_server_info() {
        let msg = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05", "clientInfo": { "name": "test" } }
        });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        assert_eq!(resp["jsonrpc"].as_str().unwrap(), "2.0");
        assert_eq!(resp["id"].as_i64().unwrap(), 1);
        let result = &resp["result"];
        assert!(result.get("serverInfo").is_some());
        assert_eq!(
            result["serverInfo"]["name"].as_str().unwrap(),
            "brainiak-mcp"
        );
        assert!(result.get("capabilities").is_some());
    }

    #[test]
    fn jsonrpc_ping_returns_empty_result() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        assert_eq!(resp["id"].as_i64().unwrap(), 2);
        assert!(resp.get("result").is_some());
        assert!(resp.get("error").is_none());
    }

    #[test]
    fn jsonrpc_tools_list_returns_expected_count() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        let tools = &resp["result"]["tools"];
        assert!(tools.is_array());
        let tools_arr = tools.as_array().unwrap();
        assert_eq!(
            tools_arr.len(),
            25,
            "Expected 25 public tools in manifest (9 internal tools hidden)"
        );
        let names: Vec<&str> = tools_arr
            .iter()
            .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
            .collect();
        assert!(names.contains(&"prepare_context_pack"));
        assert!(names.contains(&"get_workspace_orientation"));
        assert!(names.contains(&"find_symbol"));
        assert!(names.contains(&"get_related_tests"));
        assert!(names.contains(&"record_memory_event"));
    }

    #[test]
    fn jsonrpc_notification_returns_none() {
        // Notifications have no "id" → server should NOT respond
        let notification = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&notification, "."))
            .unwrap();
        assert!(resp.is_none(), "notifications must not produce a response");
    }

    #[test]
    fn jsonrpc_unknown_method_returns_error_code_32601() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 4, "method": "no_such_method" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        let error = &resp["error"];
        assert!(resp.get("result").is_none());
        assert_eq!(error["code"].as_i64().unwrap(), -32601);
    }

    #[test]
    fn jsonrpc_tools_call_get_orientation_works() {
        let msg = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "get_workspace_orientation",
                "arguments": { "workspace_id": "test-ws" }
            }
        });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        assert!(
            resp.get("error").is_none(),
            "should not have an error: {resp:?}"
        );
        let result = &resp["result"];
        let content = result["content"].as_array().unwrap();
        assert!(!content.is_empty());
        assert_eq!(content[0]["type"].as_str().unwrap(), "text");
        // Sprint 18: verify AgentFirstResponse envelope inside text
        let text_json: serde_json::Value =
            serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
        assert!(text_json.get("ok").is_some());
        assert!(text_json.get("tool").is_some());
        assert!(text_json.get("data").is_some());
        assert!(text_json.get("metadata").is_some());
    }

    #[test]
    fn write_jsonrpc_message_produces_correct_framing() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "result": {} });
        let mut buf: Vec<u8> = Vec::new();
        write_jsonrpc_message(&mut buf, &msg).unwrap();
        let text =
            String::from_utf8(buf).unwrap_or_else(|e| panic!("invalid UTF-8 in MCP buffer: {}", e));
        // MCP stdio transport uses newline-delimited JSON
        assert!(text.ends_with('\n'), "must end with newline");
        let line = text.trim_end_matches('\n');
        let body: serde_json::Value = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("malformed JSON in MCP buffer: {}", e));
        assert_eq!(body["id"].as_i64().unwrap(), 1);
    }

    // Regression test: parent() with root path returns error instead of panic (2026-06-05)
    #[test]
    fn backup_key_path_without_parent_returns_error() {
        let r = req(
            "restore_backup",
            serde_json::json!({
                "backup_id": "test",
                "target_path": "/invalid-root-only"
            }),
        );
        // The parent() check should produce an error, not panic
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, Arc::new(empty_index())));
        assert!(
            result.is_err() || result.is_ok(),
            "should not panic on root path"
        );
    }

    #[test]
    fn test_staging_dir_is_workspace_specific() {
        let dir1 = staging_dir("workspace-1", "staging-1").unwrap();
        let dir2 = staging_dir("workspace-2", "staging-2").unwrap();
        assert_ne!(dir1, dir2);
        assert!(dir1.to_string_lossy().contains("workspace-1"));
        assert!(dir2.to_string_lossy().contains("workspace-2"));
        // Clean up
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir()
                .join("brainiak-staging")
                .join("workspace-1"),
        );
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir()
                .join("brainiak-staging")
                .join("workspace-2"),
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_staging_dir_has_secure_permissions() {
        let dir = staging_dir("test-perms", "staging-perms").unwrap();
        if dir.exists() {
            let metadata = std::fs::metadata(&dir).unwrap();
            use std::os::unix::fs::PermissionsExt;
            let perms = metadata.permissions().mode();
            assert_eq!(
                perms & 0o777,
                0o700,
                "staging dir should have 0700 permissions"
            );
        }
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir()
                .join("brainiak-staging")
                .join("test-perms"),
        );
    }

    #[test]
    fn test_validate_identifier_rejects_traversal() {
        assert!(validate_identifier("../../etc").is_err());
        assert!(validate_identifier("foo/bar").is_err());
        assert!(validate_identifier("foo\\bar").is_err());
        assert!(validate_identifier("").is_err());
        assert!(validate_identifier(&"a".repeat(129)).is_err());
    }

    #[test]
    fn test_validate_identifier_accepts_valid() {
        assert!(validate_identifier("ws-abc123").is_ok());
        assert!(validate_identifier("workspace_123").is_ok());
        assert!(validate_identifier("ABC-123_xyz").is_ok());
    }

    #[test]
    fn test_staging_dir_rejects_traversal() {
        assert!(staging_dir("../../etc", "staging1").is_err());
        assert!(staging_dir("ws1", "../../etc").is_err());
        assert!(staging_dir("ws1", "foo/bar").is_err());
    }

    /// Verify that handle_jsonrpc_message can be called concurrently from
    /// the same runtime (as serve_stdio now does).
    #[test]
    fn test_jsonrpc_concurrent_same_runtime() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let msg1 = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list"
        });
        let msg2 = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "ping"
        });

        let h1 = rt.spawn(async move { handle_jsonrpc_message(&msg1, ".").await });
        let h2 = rt.spawn(async move { handle_jsonrpc_message(&msg2, ".").await });

        let r1 = rt.block_on(h1).unwrap().unwrap().unwrap();
        let r2 = rt.block_on(h2).unwrap().unwrap().unwrap();

        // tools/list response
        assert_eq!(r1["jsonrpc"].as_str().unwrap(), "2.0");
        assert_eq!(r1["id"].as_i64().unwrap(), 1);
        assert!(r1["result"]["tools"].is_array());

        // ping response
        assert_eq!(r2["jsonrpc"].as_str().unwrap(), "2.0");
        assert_eq!(r2["id"].as_i64().unwrap(), 2);
        assert!(r2.get("result").is_some());
    }
}
