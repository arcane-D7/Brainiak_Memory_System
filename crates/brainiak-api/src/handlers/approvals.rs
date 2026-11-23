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
    // S106-002: the audit (including the "empty themes means []" invariant)
    // is a domain query; this handler only formats it.
    let db_path = state.get_storage()?.db_path();
    let audit = brainiak_memory::knowledge_audit_db(&db_path)?;
    let categories: Vec<Value> = audit
        .categories
        .iter()
        .map(|c| json!({"category": c.category, "count": c.count}))
        .collect();

    Ok(Json(json!({
        "total_facts": audit.total_facts,
        "facts_without_themes": audit.facts_without_themes,
        "facts_without_workspace": audit.facts_without_workspace,
        "duplicate_facts": audit.duplicate_facts,
        "categories": categories,
    })))
}
