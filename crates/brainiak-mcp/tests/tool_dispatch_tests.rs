//! Comprehensive per-tool dispatch and validation tests.
//!
//! These tests exercise every registered MCP tool to verify:
//! 1. Every tool can be dispatched (returns `Some`, not `None`).
//! 2. Every tool returns a well-formed `ToolResponse` (has `ok` and `output`).
//! 3. Tools with required params return structured errors when params are missing.
//! 4. The manifest is consistent: every public tool appears, every internal is hidden.
//! 5. Every manifest tool has a matching entry in `brainiak-tool-schema`.
//! 6. Handler count equals meta count (no orphan handlers or metadata).
//! 7. Batch dispatch works for parallel tool calls.
//! 8. Input schemas are valid JSON Schema objects.

mod common;

use brainiak_core::ToolResponse;
use brainiak_indexer::IndexOutput;
use brainiak_mcp::build_registry;
use brainiak_tool_schema::{TOOL_DEFINITIONS, find_tool};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Constants — the canonical list of all registered tools
// ---------------------------------------------------------------------------

/// All 25 public tools that should appear in the manifest.
const PUBLIC_TOOLS: &[&str] = &[
    "get_workspace_orientation",
    "search_workspace",
    "find_symbol",
    "find_file_by_intent",
    "get_related_tests",
    "find_symbol_references",
    "prepare_context_pack",
    "search_workspace_memory",
    "search_global_knowledge",
    "record_memory_event",
    "consolidate_memory",
    "outline_module",
    "replace_ast_node",
    "insert_class_method",
    "preview_patch",
    "read_file",
    "write_file",
    "apply_patch",
    "run_health_checks",
    "parse_compiler_output",
    "terminal_run",
    "terminal_output",
    "terminal_list",
    "terminal_stop",
    "list_subagents",
];

/// All 9 internal tools that should NOT appear in the manifest.
const INTERNAL_TOOLS: &[&str] = &[
    "search_event_memory",
    "upsert_memory_event",
    "run_doctor",
    "search_audit_log",
    "configure_subagent",
    "run_backup",
    "list_backups",
    "git_status",
    "search_conversations",
];

/// Combined list of all 34 tools (public + internal).
const ALL_TOOLS: &[&str] = &[
    // public
    "get_workspace_orientation",
    "search_workspace",
    "find_symbol",
    "find_file_by_intent",
    "get_related_tests",
    "find_symbol_references",
    "prepare_context_pack",
    "search_workspace_memory",
    "search_global_knowledge",
    "record_memory_event",
    "consolidate_memory",
    "outline_module",
    "replace_ast_node",
    "insert_class_method",
    "preview_patch",
    "read_file",
    "write_file",
    "apply_patch",
    "run_health_checks",
    "parse_compiler_output",
    "terminal_run",
    "terminal_output",
    "terminal_list",
    "terminal_stop",
    "list_subagents",
    // internal
    "search_event_memory",
    "upsert_memory_event",
    "run_doctor",
    "search_audit_log",
    "configure_subagent",
    "run_backup",
    "list_backups",
    "git_status",
    "search_conversations",
];

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

/// Dispatch a tool by name and return the result.
/// Panics if the tool is not registered (returns `None`).
async fn dispatch_tool(
    registry: &brainiak_mcp::ToolRegistry,
    tool_name: &str,
    args: serde_json::Value,
) -> Result<ToolResponse, anyhow::Error> {
    let request = common::make_tool_request(tool_name, args);
    let index = Arc::new(IndexOutput::default());
    registry
        .dispatch(
            tool_name,
            Arc::new(request),
            index,
            None,
            "test.db".to_string(),
        )
        .await
        .unwrap_or_else(|| {
            panic!("tool '{tool_name}' should be registered (dispatch returned None)")
        })
}

// ---------------------------------------------------------------------------
// 1. Registry completeness
// ---------------------------------------------------------------------------

