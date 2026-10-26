//! HITL approval queue persistence (UX-2703).
//!
//! The approval queue used to live in a process-local
//! `Mutex<Vec<ApprovalRequest>>`; a restart silently dropped every pending
//! request. This module moves the queue to the shared SQLite database so
//! pending approvals survive server restarts, with expiry auto-flattening
//! on read.

use crate::{Storage, StoredApprovalRequest};
use anyhow::Result;
use rusqlite::params;

impl Storage {
    /// Insert a new pending approval request.
    pub fn insert_approval_request(&self, req: &StoredApprovalRequest) -> Result<()> {
        self.conn.execute(
            "INSERT INTO approval_requests
               (id, agent_id, tool_name, arguments, reason, workspace_id,
                created_at, expires_at, status, resolved_at, resolved_by)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                req.id,
                req.agent_id,
                req.tool_name,
                req.arguments,
                req.reason,
                req.workspace_id,
                req.created_at,
                req.expires_at,
                req.status,
                req.resolved_at,
                req.resolved_by,
            ],
        )?;
        Ok(())
    }

    /// List requests by status, oldest first. When `status` is `pending`,
    /// rows whose `expires_at` has passed are lazily flipped to `expired`
    /// before the query so callers never see stale pending approvals.
    pub fn list_approval_requests(&self, status: &str) -> Result<Vec<StoredApprovalRequest>> {
        if status == "pending" {
            self.expire_stale_approvals()?;
        }
        let mut stmt = self.conn.prepare(
            "SELECT id, agent_id, tool_name, arguments, reason, workspace_id,
                    created_at, expires_at, status, resolved_at, resolved_by
             FROM approval_requests WHERE status = ?1
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![status], map_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Flip pending approvals whose expiry has passed to `expired`.
    /// Returns the number of rows expired.
    pub fn expire_stale_approvals(&self) -> Result<usize> {
        let now = chrono::Utc::now().to_rfc3339();
        let n = self.conn.execute(
            "UPDATE approval_requests
             SET status = 'expired', resolved_at = ?1
             WHERE status = 'pending' AND expires_at < ?1",
            params![now],
        )?;
        Ok(n)
    }

    /// Resolve (approve/deny) a pending request.
    ///
    /// Fails when the request does not exist, is already resolved, or has
    /// expired — the caller surfaces the error to the dashboard.
    pub fn resolve_approval_request(
        &self,
        id: &str,
        approved: bool,
        resolved_by: &str,
    ) -> Result<()> {
        self.expire_stale_approvals()?;
        let now = chrono::Utc::now().to_rfc3339();
        let new_status = if approved { "approved" } else { "denied" };
        let n = self.conn.execute(
            "UPDATE approval_requests
             SET status = ?2, resolved_at = ?3, resolved_by = ?4
             WHERE id = ?1 AND status = 'pending'",
            params![id, new_status, now, resolved_by],
        )?;
        if n == 0 {
            // Distinguish not-found from already-resolved for a clean error.
            let existing: Option<String> = self
                .conn
                .query_row(
                    "SELECT status FROM approval_requests WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
            return match existing {
                None => Err(anyhow::anyhow!("request not found")),
                Some(status) => Err(anyhow::anyhow!("request already resolved ({status})")),
            };
        }
        Ok(())
    }

    /// Fetch a single request by id (any status).
    pub fn get_approval_request(&self, id: &str) -> Result<Option<StoredApprovalRequest>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, agent_id, tool_name, arguments, reason, workspace_id,
                    created_at, expires_at, status, resolved_at, resolved_by
             FROM approval_requests WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        match rows.next()? {
            Some(row) => Ok(Some(map_row(row)?)),
            None => Ok(None),
        }
    }
}

fn map_row(row: &rusqlite::Row<'_>) -> std::result::Result<StoredApprovalRequest, rusqlite::Error> {
    Ok(StoredApprovalRequest {
        id: row.get(0)?,
        agent_id: row.get(1)?,
        tool_name: row.get(2)?,
        arguments: row.get(3)?,
        reason: row.get(4)?,
        workspace_id: row.get(5)?,
        created_at: row.get(6)?,
        expires_at: row.get(7)?,
        status: row.get(8)?,
        resolved_at: row.get(9)?,
        resolved_by: row.get(10)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage() -> Storage {
        Storage::open(":memory:").unwrap()
    }

    fn pending(id: &str, expires_in_secs: i64) -> StoredApprovalRequest {
        let now = chrono::Utc::now();
        StoredApprovalRequest {
            id: id.to_string(),
            agent_id: "agent-1".to_string(),
            tool_name: "run_task".to_string(),
            arguments: r#"{"task":"cargo test"}"#.to_string(),
            reason: "destructive task".to_string(),
            workspace_id: "ws-1".to_string(),
            created_at: now.to_rfc3339(),
            expires_at: (now + chrono::Duration::seconds(expires_in_secs)).to_rfc3339(),
            status: "pending".to_string(),
            resolved_at: None,
            resolved_by: None,
        }
    }

    #[test]
    fn insert_and_list_pending() {
        let s = storage();
        s.insert_approval_request(&pending("a1", 300)).unwrap();
        let list = s.list_approval_requests("pending").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "a1");
        assert_eq!(list[0].status, "pending");
    }

    #[test]
    fn approvals_survive_reopen() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_string();
        {
            let s = Storage::open(&path).unwrap();
            s.insert_approval_request(&pending("a2", 3600)).unwrap();
        }
        // "Restart": open the same database again.
        let s2 = Storage::open(&path).unwrap();
        let list = s2.list_approval_requests("pending").unwrap();
        assert_eq!(list.len(), 1, "pending approvals must survive a restart");
        assert_eq!(list[0].id, "a2");
    }

    #[test]
    fn expired_approvals_auto_filtered() {
        let s = storage();
        // Expiry in the past — must flip to expired on read.
        s.insert_approval_request(&pending("a3", -60)).unwrap();
        let list = s.list_approval_requests("pending").unwrap();
        assert!(
            list.is_empty(),
            "expired requests must not appear as pending"
        );
        let expired = s.list_approval_requests("expired").unwrap();
        assert_eq!(expired.len(), 1);
    }

    #[test]
    fn resolve_approve_and_deny() {
        let s = storage();
        s.insert_approval_request(&pending("a4", 300)).unwrap();
        s.insert_approval_request(&pending("a5", 300)).unwrap();
        s.resolve_approval_request("a4", true, "user").unwrap();
        s.resolve_approval_request("a5", false, "user").unwrap();
        assert!(s.list_approval_requests("pending").unwrap().is_empty());
        let approved = s.list_approval_requests("approved").unwrap();
        let denied = s.list_approval_requests("denied").unwrap();
        assert_eq!(approved.len(), 1);
        assert_eq!(denied.len(), 1);
        assert_eq!(approved[0].resolved_by.as_deref(), Some("user"));
    }

    #[test]
    fn resolve_twice_fails() {
        let s = storage();
        s.insert_approval_request(&pending("a6", 300)).unwrap();
        s.resolve_approval_request("a6", true, "user").unwrap();
        let err = s.resolve_approval_request("a6", true, "user").unwrap_err();
        assert!(err.to_string().contains("already resolved"));
    }

    #[test]
    fn resolve_missing_fails() {
        let s = storage();
        let err = s
            .resolve_approval_request("nope", true, "user")
            .unwrap_err();
        assert!(err.to_string().contains("not found"));
    }

    #[test]
    fn resolve_expired_fails() {
        let s = storage();
        s.insert_approval_request(&pending("a7", -60)).unwrap();
        let err = s.resolve_approval_request("a7", true, "user").unwrap_err();
        assert!(
            err.to_string().contains("already resolved"),
            "expired pending rows must not be approvable"
        );
    }

    #[test]
    fn migration_is_idempotent() {
        // Opening the same database twice must not fail on the new table.
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_string();
        let _ = Storage::open(&path).unwrap();
        let _ = Storage::open(&path).unwrap();
    }
}
