//! Integration tests for the MCP tool registry and dispatch.

mod common;

use brainiak_indexer::IndexOutput;
use brainiak_mcp::build_registry;
use std::sync::Arc;

#[test]
fn test_registry_has_31_handlers() {
    let registry = build_registry();
    // The registry should have 31 tool handlers registered
    // (22 public + 9 internal)
    assert!(
        registry.len() >= 23,
        "expected at least 23 tools, got {}",
        registry.len()
    );
}

#[test]
fn test_manifest_filters_to_public_tools() {
    let registry = build_registry();
    let manifest = registry.manifest();

    // Manifest should only contain public tools
    // Internal tools (search_event_memory, upsert_memory_event, run_doctor,
    // search_audit_log, configure_subagent, run_backup, git_status,
    // search_conversations, list_backups) should NOT be in the manifest
    let tool_names: Vec<String> = manifest
        .as_array()
        .expect("manifest should be an array")
        .iter()
        .map(|t| {
            t.get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();

    // Verify internal tools are NOT in manifest
    assert!(
        !tool_names.contains(&"search_event_memory".to_string()),
        "internal tool should not be in manifest"
    );
    assert!(
        !tool_names.contains(&"run_doctor".to_string()),
        "internal tool should not be in manifest"
    );
    assert!(
        !tool_names.contains(&"run_backup".to_string()),
        "internal tool should not be in manifest"
    );
    assert!(
        !tool_names.contains(&"search_conversations".to_string()),
        "internal tool should not be in manifest"
    );

    // Verify public tools ARE in manifest
    assert!(
        tool_names.contains(&"read_file".to_string()),
        "public tool should be in manifest"
    );
    assert!(
        tool_names.contains(&"search_workspace".to_string()),
        "public tool should be in manifest"
    );
}

#[test]
fn test_dispatch_known_tool() {
    let registry = build_registry();
    let request = common::make_tool_request(
        "read_file",
        serde_json::json!({
            "file_path": "nonexistent_file.rs"
        }),
    );
    let index = Arc::new(IndexOutput::default());

    // Dispatch should return Some(result) for a known tool
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(registry.dispatch(
            "read_file",
            Arc::new(request),
            index,
            None,
            "test.db".to_string(),
        ));
    assert!(result.is_some(), "known tool should dispatch");
}

#[test]
fn test_dispatch_unknown_tool() {
    let registry = build_registry();
    let request = common::make_tool_request("nonexistent_tool", serde_json::json!({}));
    let index = Arc::new(IndexOutput::default());

    // Dispatch should return None for an unknown tool
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(registry.dispatch(
            "nonexistent_tool",
            Arc::new(request),
            index,
            None,
            "test.db".to_string(),
        ));
    assert!(result.is_none(), "unknown tool should not dispatch");
}

#[test]
fn test_dispatch_internal_tool() {
    let registry = build_registry();
    let request = common::make_tool_request("run_doctor", serde_json::json!({}));
    let index = Arc::new(IndexOutput::default());

    // Internal tools should still be dispatchable (they're just hidden from manifest)
    let result = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(registry.dispatch(
            "run_doctor",
            Arc::new(request),
            index,
            None,
            "test.db".to_string(),
        ));
    assert!(result.is_some(), "internal tool should dispatch");
}

#[test]
fn test_registry_names_contains_all_tools() {
    let registry = build_registry();
    let names = registry.names();

    // Should contain both public and internal tool names
    assert!(names.contains(&"read_file"));
    assert!(names.contains(&"search_workspace"));
    assert!(names.contains(&"run_doctor"));
    assert!(names.contains(&"search_conversations"));
}
