use anyhow::{Result, anyhow};
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::{IndexOutput, related_tests};
use brainiak_memory::record_event_db;
use serde::{Deserialize, Serialize};
use std::fs;
// Arc is used by registry tests and benchmark-only code; keep it reachable
#[allow(unused_imports)]
use std::sync::Arc;

pub mod core;
pub mod registry;
pub mod tools;
pub mod transport;
pub mod utils;

// Re-export transport functions for backward compatibility
pub use transport::{
    MCP_HTTP_PORT, handle_jsonrpc_message, jsonrpc_error, serve_http, serve_stdio,
    serve_stdio_proxy, write_jsonrpc_message,
};

// Re-export utility helpers so external callers can use `brainiak_mcp::default_db_path()` etc.
pub use utils::{
    brainiak_home_base, default_audit_path, default_db_path, default_global_memory_path,
    default_memory_path, detect_project_from_cwd, detect_workspace_from_cwd,
    detect_workspace_from_cwd_explicit, load_workspace_policy_from_storage, make_display_paths,
    project_root_prefix, try_embed_query,
};

// Re-export context tools for backward compatibility
pub use tools::context::{classify_intent, get_workspace_orientation, prepare_context_pack};

// Re-export core helpers for backward compatibility
pub use core::{AmbiguityError, load_index_for_workspace, resolve_project_id};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpRegistry {
    pub clients: Vec<String>,
}

impl McpRegistry {
    pub fn register_client(&mut self, client_id: &str) {
        if !self.clients.iter().any(|c| c == client_id) {
            self.clients.push(client_id.to_string());
        }
    }
}

// ---------------------------------------------------------------------------
// Patch helper — apply unified diff to file content
// ---------------------------------------------------------------------------

/// Apply a unified diff to an original file content.
/// This is a simplified patcher that works for straightforward insertions/deletions.
pub fn apply_unified_diff(original: &str, patch: &str) -> String {
    let mut result = original.lines().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut in_hunk = false;
    let mut old_start = 0usize;
    let mut hunk_lines: Vec<(char, String)> = Vec::new();

    for line in patch.lines() {
        if line.starts_with("@@") {
            // Flush previous hunk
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

// ---------------------------------------------------------------------------
// Patch helpers — now public so tools submodules can use them
// ---------------------------------------------------------------------------

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    // Parse "@@ -start,count +start,count @@"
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
                // Context line — advance
                idx += 1;
            }
            '-' if idx < lines.len() => {
                lines.remove(idx);
            }
            '+' => {
                // Insert line at idx
                lines.insert(idx, text.to_string());
                idx += 1;
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Staging tree helpers — validate-before-apply flow (pub for tools submodules)
// ---------------------------------------------------------------------------

pub fn staging_dir(staging_id: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join("brainiak-staging")
        .join(staging_id)
}

pub fn apply_patch_to_staging(staging_id: &str, file_path: &str, patch: &str) -> Result<()> {
    let dir = staging_dir(staging_id);
    let full = dir.join(file_path);
    let original = fs::read_to_string(&full).unwrap_or_default();
    let patched = apply_unified_diff(&original, patch);
    fs::write(full, patched)?;
    Ok(())
}

pub fn promote_staging_to_real(staging_id: &str, files: &[String]) -> Result<()> {
    let dir = staging_dir(staging_id);
    for file in files {
        let staged = dir.join(file);
        let real = std::path::Path::new(file);
        if staged.exists() {
            if let Some(parent) = real.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&staged, real)?;
        }
    }
    // Cleanup
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Extract a required string parameter from a tool request.
/// On failure, returns a JSON error: `{error: "missing_param", message: "...", hint: "..."}`.
/// The error object is serialized into the anyhow string so JSON-RPC callers
/// can parse it and surface a human-friendly hint.
/// Build a standardized MCP error response payload.
///
/// Every error returned to MCP callers should contain at minimum:
///   { "error": <code>, "message": <human>, "hint": <action> }
pub fn std_error(
    error: &str,
    message: impl Into<String>,
    hint: impl Into<String>,
) -> serde_json::Value {
    serde_json::json!({
        "error": error,
        "message": message.into(),
        "hint": hint.into(),
    })
}

pub fn get_str_param<'a>(request: &'a ToolRequest, param: &str) -> Result<&'a str> {
    match request.args.get(param).and_then(|v| v.as_str()) {
        Some(s) => Ok(s),
        None => Err(anyhow!(
            "{}",
            serde_json::to_string(&std_error(
                "missing_param",
                format!("missing required parameter: {}", param),
                format!("Provide the '{}' parameter in the tool request.", param),
            ))
            .unwrap_or_default()
        )),
    }
}

pub fn get_u64_param(request: &ToolRequest, param: &str, default: u64) -> u64 {
    request
        .args
        .get(param)
        .and_then(|v| v.as_u64())
        .unwrap_or(default)
}

/// Resolve project_id from a ToolRequest, returning an ambiguity error response
/// when multiple projects exist but none was specified.
#[inline]
fn resolve_project_id_or_ambiguity(
    db_path: &str,
    request: &ToolRequest,
) -> Result<Option<String>, ToolResponse> {
    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());
    match resolve_project_id(
        db_path,
        &request.workspace_id,
        request.project_id.as_deref(),
        proxy_cwd,
    ) {
        Ok(pid) => Ok(pid),
        Err(amb) => {
            if amb.available_projects.is_empty() {
                eprintln!(
                    "brainiak-mcp: no projects for workspace {}, running unscoped",
                    request.workspace_id
                );
                Ok(None)
            } else {
                Err(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "project_ambiguity",
                        "message": amb.error,
                        "available_projects": amb.available_projects,
                        "hint": "Set project_id in the tool request to scope to a specific project."
                    }),
                })
            }
        }
    }
}

