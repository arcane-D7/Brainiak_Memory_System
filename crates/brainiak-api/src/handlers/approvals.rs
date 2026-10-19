//! approvals handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Approvals (AGE-2501)
// ---------------------------------------------------------------------------

pub(crate) async fn get_pending_approvals_handler() -> ApiResult<Value> {
    let pending = brainiak_agents::get_pending_approvals();
    let items: Vec<Value> = pending
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "agent_id": r.agent_id,
                "tool_name": r.tool_name,
                "arguments": r.arguments,
                "reason": r.reason,
                "workspace_id": r.workspace_id,
                "created_at": r.created_at.to_rfc3339(),
                "status": format!("{:?}", r.status),
            })
        })
        .collect();
    Ok(Json(json!({ "requests": items, "count": items.len() })))
}

#[derive(Deserialize)]
pub(crate) struct ResolveApprovalBody {
    approved: bool,
}

pub(crate) async fn resolve_approval_handler(
    Path(id): Path<String>,
    Json(body): Json<ResolveApprovalBody>,
) -> Result<Json<Value>, ApiError> {
    match brainiak_agents::resolve_approval(&id, body.approved) {
        Ok(_) => Ok(Json(json!({ "status": "resolved" }))),
        Err(e) => Err(ApiError(anyhow::anyhow!(e))),
    }
}

// ---------------------------------------------------------------------------
// Agent runtime control (UX-2702)
// ---------------------------------------------------------------------------

/// GET /api/v1/agents/running — agents currently executing a run.
pub(crate) async fn list_running_agents_handler() -> ApiResult<Value> {
    let agents = brainiak_agents::list_running_agents();
    let items: Vec<Value> = agents
        .iter()
        .map(|a| {
            json!({
                "agent_id": a.agent_id,
                "workspace_id": a.workspace_id,
                "task": a.task,
                "started_at": a.started_at.to_rfc3339(),
            })
        })
        .collect();
    Ok(Json(json!({ "agents": items, "count": items.len() })))
}

/// POST /api/v1/agents/{id}/cancel — cancel a running agent.
///
/// Idempotent by design: cancelling an unknown or already-finished agent
/// returns `{"status": "noop"}` (200), a live cancellation returns
/// `{"status": "cancelled"}`. Both paths are auditable.
pub(crate) async fn cancel_agent_handler(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let db_path = state
        .base_dir
        .join("auth.db")
        .to_str()
        .ok_or_else(|| ApiError(anyhow::anyhow!("invalid db path")))?
        .to_string();
    match brainiak_agents::cancel_agent(&id, "dashboard", &db_path) {
        Ok(true) => Ok(Json(json!({ "status": "cancelled", "agent_id": id }))),
        Ok(false) => Ok(Json(json!({ "status": "noop", "agent_id": id }))),
        Err(e) => Err(ApiError(e)),
    }
}

pub(crate) async fn ops_audit_knowledge(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;

    let total_facts: i64 = storage
        .query_one("SELECT COUNT(*) FROM memory_facts", &[])
        .unwrap_or(0);

    let facts_without_themes: i64 = storage
        .query_one(
            "SELECT COUNT(*) FROM memory_facts WHERE themes='[]' OR themes IS NULL",
            &[],
        )
        .unwrap_or(0);

    let facts_no_workspace: i64 = storage
        .query_one(
            "SELECT COUNT(*) FROM memory_facts WHERE workspace_id='' OR workspace_id IS NULL",
            &[],
        )
        .unwrap_or(0);

    let dup_facts: i64 = storage.query_one(
        "SELECT COUNT(*) FROM (SELECT fact FROM memory_facts GROUP BY fact HAVING COUNT(*) > 1)", &[],
    ).unwrap_or(0);

    let categories = storage
        .query_map(
            "SELECT category, COUNT(*) as c FROM memory_facts GROUP BY category",
            &[],
            |row| {
                let cat: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok(json!({"category": cat, "count": count}))
            },
        )
        .unwrap_or_default();

    Ok(Json(json!({
        "total_facts": total_facts,
        "facts_without_themes": facts_without_themes,
        "facts_without_workspace": facts_no_workspace,
        "duplicate_facts": dup_facts,
        "categories": categories,
    })))
}
