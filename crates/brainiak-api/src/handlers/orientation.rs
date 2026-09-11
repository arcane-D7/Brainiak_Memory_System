//! orientation handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Workspace orientation
// ---------------------------------------------------------------------------

pub(crate) async fn get_orientation(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let index = brainiak_mcp::cache::get_or_load_index(&state.base_dir.to_string_lossy(), &id)
        .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));
    let tool_req = brainiak_core::ToolRequest {
        workspace_id: id.clone(),
        project_id: None,
        tool: "get_workspace_orientation".to_string(),
        args: json!({}),
        request_id: Uuid::new_v4().to_string(),
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, index).await?;
    Ok(Json(resp.data))
}
