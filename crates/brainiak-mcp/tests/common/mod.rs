//! Shared helpers for MCP integration tests.

use brainiak_core::ToolRequest;

/// Create a minimal ToolRequest for testing.
pub fn make_tool_request(tool: &str, args: serde_json::Value) -> ToolRequest {
    ToolRequest {
        workspace_id: "integration-test".to_string(),
        project_id: None,
        tool: tool.to_string(),
        args,
        request_id: format!("req-{}", uuid::Uuid::new_v4()),
    }
}
