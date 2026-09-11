//! skills handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Skills API (Phase 8)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct SkillQuery {
    status: Option<String>,
}

pub(crate) async fn list_skills_api(
    State(state): State<SharedState>,
    Path(workspace_id): Path<String>,
    Query(q): Query<SkillQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let skills = storage.list_workflow_skills(&workspace_id, q.status.as_deref())?;
    Ok(Json(
        serde_json::json!({ "skills": skills, "count": skills.len() }),
    ))
}

// ---------------------------------------------------------------------------