#[test]
fn test_registry_has_exactly_34_handlers() {
    let registry = build_registry();
    assert_eq!(
        registry.len(),
        ALL_TOOLS.len(),
        "expected exactly {} tool handlers, got {}",
        ALL_TOOLS.len(),
        registry.len()
    );
}

#[test]
fn test_registry_names_contains_all_34_tools() {
    let registry = build_registry();
    let names = registry.names();

    for tool in ALL_TOOLS {
        assert!(
            names.contains(tool),
            "tool '{tool}' should be in registry names"
        );
    }
}

#[test]
fn test_no_duplicate_tool_names() {
    let registry = build_registry();
    let names = registry.names();
    let unique: std::collections::HashSet<&str> = names.iter().copied().collect();
    assert_eq!(
        names.len(),
        unique.len(),
        "duplicate tool names detected: {} names but {} unique",
        names.len(),
        unique.len()
    );
}

// ---------------------------------------------------------------------------
// 2. Manifest consistency
// ---------------------------------------------------------------------------

#[test]
fn test_manifest_contains_exactly_25_public_tools() {
    let registry = build_registry();
    let manifest = registry.manifest();
    let tools = manifest.as_array().expect("manifest should be an array");
    assert_eq!(
        tools.len(),
        PUBLIC_TOOLS.len(),
        "expected {} public tools in manifest, got {}",
        PUBLIC_TOOLS.len(),
        tools.len()
    );
}

#[test]
fn test_manifest_includes_all_public_tools() {
    let registry = build_registry();
    let manifest = registry.manifest();
    let tool_names: Vec<String> = manifest
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();

    for tool in PUBLIC_TOOLS {
        assert!(
            tool_names.contains(&tool.to_string()),
            "public tool '{tool}' should be in manifest"
        );
    }
}