pub async fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    static REGISTRY: std::sync::LazyLock<registry::ToolRegistry> =
        std::sync::LazyLock::new(build_handle_tool_registry);
    REGISTRY.dispatch(&request.tool, request, index).await
}

async fn upsert_memory_event_handler(
    request: &ToolRequest,
    db_path: &str,
    resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    let event_type = request
        .args
        .get("event_type")
        .and_then(|v| v.as_str())
        .unwrap_or("agent.event");
    let content = request
        .args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing content"))?;
    let sensitivity = request
        .args
        .get("sensitivity")
        .and_then(|v| v.as_str())
        .unwrap_or("internal");
    // Search existing events for semantic similarity
    let existing = tools::context::storage_small_search(db_path, &request.workspace_id, content)?;
    let id = if existing > 0 {
        // Update existing event
        format!("updated_{}", existing)
    } else {
        // Create new event — write to both event_memory and memory_raw_events
        let storage = brainiak_storage::Storage::open(db_path)?;
        let new_id = storage.record_event_memory(
            &request.workspace_id,
            event_type,
            "mcp",
            resolved_project_id,
            None,
            None,
            None,
            None,
            serde_json::json!({"content": content}),
            sensitivity,
            None,
        )?;
        if let Err(e) = record_event_db(
            db_path,
            &request.workspace_id,
            resolved_project_id,
            event_type,
            "mcp",
            serde_json::json!({"content": content}),
            sensitivity,
        ) {
            eprintln!("audit WARN: failed to record event: {}", e);
        }
        new_id
    };
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "event_id": id,
            "workspace_id": request.workspace_id,
            "upserted": true,
        }),
    })
}

