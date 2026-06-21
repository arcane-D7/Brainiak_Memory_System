//! Sanitized response log storage (UX-4401).

use crate::{Result, Storage, StoredResponse};
use rusqlite::params;

impl Storage {
    pub fn append_response(&self, row: &StoredResponse) -> Result<()> {
        self.conn.execute(
            "INSERT INTO responses (id, request_id, response_summary, input_tokens, output_tokens, latency_ms, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                row.id,
                row.request_id,
                row.response_summary,
                row.input_tokens,
                row.output_tokens,
                row.latency_ms,
                row.timestamp,
            ],
        )?;
        Ok(())
    }

    pub fn list_responses(&self, limit: usize) -> Result<Vec<StoredResponse>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, response_summary, input_tokens, output_tokens, latency_ms, timestamp
             FROM responses ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(StoredResponse {
                id: row.get(0)?,
                request_id: row.get(1)?,
                response_summary: row.get(2)?,
                input_tokens: row.get::<_, i64>(3)? as u32,
                output_tokens: row.get::<_, i64>(4)? as u32,
                latency_ms: row.get::<_, i64>(5)? as u64,
                timestamp: row.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn get_response_by_request(&self, request_id: &str) -> Result<Option<StoredResponse>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, response_summary, input_tokens, output_tokens, latency_ms, timestamp
             FROM responses WHERE request_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![request_id], |row| {
            Ok(StoredResponse {
                id: row.get(0)?,
                request_id: row.get(1)?,
                response_summary: row.get(2)?,
                input_tokens: row.get::<_, i64>(3)? as u32,
                output_tokens: row.get::<_, i64>(4)? as u32,
                latency_ms: row.get::<_, i64>(5)? as u64,
                timestamp: row.get(6)?,
            })
        })?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }
}
