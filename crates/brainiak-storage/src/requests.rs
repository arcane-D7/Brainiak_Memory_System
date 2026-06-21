//! Raw request log storage (UX-4401).

use crate::{Result, Storage, StoredRequest};
use rusqlite::params;

impl Storage {
    pub fn append_request(&self, row: &StoredRequest) -> Result<()> {
        self.conn.execute(
            "INSERT INTO requests (id, request_id, conversation_id, workspace_id, model, provider, timestamp, status, streaming)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                row.id,
                row.request_id,
                row.conversation_id,
                row.workspace_id,
                row.model,
                row.provider,
                row.timestamp,
                row.status,
                row.streaming as i32,
            ],
        )?;
        Ok(())
    }

    pub fn list_requests(&self, limit: usize) -> Result<Vec<StoredRequest>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, conversation_id, workspace_id, model, provider, timestamp, status, streaming
             FROM requests ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(StoredRequest {
                id: row.get(0)?,
                request_id: row.get(1)?,
                conversation_id: row.get(2)?,
                workspace_id: row.get(3)?,
                model: row.get(4)?,
                provider: row.get(5)?,
                timestamp: row.get(6)?,
                status: row.get::<_, i64>(7)? as u16,
                streaming: row.get::<_, i64>(8)? != 0,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn list_requests_by_conversation(
        &self,
        conversation_id: &str,
        limit: usize,
    ) -> Result<Vec<StoredRequest>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, conversation_id, workspace_id, model, provider, timestamp, status, streaming
             FROM requests WHERE conversation_id = ?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![conversation_id, limit as i64], |row| {
            Ok(StoredRequest {
                id: row.get(0)?,
                request_id: row.get(1)?,
                conversation_id: row.get(2)?,
                workspace_id: row.get(3)?,
                model: row.get(4)?,
                provider: row.get(5)?,
                timestamp: row.get(6)?,
                status: row.get::<_, i64>(7)? as u16,
                streaming: row.get::<_, i64>(8)? != 0,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}