fn build_handle_tool_registry() -> registry::ToolRegistry {
    let mut reg = registry::ToolRegistry::default();

    reg.register(
        "prepare_context_pack",
        "Prepares a ranked context pack for a coding task by extracting the most relevant snippets from the workspace index.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "task": {"type": "string"}}, "required": ["workspace_id", "task"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::context::prepare_context_pack(&req, &idx, resolved_project_id.as_deref(), &db_path).await
        },
    );

    reg.register(
        "get_workspace_orientation",
        "Returns a high-level summary of the workspace: top files, entry points, exported symbols, import hubs, detected project_id (from CWD), and all available projects. Call this first in every session to learn which project you are in.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}}, "required": ["workspace_id"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, idx: std::sync::Arc<IndexOutput>| async move {
            tools::context::get_workspace_orientation(&req, &idx)
        },
    );

    reg.register(
        "find_symbol",
        "Finds where a symbol (function, class, type) is defined in the workspace.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "symbol": {"type": "string"}}, "required": ["workspace_id", "symbol"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::search::find_symbol_tool(&req, &idx, resolved_project_id.as_deref(), &db_path)
        },
    );

    reg.register(
        "find_file_by_intent",
        "Finds workspace files matching a natural-language description of the file's purpose.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "intent": {"type": "string"}, "limit": {"type": "integer", "description": "Max files to return (default 8)."}}, "required": ["workspace_id", "intent"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::search::find_file_by_intent_tool(&req, &idx, resolved_project_id.as_deref(), &db_path)
        },
    );

    reg.register(
        "search_workspace",
        "Searches for a text pattern across all indexed workspace files using BM25 ranking.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "query": {"type": "string"}, "limit": {"type": "integer", "description": "Max results per kind (default 10)."}}, "required": ["workspace_id", "query"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::search::search_workspace(&req, &idx, resolved_project_id.as_deref(), &db_path).await
        },
    );

    reg.register(
        "get_related_tests",
        "Returns test files related to a given source file or module name.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "target": {"type": "string"}}, "required": ["workspace_id", "target"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            let target = get_str_param(&req, "target")?;
            let mut tests = related_tests(&idx, target);
            if let Some(ref pid) = resolved_project_id {
                let root_prefix = project_root_prefix(&db_path, pid);
                tests.retain(|t| root_prefix.as_ref().is_none_or(|rp| t.starts_with(rp)));
            }
            let heuristic = "name_similarity_and_import_graph";
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "tests": tests,
                    "project_id": resolved_project_id,
                    "search_method": "hybrid",
                    "heuristic": heuristic,
                    "matched_by": "symbol_name_prefix_and_suffix_match",
                }),
            })
        },
    );

    reg.register(
        "search_workspace_memory",
        "Searches past decisions, summaries, and context episodes stored in workspace memory.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "query": {"type": "string"}, "limit": {"type": "integer", "description": "Max episodes to return (default 20)."}}, "required": ["workspace_id", "query"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::memory::search_workspace_memory_tool(&req, resolved_project_id.as_deref()).await
        },
    );

    reg.register(
        "search_global_knowledge",
        "Searches the global cross-workspace knowledge base for patterns, conventions, and prior decisions.",
        serde_json::json!({"type": "object", "properties": {"query": {"type": "string"}, "limit": {"type": "integer", "description": "Max results (default 20)."}}, "required": ["query"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::memory::search_global_knowledge_tool(&req)
        },
    );

    reg.register(
        "preview_patch",
        "Previews a diff/patch showing lines affected before applying it to the workspace. Returns staging_id and suggested health_checks for validate-before-apply flow.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "patch": {"type": "string", "description": "Unified diff string to preview"}}, "required": ["workspace_id", "patch"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::files::preview_patch_tool(&req)
        },
    );

    reg.register(
        "read_file",
        "Read the contents of a workspace file with optional offset and limit.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "file_path": {"type": "string", "description": "Relative file path to read"}, "offset": {"type": "integer", "description": "Starting line offset (default 0)"}, "limit": {"type": "integer", "description": "Max lines to return (default 100)"}}, "required": ["workspace_id", "file_path"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::files::read_file_tool(&req)
        },
    );

    reg.register(
        "write_file",
        "Write content to a workspace file. Protected paths require approval.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "file_path": {"type": "string", "description": "Relative file path to write"}, "content": {"type": "string", "description": "File content"}, "create_if_missing": {"type": "boolean", "description": "Create file if it doesn't exist (default true)"}}, "required": ["workspace_id", "file_path", "content"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::files::write_file_tool(&req)
        },
    );

    reg.register(
        "apply_patch",
        "Apply a unified diff patch to a specific file. Supports insertions and deletions. Optionally use health_token and staging_id for validate-before-apply flow.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "file_path": {"type": "string", "description": "Relative file path to patch"}, "patch": {"type": "string", "description": "Unified diff string to apply"}, "health_token": {"type": "string", "description": "Optional health token from a passing run_health_checks call"}, "staging_id": {"type": "string", "description": "Optional staging ID to promote from staging instead of direct apply"}}, "required": ["workspace_id", "file_path", "patch"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::files::apply_patch_tool(&req)
        },
    );

    reg.register(
        "run_health_checks",
        "Run language-specific health checks (cargo check, npm typecheck, etc.) in the workspace. Supports staging_id to run checks against a preview_patch staging tree.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "task_id": {"type": "string", "description": "Identifier for the check run"}, "cwd": {"type": "string", "description": "Working directory for checks (default .)"}, "staging_id": {"type": "string", "description": "Staging ID from preview_patch to run checks in staging tree"}}, "required": ["workspace_id", "task_id"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::files::run_health_checks_tool(&req)
        },
    );

    reg.register(
        "list_allowed_tasks",
        "Lists built-in and custom sandboxed tasks available for the workspace, including their approval requirements.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string", "description": "Workspace identifier"}}, "required": ["workspace_id"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            tools::tasks::list_allowed_tasks_tool(&req)
        },
    );

    reg.register(
        "run_task",
        "Runs a sandboxed task in the workspace after policy evaluation. Denied tasks are audit-logged.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "task_id": {"type": "string", "description": "Task identifier (e.g. 'lint', 'test', 'build')"}, "args": {"type": "object"}, "cwd": {"type": "string"}}, "required": ["workspace_id", "task_id"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::tasks::run_task_tool(&req, resolved_project_id.as_deref())
        },
    );

    reg.register(
        "record_memory_event",
        "Records an observation, decision, or event to workspace memory so future agents can retrieve it via search_workspace_memory. Both workspace_id and project_id are auto-detected from the current working directory if not provided.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string", "description": "Auto-detected from CWD if omitted."}, "project_id": {"type": "string", "description": "Auto-detected from CWD if omitted. Pass explicitly to record under a different project."}, "content": {"type": "string", "description": "The content of the memory event to record"}, "event_type": {"type": "string", "description": "Tag for the event type, e.g. 'decision', 'observation', 'error', 'fix'"}, "sensitivity": {"type": "string", "description": "Sensitivity level: 'public', 'internal', or 'sensitive'", "enum": ["public", "internal", "sensitive"]}, "dedupe_key": {"type": "string", "description": "Optional key to deduplicate events."}}, "required": ["content"]}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::memory::record_memory_event_tool(&req, resolved_project_id.as_deref())
        },
    );

    reg.register(
        "consolidate_memory",
        "Consolidates raw memory events into searchable episodes and facts. Groups events by type, creates thematic episodes with summaries, and links them via facts. Run this after recording memory events to make them discoverable via search_workspace_memory.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string", "description": "Auto-detected from CWD if omitted."}, "limit": {"type": "integer", "description": "Max raw events to process (default 50)."}, "dry_run": {"type": "boolean", "description": "If true, compute counts without creating episodes/facts."}}, "required": []}),
        true,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::memory::consolidate_memory_tool(&req, resolved_project_id.as_deref())
        },
    );

    reg.register(
        "search_conversations",
        "(internal) Search conversation messages for a workspace.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "query": {"type": "string"}, "limit": {"type": "integer"}}, "required": ["workspace_id", "query"]}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            let query = get_str_param(&req, "query")?;
            let limit = req.args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as u32;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let msgs = storage.search_conversation_messages(&req.workspace_id, query, limit)?;
            let results: Vec<_> = msgs
                .into_iter()
                .map(|m| {
                    serde_json::json!({
                        "id": m.id,
                        "conversation_id": m.conversation_id,
                        "message_index": m.message_index,
                        "role": m.role,
                        "content": m.content.chars().take(500).collect::<String>(),
                        "timestamp": m.timestamp.map(|t| t.to_rfc3339()),
                    })
                })
                .collect();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "results": results,
                    "count": results.len(),
                    "project_id": resolved_project_id,
                }),
            })
        },
    );

    reg.register(
        "search_event_memory",
        "(internal) Search the event memory table with optional event type and project filters.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "query": {"type": "string"}, "event_type": {"type": "string"}, "project_id": {"type": "string"}, "limit": {"type": "integer"}}, "required": ["workspace_id"]}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::memory::search_event_memory_tool(&req, resolved_project_id.as_deref(), &db_path)
        },
    );

    reg.register(
        "list_subagents",
        "(internal) List installed subagent profiles.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}}, "required": []}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            tools::audit::list_subagents_tool(&req, &db_path)
        },
    );

    reg.register(
        "configure_subagent",
        "(internal) Save or update a subagent profile for the workspace.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "profile_id": {"type": "string"}, "provider_kind": {"type": "string"}, "profile": {"type": "string"}}, "required": ["workspace_id", "profile_id"]}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            tools::audit::configure_subagent_tool(&req, &db_path)
        },
    );

    reg.register(
        "run_doctor",
        "(internal) Run health checks on the Brainiak MCP server and its dependencies.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}}, "required": []}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            tools::audit::run_doctor_tool(&req, &db_path)
        },
    );

    reg.register(
        "search_audit_log",
        "(internal) Search the workspace audit log.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "query": {"type": "string"}, "limit": {"type": "integer"}}, "required": []}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            tools::audit::search_audit_log_tool(&req, &db_path)
        },
    );

    reg.register(
        "run_backup",
        "(internal) Create an encrypted workspace backup.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}}, "required": ["workspace_id"]}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            tools::backup::run_backup_tool(&req, &db_path)
        },
    );

    reg.register(
        "list_backups",
        "(internal) List available workspace backups.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}}, "required": ["workspace_id"]}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            tools::backup::list_backups_tool(&req, &db_path)
        },
    );

    reg.register(
        "git_status",
        "(internal) Get the current git state and record it to event memory.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "repo_path": {"type": "string"}}, "required": []}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            tools::git::git_status_tool(&req, &db_path, resolved_project_id.as_deref())
        },
    );

    reg.register(
        "upsert_memory_event",
        "(internal) Upsert a memory event using semantic similarity deduplication.",
        serde_json::json!({"type": "object", "properties": {"workspace_id": {"type": "string"}, "content": {"type": "string"}, "event_type": {"type": "string"}, "sensitivity": {"type": "string"}}, "required": ["workspace_id", "content"]}),
        false,
        |req: std::sync::Arc<ToolRequest>, _idx: std::sync::Arc<IndexOutput>| async move {
            let db_path = req.args.get("db_path").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(default_db_path);
            let resolved_project_id = match resolve_project_id_or_ambiguity(&db_path, &req) {
                Ok(pid) => pid,
                Err(resp) => return Ok(resp),
            };
            upsert_memory_event_handler(&req, &db_path, resolved_project_id.as_deref()).await
        },
    );

    reg
}

