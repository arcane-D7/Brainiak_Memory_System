//! techstack handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// TechStack
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct TechStackId {
    workspace_id: String,
}

/// GET /api/v1/techstack — list all stored tech stacks (global view).
pub(crate) async fn list_all_techstacks(State(state): State<SharedState>) -> ApiResult<Value> {
    let base_dir = &state.base_dir;
    match brainiak_techstack::load_tech_stack(base_dir)? {
        Some(stack) => Ok(Json(serde_json::to_value(&stack)?)),
        None => Ok(Json(serde_json::Value::Null)),
    }
}

/// GET /api/v1/techstack/{workspace_id} — get tech stack for a specific workspace.
pub(crate) async fn get_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let base_dir = &state.base_dir;
    match brainiak_techstack::load_tech_stack(base_dir)? {
        Some(stack) if stack.workspace_id == workspace_id => {
            Ok(Json(serde_json::to_value(&stack)?))
        }
        _ => Ok(Json(serde_json::Value::Null)),
    }
}

/// POST /api/v1/techstack/{workspace_id} — analyze workspace projects and persist the stack.
pub(crate) async fn analyze_and_store_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let projects = storage.list_projects(&workspace_id)?;
    let base_dir = state.base_dir.clone();

    if projects.is_empty() {
        return Err(anyhow::anyhow!(
            "no projects found in workspace '{}' — run discovery first",
            workspace_id
        )
        .into());
    }

    let stack = brainiak_techstack::analyze_workspace(&projects, &workspace_id)?;
    brainiak_techstack::store_tech_stack(&base_dir, &stack)?;
    Ok(Json(serde_json::to_value(&stack)?))
}

/// POST /api/v1/techstack/{workspace_id}/detect — analyze workspace projects but do NOT persist.
pub(crate) async fn detect_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let projects = storage.list_projects(&workspace_id)?;

    if projects.is_empty() {
        return Err(anyhow::anyhow!(
            "no projects found in workspace '{}' — run discovery first",
            workspace_id
        )
        .into());
    }

    let stack = brainiak_techstack::analyze_workspace(&projects, &workspace_id)?;
    Ok(Json(serde_json::to_value(&stack)?))
}

// ---------------------------------------------------------------------------
