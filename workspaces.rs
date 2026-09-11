//! workspaces handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::prelude::*;
use super::super::*;
// Workspaces
// ---------------------------------------------------------------------------

pub(crate) async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Vec<Workspace>> {
    let storage = state.get_storage()?;
    Ok(Json(storage.list_workspaces()?))
}

pub(crate) async fn create_workspace(
    State(state): State<SharedState>,
    Json(workspace): Json<Workspace>,
) -> ApiResult<Workspace> {
    if workspace.id.trim().is_empty()
        || workspace.name.trim().is_empty()
        || workspace.roots.iter().all(|root| root.trim().is_empty())
    {
        return Err(ApiError(anyhow::anyhow!(
            "workspace id, name, and at least one root path are required"
        )));
    }
    let storage = state.get_storage()?;
    storage.create_workspace(&workspace)?;
    Ok(Json(workspace))
}

#[derive(Deserialize)]
pub(crate) struct WorkspaceId {
    pub(crate) id: String,
}

pub(crate) async fn get_workspace(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Option<Workspace>> {
    let storage = state.get_storage()?;
    let all = storage.list_workspaces()?;
    Ok(Json(all.into_iter().find(|w| w.id == id)))
}

pub(crate) async fn delete_workspace(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_workspace(&id)?;
    Ok(Json(serde_json::json!({ "deleted": id })))
}

// ---------------------------------------------------------------------------