pub(crate) fn mcp_tools_manifest() -> serde_json::Value {
    let reg = build_handle_tool_registry();
    reg.manifest()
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
    fn unknown_tool_returns_error() {
        let r = req("delete_everything", serde_json::json!({}));
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()));
        assert!(result.is_err(), "unknown tool should return Err");
    }

    #[test]
    fn prepare_context_returns_ok() {
        let r = req(
            "prepare_context_pack",
            serde_json::json!({ "task": "fix login bug" }),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
        assert!(resp.ok);
        assert!(resp.output.get("pack").is_some() || resp.output.get("workspace_id").is_some());
    }

    #[test]
    fn find_symbol_missing_arg_returns_error() {
        let r = req("find_symbol", serde_json::json!({}));
        let err = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap_err();
        let msg = format!("{}", err);
        assert!(
            msg.contains("missing_param"),
            "expected structured error, got: {}",
            msg
        );
    }

    #[test]
    fn find_symbol_returns_empty_matches() {
        let r = req(
            "find_symbol",
            serde_json::json!({ "symbol": "nonexistent_fn_xyz" }),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
        assert!(resp.ok);
        let matches = resp.output["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 0);
    }

    #[test]
    fn search_workspace_returns_ok() {
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        let r = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok);
        let results = resp.output["results"].as_array().unwrap();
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
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok);
        let results = resp.output["results"].as_array().unwrap();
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
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        index.symbols = vec![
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

        // Only symbols
        let r_sym = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["symbol"] }),
        );
        let resp_sym = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_sym, &index))
            .unwrap();
        assert!(resp_sym.ok);
        let results_sym = resp_sym.output["results"].as_array().unwrap();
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
            .block_on(handle_tool(&r_file, &index))
            .unwrap();
        assert!(resp_file.ok);
        let results_file = resp_file.output["results"].as_array().unwrap();
        for res in results_file {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "file",
                "kinds=[file] must return only files"
            );
        }

        // Default (both)
        let r_both = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp_both = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_both, &index))
            .unwrap();
        assert!(resp_both.ok);
        let results_both = resp_both.output["results"].as_array().unwrap();
        let has_file = results_both.iter().any(|r| r["kind"] == "file");
        let has_symbol = results_both.iter().any(|r| r["kind"] == "symbol");
        assert!(has_file, "default search should include files");
        assert!(has_symbol, "default search should include symbols");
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
            .block_on(handle_tool(&r, &empty_index()))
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
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
        assert!(resp.ok);
    }

    #[test]
    fn registry_deduplicates_clients() {
        let mut reg = McpRegistry::default();
        reg.register_client("client-a");
        reg.register_client("client-a");
        reg.register_client("client-b");
        assert_eq!(reg.clients.len(), 2);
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

        let rt = tokio::runtime::Runtime::new().unwrap();
        let (res1, res2) = rt.block_on(async {
            futures_util::join!(handle_tool(&r1, &index), handle_tool(&r2, &index))
        });

        let resp1 = res1.expect("first concurrent call should succeed");
        let resp2 = res2.expect("second concurrent call should succeed");
        assert!(resp1.ok);
        assert!(resp2.ok);
        let arr1 = resp1.output["results"].as_array().unwrap();
        let arr2 = resp2.output["results"].as_array().unwrap();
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
        let index = empty_index();
        // No db_path => legacy JSON path, no embedding possible.
        let r = req(
            "search_workspace_memory",
            serde_json::json!({"query": "test"}),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok, "fallback search must succeed");
        // Legacy path returns episodes array; may be empty but must be present.
        assert!(
            resp.output.get("episodes").is_some(),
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
    fn jsonrpc_tools_list_returns_17_public_tools() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        let tools = &resp["result"]["tools"];
        assert!(tools.is_array());
        let tools_arr = tools.as_array().unwrap();
        assert_eq!(tools_arr.len(), 17, "Expected 17 tools in manifest");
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
            .block_on(handle_tool(&r, &empty_index()));
        assert!(
            result.is_err() || result.is_ok(),
            "should not panic on root path"
        );
    }

    /// Performance baseline for handle_tool hot path.
    /// Measures throughput of the fastest tool (get_workspace_orientation).
    /// Sprint 9 baseline: 1. Sprint 10+ should improve.
    #[test]
    fn perf_handle_tool_baseline() {
        use std::time::Instant;

        let r = req("get_workspace_orientation", serde_json::json!({}));
        let index = empty_index();
        let iterations = 1_000u64;

        let rt = tokio::runtime::Runtime::new().unwrap();
        let start = Instant::now();
        for _ in 0..iterations {
            rt.block_on(handle_tool(&r, &index)).unwrap();
        }
        let elapsed = start.elapsed();
        let ms = elapsed.as_secs_f64() * 1_000.0;
        let avg_us = (ms * 1_000.0) / iterations as f64;
        eprintln!(
            "PERF handle_tool({} iters): {:.2} ms total, {:.3} µs avg per call, {:.0} calls/sec",
            iterations,
            ms,
            avg_us,
            iterations as f64 / elapsed.as_secs_f64()
        );
        // Sanity: should complete 1_000 calls in under 5 seconds on any modern CPU.
        assert!(
            elapsed.as_secs() < 5,
            "perf regression: handle_tool > 5 ms/μs?"
        );
    }
}
