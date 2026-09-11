//! audit handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Audit
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct AuditQuery {
    workspace_id: Option<String>,
    event_type: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
}

pub(crate) async fn list_audit_events(
    State(state): State<SharedState>,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let events = storage.search_audit_events(
        q.workspace_id.as_deref().filter(|w| !w.is_empty()),
        q.event_type.as_deref(),
        q.date_from.as_deref(),
        q.date_to.as_deref(),
        500,
    )?;
    let count = events.len();
    Ok(Json(
        serde_json::json!({ "events": events, "count": count }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct AuditExportQuery {
    workspace_id: Option<String>,
    event_type: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    #[serde(default)]
    format: String,
}

pub(crate) async fn export_audit_csv(
    State(state): State<SharedState>,
    Query(q): Query<AuditExportQuery>,
) -> Result<Response, ApiError> {
    if q.format != "csv" {
        return Err(ApiError(anyhow::anyhow!(
            "unsupported format: {}",
            q.format
        )));
    }
    let storage = state.get_storage()?;
    let csv = storage.export_audit_csv(
        q.workspace_id.as_deref().filter(|w| !w.is_empty()),
        q.event_type.as_deref(),
        q.date_from.as_deref(),
        q.date_to.as_deref(),
    )?;
    // SEC: sanitize filename parts — user-controlled date params could contain
    // CR/LF, which makes Response::builder().unwrap() panic the handler.
    let safe = |s: &str| {
        let cleaned: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if cleaned.is_empty() {
            "all".to_string()
        } else {
            cleaned
        }
    };
    let filename = format!(
        "audit-{}-{}.csv",
        safe(q.date_from.as_deref().unwrap_or("all")),
        safe(q.date_to.as_deref().unwrap_or("all")),
    );
    Response::builder()
        .header("content-type", "text/csv; charset=utf-8")
        .header(
            "content-disposition",
            format!("attachment; filename=\"{filename}\""),
        )
        .body(Body::from(csv))
        .map_err(|e| ApiError(anyhow::anyhow!("failed to build response: {e}")))
}

// ---------------------------------------------------------------------------
