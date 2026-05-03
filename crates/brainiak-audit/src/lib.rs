use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub event_type: String,
    pub workspace_id: String,
    pub detail: String,
    pub created_at: String,
}

pub fn append_event(path: &str, event_type: &str, workspace_id: &str, detail: &str) -> Result<()> {
    let mut events: Vec<AuditEvent> = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    events.push(AuditEvent {
        event_type: event_type.to_string(),
        workspace_id: workspace_id.to_string(),
        detail: detail.to_string(),
        created_at: Utc::now().to_rfc3339(),
    });

    std::fs::write(path, serde_json::to_vec_pretty(&events)?)?;
    Ok(())
}
