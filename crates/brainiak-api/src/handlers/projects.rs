//! projects handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Projects API (Phase 8)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct ProjectQuery {
    workspace: Option<String>,
}

pub(crate) async fn list_projects_api(
    State(state): State<SharedState>,
    Query(q): Query<ProjectQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = q.workspace.as_deref().unwrap_or("");

    let projects = storage.list_projects(ws_id)?;
    Ok(Json(
        serde_json::json!({ "projects": projects, "count": projects.len() }),
    ))
}

/// Discover candidate projects (subdirectories with project markers) WITHOUT
/// registering them. The frontend shows a modal so the user can pick which
/// ones to promote to real projects.
pub(crate) async fn discover_candidates_api(
    State(state): State<SharedState>,
    Query(q): Query<ProjectQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = q.workspace.as_deref().unwrap_or("");

    if ws_id.is_empty() {
        return Ok(Json(serde_json::json!({ "candidates": [], "count": 0 })));
    }

    let ws = storage
        .get_workspace(ws_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {ws_id}"))?;

    // Get all candidates (not yet registered)
    let all_candidates = storage.discover_candidates(&ws);

    // Filter out already-registered projects by project_id
    let existing_ids: std::collections::HashSet<String> = storage
        .list_projects(ws_id)?
        .into_iter()
        .map(|p| p.id)
        .collect();

    let new_candidates: Vec<&brainiak_core::Project> = all_candidates
        .iter()
        .filter(|c| !existing_ids.contains(&c.id))
        .collect();

    let count = new_candidates.len();
    Ok(Json(
        serde_json::json!({ "candidates": new_candidates, "count": count }),
    ))
}

/// Confirm (register) one or more candidate projects. The frontend sends the
/// list of project IDs the user selected.
#[derive(Deserialize)]
pub(crate) struct ConfirmProjectsBody {
    workspace: Option<String>,
    /// Project IDs to register (e.g. "Personal/Brainiak_Memory_System")
    project_ids: Vec<String>,
}

pub(crate) async fn confirm_projects_api(
    State(state): State<SharedState>,
    Json(body): Json<ConfirmProjectsBody>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = body.workspace.as_deref().unwrap_or("");

    if ws_id.is_empty() {
        return Err(anyhow::anyhow!("workspace is required").into());
    }

    let ws = storage
        .get_workspace(ws_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {ws_id}"))?;

    let candidates = storage.discover_candidates(&ws);
    let mut registered = 0usize;

    for pid in &body.project_ids {
        if let Some(project) = candidates.iter().find(|c| &c.id == pid) {
            storage.create_project(project)?;
            registered += 1;
        }
    }

    Ok(Json(serde_json::json!({ "registered": registered })))
}

// ---------------------------------------------------------------------------
