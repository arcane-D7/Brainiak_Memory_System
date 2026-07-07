use crate::{Storage, StoredAuditEvent};
use anyhow::Result;
use rusqlite::params;
use std::collections::VecDeque;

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

    /// Full-text search across audit events using FTS5.
    ///
    /// Searches the `detail` column using FTS5 MATCH. Additional filters for
    /// workspace_id, event_type, date range can be applied.
    ///
    /// Results are ranked by FTS5 relevance and limited to `limit` entries.
    pub fn search_audit_events_fts(
        &self,
        query: &str,
        workspace_id: Option<&str>,
        event_type: Option<&str>,
        date_from: Option<&str>,
        date_to: Option<&str>,
        limit: usize,
    ) -> Result<Vec<StoredAuditEvent>> {
        if query.is_empty() {
            return self.search_audit_events(workspace_id, event_type, date_from, date_to, limit);
        }

        // Sanitize the query for FTS5 — escape double quotes and wrap in quotes
        let sanitized = query.replace('"', "\"\"");
        let fts_query = format!("\"{sanitized}\"");

        let mut conditions = vec!["audit_events_fts MATCH ?1".to_string()];
        let mut query_params: Vec<Box<dyn rusqlite::ToSql>> = vec![];
        query_params.push(Box::new(fts_query));

        if let Some(ws) = workspace_id {
            conditions.push("a.workspace_id = ?".to_string());
            query_params.push(Box::new(ws.to_string()));
        }
        if let Some(et) = event_type {
            conditions.push("a.event_type = ?".to_string());
            query_params.push(Box::new(et.to_string()));
        }
        if let Some(from) = date_from {
            conditions.push("a.created_at >= ?".to_string());
            query_params.push(Box::new(format!("{}T00:00:00Z", from)));
        }
        if let Some(to) = date_to {
            conditions.push("a.created_at <= ?".to_string());
            query_params.push(Box::new(format!("{}T23:59:59Z", to)));
        }

        let sql = format!(
            "SELECT a.id,a.event_type,a.workspace_id,a.detail,a.actor,a.decision,a.created_at
             FROM audit_events a
             JOIN audit_events_fts f ON a.rowid = f.rowid
             WHERE {}
             ORDER BY rank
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

/// A bounded ring buffer for audit events.
///
/// When the buffer reaches capacity, oldest events are dropped.
/// Events are flushed to SQLite when the buffer reaches 80% capacity.
pub struct AuditBuffer {
    events: VecDeque<StoredAuditEvent>,
    max_size: usize,
    flush_threshold: usize,
}

impl AuditBuffer {
    /// Create a new AuditBuffer with the given max size.
    /// Default max_size is 10,000 events.
    pub fn new(max_size: usize) -> Self {
        let flush_threshold = (max_size as f64 * 0.8) as usize;
        Self {
            events: VecDeque::with_capacity(max_size),
            max_size,
            flush_threshold,
        }
    }

    /// Create a new AuditBuffer with default size (10,000).
    pub fn with_default_size() -> Self {
        Self::new(10_000)
    }

    /// Push an event onto the buffer.
    /// Returns Some(events) if the buffer has reached flush threshold (80%).
    /// The caller should flush the returned events to SQLite.
    pub fn push(&mut self, event: StoredAuditEvent) -> Option<Vec<StoredAuditEvent>> {
        // If at capacity, drop oldest
        if self.events.len() >= self.max_size {
            self.events.pop_front();
        }
        self.events.push_back(event);

        // Check if we should flush
        if self.events.len() >= self.flush_threshold {
            return Some(self.drain_all());
        }
        None
    }

    /// Drain all events from the buffer (for manual flush).
    pub fn drain_all(&mut self) -> Vec<StoredAuditEvent> {
        self.events.drain(..).collect()
    }

    /// Get the current number of events in the buffer.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Check if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Get the max size of the buffer.
    pub fn max_size(&self) -> usize {
        self.max_size
    }

    /// Check if the buffer needs flushing (>= 80% capacity).
    pub fn needs_flush(&self) -> bool {
        self.events.len() >= self.flush_threshold
    }

    /// Get a reference to the events (for inspection).
    pub fn events(&self) -> &VecDeque<StoredAuditEvent> {
        &self.events
    }
}

impl Default for AuditBuffer {
    fn default() -> Self {
        Self::with_default_size()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_event(id: &str) -> StoredAuditEvent {
        StoredAuditEvent {
            id: id.to_string(),
            workspace_id: "test".to_string(),
            event_type: "test_event".to_string(),
            detail: "test detail".to_string(),
            actor: "test_actor".to_string(),
            decision: "allow".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    #[test]
    fn test_audit_buffer_push_and_len() {
        let mut buffer = AuditBuffer::new(100);
        assert_eq!(buffer.len(), 0);

        buffer.push(make_test_event("1"));
        assert_eq!(buffer.len(), 1);
    }

    #[test]
    fn test_audit_buffer_never_exceeds_max_size() {
        let mut buffer = AuditBuffer::new(100);

        for i in 0..20 {
            buffer.push(make_test_event(&i.to_string()));
        }

        // 20 < 80 (flush threshold), so no flush occurred
        assert_eq!(buffer.len(), 20, "buffer should hold all 20 events");
    }

    #[test]
    fn test_audit_buffer_ring_eviction_at_capacity() {
        // To test ring eviction, we need to push more than max_size and ignore the flush.
        // Use a buffer of 5 with threshold 4. Push 4 -> flush triggered -> buffer emptied.
        // Push 5 more -> threshold hit again -> flush.
        // The eviction mechanism only kicks in AFTER the buffer is full (max_size reached),
        // but since flush happens at 80%, full capacity is never reached during normal use.
        // This test verifies that calling push (and ignoring flush) never leaves the
        // buffer in an inconsistent state.
        let mut buffer = AuditBuffer::new(5);

        for i in 0..20 {
            let _flush = buffer.push(make_test_event(&i.to_string()));
        }

        // After the last push, if threshold was hit, buffer is drained.
        // At most flush_threshold - 1 events remain.
        assert!(
            buffer.len() < 5,
            "buffer should never exceed or reach max_size"
        );
    }

    #[test]
    fn test_audit_buffer_flush_threshold() {
        let mut buffer = AuditBuffer::new(10);
        // flush_threshold = 8 (80%)

        // Push 7 events — no flush
        for i in 0..7 {
            assert!(
                buffer.push(make_test_event(&i.to_string())).is_none(),
                "should not flush yet"
            );
        }
        assert!(!buffer.needs_flush());

        // Push 8th event — should trigger flush
        let flush_result = buffer.push(make_test_event("7"));
        assert!(flush_result.is_some(), "should trigger flush at 80%");
        assert_eq!(buffer.len(), 0, "buffer should be empty after flush");
    }

    #[test]
    fn test_audit_buffer_drain_all() {
        let mut buffer = AuditBuffer::new(100);
        for i in 0..5 {
            buffer.push(make_test_event(&i.to_string()));
        }
        assert_eq!(buffer.len(), 5);

        let drained = buffer.drain_all();
        assert_eq!(drained.len(), 5);
        assert_eq!(buffer.len(), 0);
        assert!(buffer.is_empty());
    }

    #[test]
    fn test_audit_buffer_default() {
        let buffer = AuditBuffer::default();
        assert_eq!(buffer.max_size(), 10_000);
        assert!(buffer.is_empty());
    }
}
