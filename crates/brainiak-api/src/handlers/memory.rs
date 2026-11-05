//! memory handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Memory
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct MemoryWorkspaceId {
    pub(crate) workspace_id: String,
}

#[derive(Deserialize)]
pub(crate) struct MemorySearchQuery {
    q: Option<String>,
    #[serde(default = "default_memory_limit")]
    limit: usize,
}

pub(crate) fn default_memory_limit() -> usize {
    50
}

pub(crate) async fn list_memory_episodes(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
    Query(q): Query<MemorySearchQuery>,
) -> ApiResult<Value> {
    // S90-001: dispatch via storage (trust anchor) instead of brainiak_memory crate
    let storage = state.get_storage()?;
    let query = q.q.as_deref().unwrap_or("");
    let episodes = storage.search_workspace_episodes(&workspace_id, query, q.limit)?;
    Ok(Json(
        json!({ "episodes": episodes, "count": episodes.len() }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct RecordMemoryRequest {
    content: String,
    #[serde(default = "default_event_type")]
    event_type: String,
    #[serde(default = "default_sensitivity")]
    sensitivity: String,
}

pub(crate) fn default_event_type() -> String {
    "agent.event".to_string()
}

pub(crate) fn default_sensitivity() -> String {
    "internal".to_string()
}

pub(crate) async fn record_memory(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
    Json(req): Json<RecordMemoryRequest>,
) -> ApiResult<Value> {
    // S90: dispatch via storage bridge instead of brainiak_memory crate
    let storage = state.get_storage()?;
    let payload = serde_json::json!({"content": req.content}).to_string();
    let id = storage.record_event(
        &workspace_id,
        None,
        &req.event_type,
        "api",
        &payload,
        &req.sensitivity,
    )?;
    Ok(Json(
        json!({ "event_id": id, "workspace_id": workspace_id }),
    ))
}

// ---------------------------------------------------------------------------
// Event Memory (Phase 6) — dedicated list endpoint
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct EventMemoryListQuery {
    #[serde(default)]
    event_type: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default = "default_event_memory_limit")]
    limit: u32,
}

pub(crate) fn default_event_memory_limit() -> u32 {
    200
}

pub(crate) async fn list_event_memory_api(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
    Query(q): Query<EventMemoryListQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let events = storage.search_event_memory(
        &workspace_id,
        q.query.as_deref(),
        q.project_id.as_deref(),
        q.event_type.as_deref(),
        q.limit,
    )?;
    Ok(Json(
        serde_json::json!({ "events": events, "count": events.len() }),
    ))
}

// ---------------------------------------------------------------------------
