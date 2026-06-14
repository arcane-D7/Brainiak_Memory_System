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

    /// Search audit events with optional filters for event_type, date range, and workspace.
    /// All params are optional; empty/None means no filter on that dimension.
    pub fn search_audit_events(
        &self,
        workspace_id: Option<&str>,
        event_type: Option<&str>,
        date_from: Option<&str>,
        date_to: Option<&str>,
        limit: usize,
    ) -> Result<Vec<StoredAuditEvent>> {
        let mut conditions = vec!["1=1".to_string()];
        let mut query_params: Vec<Box<dyn rusqlite::ToSql>> = vec![];

        if let Some(ws) = workspace_id {
            conditions.push("workspace_id = ?".to_string());
            query_params.push(Box::new(ws.to_string()));
        }
        if let Some(et) = event_type {
            conditions.push("event_type = ?".to_string());
            query_params.push(Box::new(et.to_string()));
        }
        if let Some(from) = date_from {
            conditions.push("created_at >= ?".to_string());
            query_params.push(Box::new(format!("{}T00:00:00Z", from)));
        }
        if let Some(to) = date_to {
            conditions.push("created_at <= ?".to_string());
            query_params.push(Box::new(format!("{}T23:59:59Z", to)));
        }

        let sql = format!(
            "SELECT id,event_type,workspace_id,detail,actor,decision,created_at
             FROM audit_events
             WHERE {}
             ORDER BY created_at DESC
             LIMIT {}",
            conditions.join(" AND "),
            limit
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let params_ref: Vec<&dyn rusqlite::ToSql> = query_params
            .iter()
            .map(|p| p.as_ref() as &dyn rusqlite::ToSql)
            .collect();
        let rows = stmt.query_map(&params_ref[..], |row| {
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

    /// Export audit events as CSV with the same filters as search_audit_events.
    pub fn export_audit_csv(
        &self,
        workspace_id: Option<&str>,
        event_type: Option<&str>,
        date_from: Option<&str>,
        date_to: Option<&str>,
    ) -> Result<String> {
        let events =
            self.search_audit_events(workspace_id, event_type, date_from, date_to, 10000)?;
        let mut csv = String::from("id,event_type,workspace_id,detail,actor,decision,created_at\n");
        for e in events {
            csv.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_escape(&e.id),
                csv_escape(&e.event_type),
                csv_escape(&e.workspace_id),
                csv_escape(&e.detail),
                csv_escape(&e.actor),
                csv_escape(&e.decision),
                csv_escape(&e.created_at),
            ));
        }
        Ok(csv)
    }
}

fn csv_escape(s: &str) -> String {
    let needs_quote = s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r');
    if needs_quote {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
