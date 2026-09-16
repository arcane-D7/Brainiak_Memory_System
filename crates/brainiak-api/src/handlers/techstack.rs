//! techstack handlers — S90-001: read directly from the persisted JSON
//! (`~/.brainiak/global/techstack.json`) instead of linking
//! `brainiak_techstack`. The crate persists as plain JSON, so the API only
//! needs the file. Analysis (pure compute) ships in the util-techstack
//! WASM module; writes go through the CLI/module path.

use super::super::*;

#[derive(Deserialize)]
pub(crate) struct TechStackId {
    workspace_id: String,
}

fn techstack_path(base_dir: &std::path::Path) -> std::path::PathBuf {
    base_dir.join("global").join("techstack.json")
}

/// GET /api/v1/techstack — list all stored tech stacks (global view).
pub(crate) async fn list_all_techstacks(State(state): State<SharedState>) -> ApiResult<Value> {
    let path = techstack_path(&state.base_dir);
    if !path.exists() {
        return Ok(Json(serde_json::Value::Null));
    }
    let raw = std::fs::read_to_string(&path)?;
    Ok(Json(serde_json::from_str(&raw)?))
}

/// GET /api/v1/techstack/{workspace_id} — get tech stack for a specific workspace.
pub(crate) async fn get_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let path = techstack_path(&state.base_dir);
    if !path.exists() {
        return Ok(Json(serde_json::Value::Null));
    }
    let raw = std::fs::read_to_string(&path)?;
    let v: Value = serde_json::from_str(&raw)?;
    if v.get("workspace_id").and_then(|x| x.as_str()) == Some(&workspace_id) {
        Ok(Json(v))
    } else {
        Ok(Json(serde_json::Value::Null))
    }
}

/// POST /api/v1/techstack/{workspace_id} — analyze + persist now goes
/// through the CLI module path (`brainiak techstack detect`). The API only
/// reads the persisted result; analysis runs in the util-techstack wasm
/// module (pure compute), not linked here.
pub(crate) async fn analyze_and_store_techstack(
    State(_state): State<SharedState>,
    Path(_workspace): Path<TechStackId>,
) -> ApiResult<Value> {
    Err(ApiError::from(anyhow::anyhow!(
        "techstack analysis moved to the util-techstack module — run: brainiak techstack detect --workspace <id>"
    )))
}

/// POST /api/v1/techstack/{workspace_id}/detect — same as above (module path).
pub(crate) async fn detect_techstack(
    State(_state): State<SharedState>,
    Path(_workspace): Path<TechStackId>,
) -> ApiResult<Value> {
    Err(ApiError::from(anyhow::anyhow!(
        "techstack analysis moved to the util-techstack module — run: brainiak techstack detect --workspace <id>"
    )))
}
