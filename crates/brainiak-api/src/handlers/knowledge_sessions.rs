//! knowledge_sessions handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Knowledge — Sessions
// ---------------------------------------------------------------------------

pub(crate) async fn list_knowledge_sessions(
    State(state): State<SharedState>,
    Query(ws): Query<WorkspaceQuery>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let workspace_id = ws.workspace.as_deref().unwrap_or("global");
    let sessions = list_sessions_db(&db_path, workspace_id)?;
    let items: Vec<Value> = sessions
        .into_iter()
        .map(|(id, updated_at, count)| {
            serde_json::json!({
                "session_id": id,
                "updated_at": updated_at,
                "fact_count": count,
            })
        })
        .collect();
    Ok(Json(
        serde_json::json!({"workspace_id": workspace_id, "sessions": items }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct WorkspaceQuery {
    #[serde(default)]
    workspace: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct SessionPath {
    session_id: String,
}

pub(crate) async fn get_knowledge_session(
    State(state): State<SharedState>,
    Path(SessionPath { session_id }): Path<SessionPath>,
    Query(ws): Query<WorkspaceQuery>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let workspace_id = ws.workspace.as_deref().unwrap_or("global");
    let facts = get_session_facts_db(&db_path, workspace_id, &session_id)?;
    let items: Vec<Value> = facts
        .into_iter()
        .map(|f| {
            serde_json::json!({
                "id": f.id,
                "fact": f.fact,
                "themes": f.themes,
                "category": f.category,
                "confidence": f.confidence,
                "session_id": f.session_id,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "session_id": session_id,
        "workspace_id": workspace_id,
        "facts": items,
    })))
}

// ---------------------------------------------------------------------------
