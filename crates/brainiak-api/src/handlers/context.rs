//! context handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Context (MCP)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct PrepareContextRequest {
    workspace_id: String,
    task: String,
}

pub(crate) async fn prepare_context(
    State(state): State<SharedState>,
    Json(req): Json<PrepareContextRequest>,
) -> ApiResult<Value> {
    let (index, tool_req) = {
        let index = brainiak_mcp::cache::get_or_load_index(
            &state.base_dir.to_string_lossy(),
            &req.workspace_id,
        )
        .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));
        let tool_req = brainiak_core::ToolRequest {
            workspace_id: req.workspace_id.clone(),
            project_id: None,
            tool: "prepare_context_pack".to_string(),
            args: json!({
                "task": req.task,
                "memory_path": state.base_dir.join("workspaces").join(&req.workspace_id).join("memory.json").to_string_lossy(),
                "db_path": state.base_dir.join("auth.db").to_string_lossy()
            }),
            request_id: Uuid::new_v4().to_string(),
        };
        (index, tool_req)
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, index)
        .await
        .map_err(|e| anyhow::anyhow!("spawn_blocking join error: {e}"))?;
    Ok(Json(resp.data))
}

// ---------------------------------------------------------------------------
