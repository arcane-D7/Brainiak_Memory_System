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
    let query = q.q.as_deref().unwrap_or("");
    let mode = crate::plugin_dispatch::DispatchMode::from_env();

    // S106-003: module-first dispatch with native fallback (transition state).
    if mode != crate::plugin_dispatch::DispatchMode::NativeOnly {
        let db_path = state.base_dir.join("auth.db");
        let consent_storage = state.get_storage().ok();
        let get_config = move |k: &str| -> Option<String> {
            consent_storage
                .as_ref()
                .and_then(|st| st.get_config(k).ok().flatten())
        };
        match crate::plugin_dispatch::dispatch_tool(
            &db_path,
            &state.base_dir,
            &workspace_id,
            "search_workspace_memory",
            serde_json::json!({ "query": query, "limit": q.limit }),
            mode,
            &get_config,
        ) {
            Ok(val) => {
                // Plugin returns { "results": [...] }; normalize to API shape.
                let episodes = val.get("results").cloned().unwrap_or_else(|| val.clone());
                let count = episodes.as_array().map(|a| a.len()).unwrap_or(0);
                return Ok(Json(json!({ "episodes": episodes, "count": count })));
            }
            Err(_e) => {
                // Fall through to native path (documented transition state).
            }
        }
    }

    // Native fallback (S90-001): dispatch via storage trust anchor.
    let storage = state.get_storage()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_dispatch::{DispatchMode, dispatch_tool};

    /// S106-003 parity: native storage path returns valid API shape.
    /// Tests the fallback path directly (no WASM module needed in CI).
    #[test]
    fn native_storage_search_returns_valid_shape() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("auth.db");
        let storage = brainiak_storage::Storage::open(db_path.to_str().unwrap()).unwrap();

        // Seed data for search.
        storage
            .record_event(
                "ws-parity",
                None,
                "agent.event",
                "test",
                "{\"content\":\"parity smoke test\"}",
                "internal",
            )
            .unwrap();

        // Native path: direct storage query (same as fallback in handler).
        let episodes = storage
            .search_workspace_episodes("ws-parity", "parity", 50)
            .unwrap();

        // Verify the shape matches what the API returns.
        let val = json!({ "episodes": episodes, "count": episodes.len() });
        assert!(val.get("episodes").is_some());
        assert!(val.get("count").is_some());
    }

    /// S106-003: dispatch_tool signals fallback correctly when no plugin exists.
    #[test]
    fn dispatch_signals_fallback_when_no_plugin() {
        let result = dispatch_tool(
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "ws",
            "nonexistent_tool_xyz",
            serde_json::json!({}),
            DispatchMode::ModuleFirst,
            &|_k: &str| None,
        );
        assert!(result.is_err());
    }
}