#[test]
fn test_manifest_excludes_all_internal_tools() {
    let registry = build_registry();
    let manifest = registry.manifest();
    let tool_names: Vec<String> = manifest
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();

    for tool in INTERNAL_TOOLS {
        assert!(
            !tool_names.contains(&tool.to_string()),
            "internal tool '{tool}' should NOT be in manifest"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Schema consistency — every manifest tool has a shared schema entry
// ---------------------------------------------------------------------------

#[test]
fn test_every_manifest_tool_has_shared_schema_entry() {
    let registry = build_registry();
    let manifest = registry.manifest();

    for tool in manifest.as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let shared = find_tool(name);
        assert!(
            shared.is_some(),
            "manifest tool '{name}' is missing from brainiak-tool-schema::TOOL_DEFINITIONS"
        );
    }
}

#[test]
fn test_every_public_tool_has_shared_schema_entry() {
    for tool in PUBLIC_TOOLS {
        let shared = find_tool(tool);
        assert!(
            shared.is_some(),
            "public tool '{tool}' is missing from brainiak-tool-schema::TOOL_DEFINITIONS"
        );
    }
}

#[test]
fn test_every_internal_tool_has_shared_schema_entry() {
    for tool in INTERNAL_TOOLS {
        let shared = find_tool(tool);
        assert!(
            shared.is_some(),
            "internal tool '{tool}' is missing from brainiak-tool-schema::TOOL_DEFINITIONS"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Input schema validation
// ---------------------------------------------------------------------------

#[test]
fn test_every_manifest_tool_has_valid_input_schema() {
    let registry = build_registry();
    let manifest = registry.manifest();

    for tool in manifest.as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let schema = &tool["inputSchema"];

        assert!(
            schema.is_object(),
            "tool '{name}' inputSchema should be a JSON object"
        );
        assert_eq!(
            schema["type"].as_str().unwrap_or(""),
            "object",
            "tool '{name}' inputSchema.type should be 'object'"
        );
        assert!(
            schema.get("properties").is_some(),
            "tool '{name}' inputSchema should have 'properties'"
        );
    }
}

#[test]
fn test_manifest_tool_schemas_match_shared_definitions() {
    let registry = build_registry();
    let manifest = registry.manifest();

    for tool in manifest.as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let manifest_schema = &tool["inputSchema"];
        let shared =
            find_tool(name).unwrap_or_else(|| panic!("tool '{name}' not in shared schema"));

        // The manifest schema and shared schema should have the same "required" fields.
        let manifest_required = manifest_schema
            .get("required")
            .and_then(|r| r.as_array())
            .map(|arr| {
                let mut v: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect();
                v.sort();
                v
            });
        let shared_required = shared
            .input_schema
            .get("required")
            .and_then(|r| r.as_array())
            .map(|arr| {
                let mut v: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect();
                v.sort();
                v
            });

        assert_eq!(
            manifest_required, shared_required,
            "tool '{name}' required fields differ between manifest and shared schema"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Manifest entry structure
// ---------------------------------------------------------------------------

#[test]
fn test_manifest_entries_have_required_fields() {
    let registry = build_registry();
    let manifest = registry.manifest();

    for tool in manifest.as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(
            tool.get("description").is_some(),
            "tool '{name}' missing 'description'"
        );
        assert!(
            !tool["description"].as_str().unwrap().is_empty(),
            "tool '{name}' has empty description"
        );
        assert!(
            tool.get("inputSchema").is_some(),
            "tool '{name}' missing 'inputSchema'"
        );
        assert!(
            tool.get("streaming").is_some(),
            "tool '{name}' missing 'streaming' field"
        );
    }
}

#[test]
fn test_manifest_descriptions_have_no_todo_or_fixme() {
    let registry = build_registry();
    let manifest = registry.manifest();

    for tool in manifest.as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let desc = tool["description"].as_str().unwrap();
        assert!(
            !desc.contains("TODO"),
            "tool '{name}' description contains TODO"
        );
        assert!(
            !desc.contains("FIXME"),
            "tool '{name}' description contains FIXME"
        );
    }
}

// ---------------------------------------------------------------------------
// 6. Per-tool dispatch smoke tests
// ---------------------------------------------------------------------------

/// Dispatch every registered tool with minimal args and verify it returns
/// a `ToolResponse` (either ok or error — the point is that it doesn't
/// panic or return `None`).
#[tokio::test]
async fn test_every_tool_can_be_dispatched() {
    let registry = build_registry();

    for &tool_name in ALL_TOOLS {
        let args = minimal_args_for_tool(tool_name);
        let result = dispatch_tool(&registry, tool_name, args).await;
        // The tool should return a result (Ok or Err), not panic.
        // We accept both — the point is dispatch works.
        let _ = result;
    }
}

/// Every tool should return a `ToolResponse` with `ok` and `output` fields
/// when dispatched with valid-ish args.
#[tokio::test]
async fn test_every_tool_returns_well_formed_response() {
    let registry = build_registry();

    for &tool_name in ALL_TOOLS {
        let args = minimal_args_for_tool(tool_name);
        let result = dispatch_tool(&registry, tool_name, args).await;

        if let Ok(resp) = result {
            // ToolResponse has ok: bool and output: Value
            // Both ok=true and ok=false are valid — the point is it didn't panic.
            let _ = resp.ok;
            let _ = &resp.output;
        }
        // If Err, that's also acceptable for tools that need real DB/filesystem.
    }
}

// ---------------------------------------------------------------------------
// 7. Missing required params tests
// ---------------------------------------------------------------------------

/// Tools that use `get_str_param()` or `ok_or_else(MissingParam)` for required
/// params should return an error (not panic) when those params are missing.
///
/// Tools that use `unwrap_or_default()` for their params (e.g. `search_workspace`,
/// `git_status`, `consolidate_memory`) are excluded because they don't error
/// on missing params — they use defaults.
#[tokio::test]
async fn test_tools_with_required_params_return_error_on_missing() {
    let registry = build_registry();

    // Only tools that actually validate required params via get_str_param() or
    // ok_or_else(MissingParam). Tools using unwrap_or_default() or unwrap_or("")
    // are excluded because they don't error on missing params.
    let tools_with_required: &[&str] = &[
        "find_symbol",            // get_str_param(request, "symbol")
        "find_symbol_references", // get_str_param(request, "symbol")
        "read_file",              // get_str_param(request, "file_path")
        "write_file",             // get_str_param(request, "file_path")
        "apply_patch",            // get_str_param(request, "file_path")
        "run_health_checks",      // get_str_param(request, "task_id")
        "parse_compiler_output",  // get_str_param(request, "output")
        "outline_module",         // get_str_param(request, "file_path")
        "replace_ast_node",       // get_str_param(request, "file_path")
        "insert_class_method",    // get_str_param(request, "file_path")
        "terminal_run",           // ok_or_else(MissingParam "command")
        "terminal_output",        // ok_or_else(MissingParam "session_id")
        "terminal_stop",          // ok_or_else(MissingParam "session_id")
        "configure_subagent",     // get_str_param(request, "profile_id")
    ];

    for &tool_name in tools_with_required {
        // Dispatch with empty args — should return error, not panic
        let result = dispatch_tool(&registry, tool_name, serde_json::json!({})).await;
        // The tool should either return Ok with ok=false, or Err.
        // Either way, it should NOT panic.
        match result {
            Ok(resp) => {
                // If we got a response, it should indicate failure
                assert!(
                    !resp.ok,
                    "tool '{tool_name}' should return ok=false when required params are missing, but got ok=true"
                );
            }
            Err(_) => {
                // Error is also acceptable — the tool tried to access missing data
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 8. Specific tool behavior tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_read_file_nonexistent_returns_error() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "read_file",
        serde_json::json!({"file_path": "nonexistent_file.rs"}),
    )
    .await
    .unwrap();

    assert!(
        !result.ok,
        "read_file on nonexistent file should return ok=false"
    );
}

#[tokio::test]
async fn test_terminal_list_returns_ok_or_error() {
    let registry = build_registry();
    let result = dispatch_tool(&registry, "terminal_list", serde_json::json!({})).await;

    // terminal_list may succeed (ok=true) or fail if the terminal binary is missing
    // in the test environment. Either is acceptable.
    if let Ok(resp) = result {
        // If ok, output should have sessions array
        if resp.ok {
            assert!(
                resp.output.get("sessions").is_some(),
                "terminal_list should return sessions array"
            );
        }
    }
}

#[tokio::test]
async fn test_parse_compiler_output_valid_input() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "parse_compiler_output",
        serde_json::json!({
            "workspace_id": "test-ws",
            "output": "error[E0308]: mismatched types\n --> src/main.rs:10:5\n  |\n10 |     let x: i32 = \"hello\";\n  |                  ^^^^^^^ expected i32, found &str",
            "tool": "cargo_check"
        }),
    )
    .await
    .unwrap();

    assert!(
        result.ok,
        "parse_compiler_output with valid input should return ok=true"
    );
    assert!(
        result.output.get("diagnostics").is_some() || result.output.get("raw_output").is_some(),
        "parse_compiler_output should return diagnostics or raw_output"
    );
}

#[tokio::test]
async fn test_parse_compiler_output_empty_input() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "parse_compiler_output",
        serde_json::json!({
            "workspace_id": "test-ws",
            "output": "",
            "tool": "unknown"
        }),
    )
    .await
    .unwrap();

    assert!(
        result.ok,
        "parse_compiler_output with empty input should still return ok=true"
    );
}

#[tokio::test]
async fn test_get_workspace_orientation_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "get_workspace_orientation",
        serde_json::json!({}),
    )
    .await
    .unwrap();

    assert!(result.ok, "get_workspace_orientation should return ok=true");
}

