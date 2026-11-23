//! deletions handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
use brainiak_memory::governance::MemoryStore;
// Per-record deletion (UX-2402)
// ---------------------------------------------------------------------------

// DELETE /api/v1/workspaces/{id}/memory/episodes/{episode_id}
pub(crate) async fn delete_episode(
    Path((ws_id, episode_id)): Path<(String, String)>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    // S106-002: single deletion is the domain trait's batch delete of one id.
    let storage = state.get_storage()?;
    <Storage as MemoryStore>::delete_episodes(&storage, &ws_id, &[episode_id])?;
    Ok(Json(json!({"deleted": true})))
}

// DELETE /api/v1/workspaces/{id}/memory/facts/{fact_id}
pub(crate) async fn delete_fact(
    Path((ws_id, fact_id)): Path<(String, String)>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    // S106-002: single deletion is the domain trait's batch delete of one id.
    let storage = state.get_storage()?;
    <Storage as MemoryStore>::delete_facts(&storage, &ws_id, &[fact_id])?;
    Ok(Json(json!({"deleted": true})))
}

// DELETE /api/v1/workspaces/{id}/conversations/{conv_id}
pub(crate) async fn delete_conversation(
    Path((ws_id, conv_id)): Path<(String, String)>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_conversation(&ws_id, &conv_id)?;
    Ok(Json(json!({"deleted": true})))
}

// ---------------------------------------------------------------------------
