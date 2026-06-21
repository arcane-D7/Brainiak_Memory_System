//! Tool call event storage (UX-4401).

use crate::{Result, Storage, StoredToolEvent};
use rusqlite::params;

impl Storage {
    pub fn append_tool_event(&self, row: &StoredToolEvent) -> Result<()> {
        self.conn.execute(
            "INSERT INTO tool_events (id, request_id, tool_name, args_hash, result_status, duration_ms, redacted, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row.id,
                row.request_id,
                row.tool_name,
                row.args_hash,
                row.result_status,
                row.duration_ms,
                row.redacted as i32,
                row.timestamp,
            ],
        )?;
        Ok(())
    }

    pub fn list_tool_events(&self, limit: usize) -> Result<Vec<StoredToolEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, tool_name, args_hash, result_status, duration_ms, redacted, timestamp
             FROM tool_events ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(StoredToolEvent {
                id: row.get(0)?,
                request_id: row.get(1)?,
                tool_name: row.get(2)?,
                args_hash: row.get(3)?,
                result_status: row.get(4)?,
                duration_ms: row.get::<_, i64>(5)? as u64,
                redacted: row.get::<_, i64>(6)? != 0,
                timestamp: row.get(7)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn list_tool_events_by_request(&self, request_id: &str) -> Result<Vec<StoredToolEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, tool_name, args_hash, result_status, duration_ms, redacted, timestamp
             FROM tool_events WHERE request_id = ?1 ORDER BY timestamp",
        )?;
        let rows = stmt.query_map(params![request_id], |row| {
            Ok(StoredToolEvent {
                id: row.get(0)?,
                request_id: row.get(1)?,
                tool_name: row.get(2)?,
                args_hash: row.get(3)?,
                result_status: row.get(4)?,
                duration_ms: row.get::<_, i64>(5)? as u64,
                redacted: row.get::<_, i64>(6)? != 0,
                timestamp: row.get(7)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}
