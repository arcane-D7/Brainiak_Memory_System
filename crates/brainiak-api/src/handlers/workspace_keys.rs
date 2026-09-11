//! workspace_keys handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Workspace API Keys (Sprint 16)
// ---------------------------------------------------------------------------

pub(crate) fn generate_workspace_api_key() -> String {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    let hex_str: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    format!("bws_{}", hex_str)
}

pub(crate) async fn create_workspace_api_key(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    // Verify workspace exists
    let exists = storage.list_workspaces()?.into_iter().any(|w| w.id == id);
    if !exists {
        return Err(ApiError(anyhow::anyhow!("workspace not found: {id}")));
    }
    let raw_key = generate_workspace_api_key();
    let hash = format!("{:x}", sha2::Sha256::digest(raw_key.as_bytes()));
    storage.set_workspace_api_key(&id, &hash)?;
    Ok(Json(serde_json::json!({
        "workspace_id": id,
        "api_key": raw_key,
        "note": "store this key — it cannot be retrieved again"
    })))
}

pub(crate) async fn revoke_workspace_api_key(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_workspace_api_key(&id)?;
    Ok(Json(
        serde_json::json!({ "revoked": true, "workspace_id": id }),
    ))
}

// ---------------------------------------------------------------------------
