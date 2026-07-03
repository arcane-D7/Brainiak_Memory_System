//! Conversation search tools.
//!
//! Handlers:
//!   - `search_conversations` -- Search conversation messages for a workspace

use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};

/// `search_conversations` -- Search conversation messages for a workspace.
///
/// Returns matching messages with conversation context.
pub fn search_conversations_tool(request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let workspace_id = request
        .args
        .get("workspace_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("missing 'workspace_id' parameter"))?;

    let query = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("missing 'query' parameter"))?;

    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(20) as u32;

    let storage = brainiak_storage::Storage::open(db_path)?;
    let results = storage.search_conversation_messages(workspace_id, query, limit)?;

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "results": results.iter().map(|m| serde_json::json!({
                "id": m.id,
                "conversation_id": m.conversation_id,
                "message_index": m.message_index,
                "role": m.role,
                "content": m.content,
                "timestamp": m.timestamp,
            })).collect::<Vec<_>>(),
            "count": results.len(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_conversations_missing_workspace_id() {
        let request = ToolRequest {
            workspace_id: "test".to_string(),
            project_id: None,
            tool: "search_conversations".to_string(),
            args: serde_json::json!({"query": "test"}),
            request_id: "test".to_string(),
        };
        let result = search_conversations_tool(&request, ":memory:");
        assert!(result.is_err());
    }

    #[test]
    fn test_search_conversations_missing_query() {
        let request = ToolRequest {
            workspace_id: "test".to_string(),
            project_id: None,
            tool: "search_conversations".to_string(),
            args: serde_json::json!({"workspace_id": "ws1"}),
            request_id: "test".to_string(),
        };
        let result = search_conversations_tool(&request, ":memory:");
        assert!(result.is_err());
    }
}
