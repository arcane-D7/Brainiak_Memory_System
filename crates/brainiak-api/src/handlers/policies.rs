//! policies handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Policies (Sprint 26)
// ---------------------------------------------------------------------------

pub(crate) async fn list_policies(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let policies = storage.list_policies()?;
    Ok(Json(json!({ "policies": policies })))
}

pub(crate) async fn create_policy(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let policy = storage.create_policy(&body)?;
    Ok(Json(json!(policy)))
}

pub(crate) async fn update_policy(
    Path(id): Path<String>,
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let policy = storage.update_policy(&id, &body)?;
    Ok(Json(json!(policy)))
}

pub(crate) async fn delete_policy(
    Path(id): Path<String>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_policy(&id)?;
    Ok(Json(json!({ "deleted": true })))
}

#[derive(Deserialize)]
pub(crate) struct TestPolicyBody {
    tool_name: String,
    workspace_id: String,
}

pub(crate) async fn test_policy(
    State(_state): State<SharedState>,
    Json(body): Json<TestPolicyBody>,
) -> ApiResult<Value> {
    let decision = brainiak_policy::evaluate_tool(
        &body.tool_name,
        &body.workspace_id,
        &brainiak_policy::WorkspacePolicy::default(),
    );
    Ok(Json(json!({
        "tool_name": body.tool_name,
        "workspace_id": body.workspace_id,
        "matched_rule": format!("{:?}", decision.decision),
    })))
}

// ---------------------------------------------------------------------------
