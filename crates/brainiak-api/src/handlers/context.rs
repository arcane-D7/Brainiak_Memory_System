//! context handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Context (MCP)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct PrepareContextRequest {
    workspace_id: String,
    task: String,
}

pub(crate) async fn prepare_context(
    State(state): State<SharedState>,
    Json(req): Json<PrepareContextRequest>,
) -> ApiResult<Value> {
    let (index, tool_req) = {
        let index = brainiak_mcp::cache::get_or_load_index(
            &state.base_dir.to_string_lossy(),
            &req.workspace_id,
        )
        .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));
        let tool_req = brainiak_core::ToolRequest {
            workspace_id: req.workspace_id.clone(),
            project_id: None,
            tool: "prepare_context_pack".to_string(),
            args: json!({
                "task": req.task,
                "memory_path": state.base_dir.join("workspaces").join(&req.workspace_id).join("memory.json").to_string_lossy(),
                "db_path": state.base_dir.join("auth.db").to_string_lossy()
            }),
            request_id: Uuid::new_v4().to_string(),
        };
        (index, tool_req)
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, index)
        .await
        .map_err(|e| anyhow::anyhow!("spawn_blocking join error: {e}"))?;
    Ok(Json(resp.data))
}

// ---------------------------------------------------------------------------
// PII redaction overrides (UX-2801)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct PiiOverrideBody {
    pub workspace: String,
    pub file: String,
    pub line: i64,
    pub pii_type: String,
}

/// POST /api/v1/context/pii-override — persist a user-approved exception to
/// PII redaction. Respected on every subsequent context-pack generation.
pub(crate) async fn add_pii_override(
    State(state): State<SharedState>,
    Json(body): Json<PiiOverrideBody>,
) -> Result<Json<Value>, ApiError> {
    let storage = state.get_storage()?;
    let override_ = brainiak_storage::PiiOverride {
        id: Uuid::new_v4().to_string(),
        workspace_id: body.workspace.clone(),
        file: body.file.clone(),
        line: body.line,
        pii_type: body.pii_type.clone(),
        created_at: chrono::Utc::now().to_rfc3339(),
        created_by: "user".to_string(),
    };
    storage.add_pii_override(&override_)?;

    // Audit the override decision (UX-2801 acceptance criterion).
    let audit = brainiak_storage::StoredAuditEvent {
        id: Uuid::new_v4().to_string(),
        event_type: "pii_override".to_string(),
        workspace_id: body.workspace.clone(),
        detail: format!(
            "PII redaction override added: {} L{} ({})",
            body.file, body.line, body.pii_type
        ),
        actor: "user".to_string(),
        decision: "allow".to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    let _ = storage.append_audit_event(&audit);

    Ok(Json(json!({
        "status": "added",
        "id": override_.id,
    })))
}

/// GET /api/v1/context/pii-override/{workspace} — list overrides.
pub(crate) async fn list_pii_overrides(
    State(state): State<SharedState>,
    Path(workspace_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let storage = state.get_storage()?;
    let overrides = storage.list_pii_overrides(&workspace_id)?;
    let items: Vec<Value> = overrides
        .iter()
        .map(|o| {
            json!({
                "id": o.id,
                "workspace": o.workspace_id,
                "file": o.file,
                "line": o.line,
                "pii_type": o.pii_type,
                "created_at": o.created_at,
                "created_by": o.created_by,
            })
        })
        .collect();
    Ok(Json(json!({ "overrides": items, "count": items.len() })))
}

/// DELETE /api/v1/context/pii-override/{workspace}/{id}
pub(crate) async fn remove_pii_override(
    State(state): State<SharedState>,
    Path((workspace_id, id)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let storage = state.get_storage()?;
    let n = storage.remove_pii_override(&workspace_id, &id)?;
    Ok(Json(json!({
        "status": if n > 0 { "removed" } else { "not_found" },
    })))
}