#[tokio::test]
async fn test_search_global_knowledge_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "search_global_knowledge",
        serde_json::json!({"query": "test"}),
    )
    .await;

    // May return Ok or Err depending on DB availability
    let _ = result;
}

#[tokio::test]
async fn test_consolidate_memory_dry_run_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "consolidate_memory",
        serde_json::json!({"dry_run": true}),
    )
    .await;

    // dry_run should be safe — may return Ok or Err depending on DB
    let _ = result;
}

#[tokio::test]
async fn test_record_memory_event_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "record_memory_event",
        serde_json::json!({
            "content": "test event from integration test",
            "event_type": "test"
        }),
    )
    .await;

    // May succeed or fail depending on DB availability
    let _ = result;
}

#[tokio::test]
async fn test_run_doctor_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(&registry, "run_doctor", serde_json::json!({})).await;

    // run_doctor may return Ok or Err depending on environment
    let _ = result;
}

#[tokio::test]
async fn test_search_audit_log_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "search_audit_log",
        serde_json::json!({"query": "test"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_list_subagents_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "list_subagents",
        serde_json::json!({"workspace_id": "test-ws"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_git_status_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(&registry, "git_status", serde_json::json!({})).await;

    let _ = result;
}

#[tokio::test]
async fn test_list_backups_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "list_backups",
        serde_json::json!({"workspace_id": "test-ws"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_search_conversations_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "search_conversations",
        serde_json::json!({"workspace_id": "test-ws", "query": "test"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_search_event_memory_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "search_event_memory",
        serde_json::json!({"workspace_id": "test-ws"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_upsert_memory_event_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "upsert_memory_event",
        serde_json::json!({
            "workspace_id": "test-ws",
            "content": "test event"
        }),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_configure_subagent_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "configure_subagent",
        serde_json::json!({
            "workspace_id": "test-ws",
            "profile_id": "test-profile"
        }),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_run_backup_dispatches() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "run_backup",
        serde_json::json!({"workspace_id": "test-ws"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_outline_module_nonexistent_file() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "outline_module",
        serde_json::json!({
            "workspace_id": "test-ws",
            "file_path": "nonexistent.rs"
        }),
    )
    .await
    .unwrap();

    assert!(
        !result.ok,
        "outline_module on nonexistent file should return ok=false"
    );
}

#[tokio::test]
async fn test_preview_patch_empty_patch() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "preview_patch",
        serde_json::json!({
            "workspace_id": "test-ws",
            "patch": ""
        }),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_terminal_output_nonexistent_session() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "terminal_output",
        serde_json::json!({"session_id": "nonexistent-session-id"}),
    )
    .await;

    let _ = result;
}

#[tokio::test]
async fn test_terminal_stop_nonexistent_session() {
    let registry = build_registry();
    let result = dispatch_tool(
        &registry,
        "terminal_stop",
        serde_json::json!({"session_id": "nonexistent-session-id"}),
    )
    .await;

    let _ = result;
}

// ---------------------------------------------------------------------------
// 9. Batch dispatch tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_batch_dispatch_multiple_tools() {
    use brainiak_mcp::registry::BatchCall;

    let registry = build_registry();
    let index = Arc::new(IndexOutput::default());

    let batch: Vec<BatchCall<'_>> = vec![
        (
            "read_file",
            Arc::new(common::make_tool_request(
                "read_file",
                serde_json::json!({"file_path": "nonexistent1.rs"}),
            )),
            index.clone(),
            None,
            "test.db".to_string(),
        ),
        (
            "read_file",
            Arc::new(common::make_tool_request(
                "read_file",
                serde_json::json!({"file_path": "nonexistent2.rs"}),
            )),
            index.clone(),
            None,
            "test.db".to_string(),
        ),
        (
            "get_workspace_orientation",
            Arc::new(common::make_tool_request(
                "get_workspace_orientation",
                serde_json::json!({}),
            )),
            index.clone(),
            None,
            "test.db".to_string(),
        ),
    ];

    let results = registry.dispatch_batch(batch).await;
    assert_eq!(results.len(), 3, "batch should return 3 results");
    for result in &results {
        assert!(result.is_some(), "each batch result should be Some");
    }
}

#[tokio::test]
async fn test_batch_dispatch_empty_batch() {
    use brainiak_mcp::registry::BatchCall;

    let registry = build_registry();
    let batch: Vec<BatchCall<'_>> = vec![];
    let results = registry.dispatch_batch(batch).await;
    assert_eq!(results.len(), 0, "empty batch should return 0 results");
}

#[tokio::test]
async fn test_batch_dispatch_unknown_tool_in_batch() {
    use brainiak_mcp::registry::BatchCall;

    let registry = build_registry();
    let index = Arc::new(IndexOutput::default());

    let batch: Vec<BatchCall<'_>> = vec![
        (
            "read_file",
            Arc::new(common::make_tool_request(
                "read_file",
                serde_json::json!({"file_path": "test.rs"}),
            )),
            index.clone(),
            None,
            "test.db".to_string(),
        ),
        (
            "nonexistent_tool",
            Arc::new(common::make_tool_request(
                "nonexistent_tool",
                serde_json::json!({}),
            )),
            index.clone(),
            None,
            "test.db".to_string(),
        ),
    ];

    let results = registry.dispatch_batch(batch).await;
    assert_eq!(results.len(), 2, "batch should return 2 results");
    assert!(results[0].is_some(), "known tool should dispatch");
    assert!(results[1].is_none(), "unknown tool should return None");
}

// ---------------------------------------------------------------------------
// 10. Shared schema definition completeness
// ---------------------------------------------------------------------------

#[test]
fn test_shared_schema_has_all_mcp_tools() {
    // Every tool registered in the MCP registry should have a shared schema entry
    let registry = build_registry();
    let names = registry.names();

    for name in &names {
        assert!(
            find_tool(name).is_some(),
            "MCP tool '{name}' is missing from brainiak-tool-schema::TOOL_DEFINITIONS"
        );
    }
}

#[test]
fn test_shared_schema_definitions_are_complete() {
    // Verify all TOOL_DEFINITIONS have non-empty name and description
    for def in TOOL_DEFINITIONS.iter() {
        assert!(!def.name.is_empty(), "tool definition has empty name");
        assert!(
            !def.description.is_empty(),
            "tool '{}' has empty description",
            def.name
        );
        assert!(
            def.input_schema.is_object(),
            "tool '{}' input_schema should be a JSON object",
            def.name
        );
    }
}

#[test]
fn test_shared_schema_count_covers_all_tools() {
    // The shared schema should have at least as many entries as the MCP registry
    let registry = build_registry();
    assert!(
        TOOL_DEFINITIONS.len() >= registry.len(),
        "shared schema has {} definitions but registry has {} tools",
        TOOL_DEFINITIONS.len(),
        registry.len()
    );
}

// ---------------------------------------------------------------------------
// 11. Tool category validation via shared schema
// ---------------------------------------------------------------------------

#[test]
fn test_destructive_tools_require_approval() {
    // Tools marked as destructive in shared schema should also require approval
    for def in TOOL_DEFINITIONS.iter() {
        if def.destructive {
            assert!(
                def.requires_approval,
                "destructive tool '{}' should require approval",
                def.name
            );
        }
    }
}

#[test]
fn test_filesystem_tools_are_not_destructive_by_default() {
    // Read-only filesystem tools should not be destructive
    let read_only_tools = ["read_file", "outline_module", "parse_compiler_output"];
    for name in read_only_tools {
        if let Some(def) = find_tool(name) {
            assert!(
                !def.destructive,
                "read-only tool '{}' should not be destructive",
                name
            );
            assert!(
                !def.requires_approval,
                "read-only tool '{}' should not require approval",
                name
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 12. Unknown tool dispatch
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_dispatch_truly_unknown_tool_returns_none() {
    let registry = build_registry();
    let request = common::make_tool_request("this_tool_does_not_exist", serde_json::json!({}));
    let index = Arc::new(IndexOutput::default());

    let result = registry
        .dispatch(
            "this_tool_does_not_exist",
            Arc::new(request),
            index,
            None,
            "test.db".to_string(),
        )
        .await;

    assert!(
        result.is_none(),
        "unknown tool should return None from dispatch"
    );
}

// ---------------------------------------------------------------------------
// Helper: minimal args for each tool
// ---------------------------------------------------------------------------

/// Return minimal valid-ish args for a tool so it can be dispatched
/// without panicking. The args may not be sufficient for the tool to
/// succeed (e.g., missing DB), but they should allow dispatch.
fn minimal_args_for_tool(tool_name: &str) -> serde_json::Value {
    match tool_name {
        "get_workspace_orientation" => serde_json::json!({}),
        "search_workspace" => serde_json::json!({"query": "test"}),
        "find_symbol" => serde_json::json!({"symbol": "test"}),
        "find_file_by_intent" => serde_json::json!({"intent": "test"}),
        "get_related_tests" => serde_json::json!({"target": "test"}),
        "find_symbol_references" => serde_json::json!({"symbol": "test"}),
        "prepare_context_pack" => serde_json::json!({"task": "test"}),
        "search_workspace_memory" => serde_json::json!({"query": "test"}),
        "search_global_knowledge" => serde_json::json!({"query": "test"}),
        "record_memory_event" => serde_json::json!({"content": "test", "event_type": "test"}),
        "consolidate_memory" => serde_json::json!({"dry_run": true}),
        "search_event_memory" => serde_json::json!({"workspace_id": "test-ws"}),
        "upsert_memory_event" => {
            serde_json::json!({"workspace_id": "test-ws", "content": "test"})
        }
        "outline_module" => serde_json::json!({"file_path": "test.rs"}),
        "replace_ast_node" => serde_json::json!({
            "file_path": "test.rs",
            "node_kind": "function",
            "node_name": "test",
            "replacement": "fn test() {}"
        }),
        "insert_class_method" => serde_json::json!({
            "file_path": "test.rs",
            "class_name": "Test",
            "method_code": "fn test(&self) {}",
            "position": "end_of_class"
        }),
        "preview_patch" => serde_json::json!({"patch": ""}),
        "read_file" => serde_json::json!({"file_path": "test.rs"}),
        "write_file" => serde_json::json!({
            "file_path": "test.rs",
            "content": "test"
        }),
        "apply_patch" => serde_json::json!({
            "file_path": "test.rs",
            "patch": ""
        }),
        "run_health_checks" => serde_json::json!({"task_id": "test"}),
        "parse_compiler_output" => serde_json::json!({"output": ""}),
        "terminal_run" => serde_json::json!({"command": "echo test"}),
        "terminal_output" => serde_json::json!({"session_id": "test"}),
        "terminal_list" => serde_json::json!({}),
        "terminal_stop" => serde_json::json!({"session_id": "test"}),
        "run_doctor" => serde_json::json!({}),
        "search_audit_log" => serde_json::json!({"query": "test"}),
        "list_subagents" => serde_json::json!({"workspace_id": "test-ws"}),
        "configure_subagent" => serde_json::json!({
            "workspace_id": "test-ws",
            "profile_id": "test"
        }),
        "run_backup" => serde_json::json!({"workspace_id": "test-ws"}),
        "list_backups" => serde_json::json!({"workspace_id": "test-ws"}),
        "git_status" => serde_json::json!({}),
        "search_conversations" => serde_json::json!({
            "workspace_id": "test-ws",
            "query": "test"
        }),
        _ => serde_json::json!({}),
    }
}
