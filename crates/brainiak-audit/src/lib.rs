use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub event_type: String,
    pub workspace_id: String,
    pub detail: String,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Flat-file backend (kept for backward compatibility / offline fallback)
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// SQLite backend — writes to the shared auth.db audit_events table.
// The table is created by brainiak-storage's migration; this crate only writes.
// ---------------------------------------------------------------------------

/// Append an audit event directly to the SQLite database at `db_path`.
/// Uses the `audit_events` table (created by `brainiak-storage` migrations).
///
/// `actor` should identify who triggered the action (e.g. "cli", "mcp", "api").
/// `decision` should be "allow" or "deny".
pub fn append_event_db(
    db_path: &str,
    event_type: &str,
    workspace_id: &str,
    detail: &str,
    actor: &str,
    decision: &str,
) -> Result<()> {
    let conn = rusqlite::Connection::open(db_path)?;
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    let id = format!("aud_{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO audit_events(id,event_type,workspace_id,detail,actor,decision,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        rusqlite::params![id, event_type, workspace_id, detail, actor, decision, now],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_file_roundtrip() {
        let path = std::env::temp_dir()
            .join(format!("brainiak-audit-test-{}.json", Uuid::new_v4()))
            .to_string_lossy()
            .into_owned();
        append_event(&path, "test.event", "ws1", "detail text").unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let events: Vec<AuditEvent> = serde_json::from_str(&raw).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "test.event");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_append() {
        let db_path = std::env::temp_dir()
            .join(format!("brainiak-audit-test-{}.db", Uuid::new_v4()))
            .to_string_lossy()
            .into_owned();
        // Create the table manually for the test (normally done by brainiak-storage)
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS audit_events (
               id TEXT PRIMARY KEY, event_type TEXT NOT NULL,
               workspace_id TEXT NOT NULL, detail TEXT NOT NULL,
               actor TEXT NOT NULL DEFAULT 'system',
               decision TEXT NOT NULL DEFAULT 'allow',
               created_at TEXT NOT NULL
             );",
        )
        .unwrap();
        drop(conn);

        append_event_db(&db_path, "test.db.event", "ws1", "detail", "cli", "allow").unwrap();

        let conn2 = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn2
            .query_row("SELECT COUNT(*) FROM audit_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let _ = std::fs::remove_file(db_path);
    }
}
