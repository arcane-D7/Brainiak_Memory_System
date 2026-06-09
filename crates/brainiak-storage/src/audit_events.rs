use crate::{Storage, StoredAuditEvent};
use anyhow::Result;
use rusqlite::params;

impl Storage {
    // --- audit_events ---

    pub fn append_audit_event(&self, event: &StoredAuditEvent) -> Result<()> {
        self.conn.execute(
            "INSERT INTO audit_events(id,event_type,workspace_id,detail,actor,decision,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                event.id,
                event.event_type,
                event.workspace_id,
                event.detail,
                event.actor,
                event.decision,
                event.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_audit_events(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> Result<Vec<StoredAuditEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,event_type,workspace_id,detail,actor,decision,created_at
             FROM audit_events WHERE workspace_id=?1 ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workspace_id, limit as i64], |row| {
            Ok(StoredAuditEvent {
                id: row.get(0)?,
                event_type: row.get(1)?,
                workspace_id: row.get(2)?,
                detail: row.get(3)?,
                actor: row.get(4)?,
                decision: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
