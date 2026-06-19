//! Policy audit log storage — persists redaction/rehydration events to SQLite.
//!
//! This module provides CRUD operations for the `policy_audit_log` table.
//! Secrets are NEVER stored in clear text — only counts and metadata are persisted.

use crate::{Storage, StoredPolicyAuditEvent};
use anyhow::Result;
use rusqlite::params;

impl Storage {
    /// Appends a policy audit event to the `policy_audit_log` table.
    pub fn append_policy_audit_event(&self, event: &StoredPolicyAuditEvent) -> Result<()> {
        self.conn.execute(
            "INSERT INTO policy_audit_log(
                id, request_id, timestamp, workspace_id, provider, model,
                secrets_detected, secrets_redacted, pii_detected, blocked_items,
                rehydrated_items, policy_decision, reason
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                event.id,
                event.request_id,
                event.timestamp,
                event.workspace_id,
                event.provider,
                event.model,
                event.secrets_detected,
                event.secrets_redacted,
                event.pii_detected,
                event.blocked_items,
                event.rehydrated_items,
                event.policy_decision,
                event.reason,
            ],
        )?;
        Ok(())
    }

    /// Returns all policy audit events for a specific request ID.
    pub fn list_policy_audit_by_request(
        &self,
        request_id: &str,
    ) -> Result<Vec<StoredPolicyAuditEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, timestamp, workspace_id, provider, model,
                    secrets_detected, secrets_redacted, pii_detected, blocked_items,
                    rehydrated_items, policy_decision, reason
             FROM policy_audit_log WHERE request_id=?1 ORDER BY timestamp DESC",
        )?;
        let rows = stmt.query_map(params![request_id], |row| {
            Ok(StoredPolicyAuditEvent {
                id: row.get(0)?,
                request_id: row.get(1)?,
                timestamp: row.get(2)?,
                workspace_id: row.get(3)?,
                provider: row.get(4)?,
                model: row.get(5)?,
                secrets_detected: row.get(6)?,
                secrets_redacted: row.get(7)?,
                pii_detected: row.get(8)?,
                blocked_items: row.get(9)?,
                rehydrated_items: row.get(10)?,
                policy_decision: row.get(11)?,
                reason: row.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Returns all policy audit events for a specific workspace.
    pub fn list_policy_audit_by_workspace(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> Result<Vec<StoredPolicyAuditEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, timestamp, workspace_id, provider, model,
                    secrets_detected, secrets_redacted, pii_detected, blocked_items,
                    rehydrated_items, policy_decision, reason
             FROM policy_audit_log WHERE workspace_id=?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workspace_id, limit as i64], |row| {
            Ok(StoredPolicyAuditEvent {
                id: row.get(0)?,
                request_id: row.get(1)?,
                timestamp: row.get(2)?,
                workspace_id: row.get(3)?,
                provider: row.get(4)?,
                model: row.get(5)?,
                secrets_detected: row.get(6)?,
                secrets_redacted: row.get(7)?,
                pii_detected: row.get(8)?,
                blocked_items: row.get(9)?,
                rehydrated_items: row.get(10)?,
                policy_decision: row.get(11)?,
                reason: row.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Returns policy audit events within a date range.
    pub fn search_policy_audit(
        &self,
        workspace_id: Option<&str>,
        date_from: Option<&str>,
        date_to: Option<&str>,
        limit: usize,
    ) -> Result<Vec<StoredPolicyAuditEvent>> {
        let mut conditions = vec!["1=1".to_string()];
        let mut query_params: Vec<Box<dyn rusqlite::ToSql>> = vec![];

        if let Some(ws) = workspace_id {
            conditions.push("workspace_id = ?".to_string());
            query_params.push(Box::new(ws.to_string()));
        }
        if let Some(from) = date_from {
            conditions.push("timestamp >= ?".to_string());
            query_params.push(Box::new(format!("{}T00:00:00Z", from)));
        }
        if let Some(to) = date_to {
            conditions.push("timestamp <= ?".to_string());
            query_params.push(Box::new(format!("{}T23:59:59Z", to)));
        }

        let sql = format!(
            "SELECT id, request_id, timestamp, workspace_id, provider, model,
                    secrets_detected, secrets_redacted, pii_detected, blocked_items,
                    rehydrated_items, policy_decision, reason
             FROM policy_audit_log
             WHERE {}
             ORDER BY timestamp DESC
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
            Ok(StoredPolicyAuditEvent {
                id: row.get(0)?,
                request_id: row.get(1)?,
                timestamp: row.get(2)?,
                workspace_id: row.get(3)?,
                provider: row.get(4)?,
                model: row.get(5)?,
                secrets_detected: row.get(6)?,
                secrets_redacted: row.get(7)?,
                pii_detected: row.get(8)?,
                blocked_items: row.get(9)?,
                rehydrated_items: row.get(10)?,
                policy_decision: row.get(11)?,
                reason: row.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Storage;

    fn in_memory() -> Storage {
        Storage::open(":memory:").unwrap()
    }

    fn make_event(request_id: &str, workspace_id: Option<&str>) -> StoredPolicyAuditEvent {
        StoredPolicyAuditEvent {
            id: uuid::Uuid::new_v4().to_string(),
            request_id: request_id.to_string(),
            timestamp: chrono::Utc::now().to_rfc3339(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: "umans".to_string(),
            model: "kimi".to_string(),
            secrets_detected: 3,
            secrets_redacted: 3,
            pii_detected: 0,
            blocked_items: 0,
            rehydrated_items: 0,
            policy_decision: "redact".to_string(),
            reason: "Redacted 3 of 3 detected secrets".to_string(),
        }
    }

    #[test]
    fn append_and_retrieve_by_request() {
        let storage = in_memory();
        let event = make_event("req_1", Some("ws_1"));
        storage.append_policy_audit_event(&event).unwrap();

        let retrieved = storage.list_policy_audit_by_request("req_1").unwrap();
        assert_eq!(retrieved.len(), 1);
        assert_eq!(retrieved[0].request_id, "req_1");
        assert_eq!(retrieved[0].secrets_detected, 3);
        assert_eq!(retrieved[0].secrets_redacted, 3);
    }

    #[test]
    fn retrieve_by_workspace() {
        let storage = in_memory();
        storage
            .append_policy_audit_event(&make_event("req_1", Some("ws_a")))
            .unwrap();
        storage
            .append_policy_audit_event(&make_event("req_2", Some("ws_b")))
            .unwrap();
        storage
            .append_policy_audit_event(&make_event("req_3", Some("ws_a")))
            .unwrap();

        let ws_a = storage.list_policy_audit_by_workspace("ws_a", 100).unwrap();
        assert_eq!(ws_a.len(), 2);
    }

    #[test]
    fn search_with_date_range() {
        let storage = in_memory();
        let mut event = make_event("req_1", Some("ws_1"));
        event.timestamp = "2026-06-19T12:00:00Z".to_string();
        storage.append_policy_audit_event(&event).unwrap();

        let results = storage
            .search_policy_audit(Some("ws_1"), Some("2026-06-19"), Some("2026-06-19"), 100)
            .unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn search_returns_empty_for_no_match() {
        let storage = in_memory();
        storage
            .append_policy_audit_event(&make_event("req_1", Some("ws_1")))
            .unwrap();

        let results = storage
            .search_policy_audit(Some("nonexistent_ws"), None, None, 100)
            .unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn stores_multiple_events_for_same_request() {
        let storage = in_memory();
        storage
            .append_policy_audit_event(&make_event("req_1", Some("ws_1")))
            .unwrap();
        storage
            .append_policy_audit_event(&make_event("req_1", Some("ws_1")))
            .unwrap();

        let retrieved = storage.list_policy_audit_by_request("req_1").unwrap();
        assert_eq!(retrieved.len(), 2);
    }
}
