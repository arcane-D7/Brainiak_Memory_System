//! Durable checkpoints, branches, and replay-safe resume (S103-001).
//!
//! Sessions already persist to SQLite (`memory_store.rs`); this module adds
//! the missing lifecycle contract around them: named checkpoints with parent
//! lineage, a resumable queue, resume validation, and deduplicated replay so
//! a re-delivered lifecycle event can never duplicate a mutation.

use anyhow::{Result, anyhow};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One durable checkpoint inside a harness session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredCheckpoint {
    pub checkpoint_id: String,
    pub session_id: String,
    /// Checkpoint this one branched from (empty at the session root).
    pub parent_checkpoint_id: String,
    pub branch: String,
    /// Last confirmed event sequence at checkpoint time.
    pub sequence: i64,
    pub summary: String,
    pub created_at: String,
}

/// A queued unit of work that survives restarts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueuedTask {
    pub queue_id: String,
    pub session_id: String,
    pub branch: String,
    pub task: String,
    pub status: String,
    pub created_at: String,
}

/// Result of replaying a batch of lifecycle events.
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReplayReport {
    pub accepted: Vec<i64>,
    pub duplicated: Vec<i64>,
    pub out_of_order: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResumeCheck {
    Sequence,
    Workspace,
    Model,
    Policy,
    Package,
}

impl ResumeCheck {
    pub fn all() -> BTreeSet<Self> {
        BTreeSet::from([
            Self::Sequence,
            Self::Workspace,
            Self::Model,
            Self::Policy,
            Self::Package,
        ])
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sequence => "sequence",
            Self::Workspace => "workspace",
            Self::Model => "model",
            Self::Policy => "policy",
            Self::Package => "package",
        }
    }
}

/// Inputs the resume path must validate before continuing a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeContext {
    pub session_id: String,
    pub from_sequence: i64,
    pub workspace_id: String,
    pub model_id: String,
    pub policy_id: String,
    pub package_version: String,
}

/// Persisted compatibility fingerprint checked on resume.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResumeFingerprint {
    pub session_id: String,
    pub workspace_id: String,
    pub model_id: String,
    pub policy_id: String,
    pub package_version: String,
}

pub struct LifecycleStore<'a> {
    conn: &'a Connection,
}

impl<'a> LifecycleStore<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    fn ensure_tables(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS harness_session_events (
                session_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                event_json TEXT NOT NULL,
                PRIMARY KEY(session_id, seq)
            );
            CREATE TABLE IF NOT EXISTS harness_checkpoints (
                checkpoint_id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                parent_checkpoint_id TEXT NOT NULL DEFAULT '',
                branch TEXT NOT NULL,
                sequence INTEGER NOT NULL,
                summary TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_checkpoints_session
                ON harness_checkpoints(session_id, created_at DESC);
            CREATE TABLE IF NOT EXISTS harness_task_queue (
                queue_id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                branch TEXT NOT NULL,
                task TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS harness_resume_fingerprints (
                session_id TEXT PRIMARY KEY,
                workspace_id TEXT NOT NULL,
                model_id TEXT NOT NULL,
                policy_id TEXT NOT NULL,
                package_version TEXT NOT NULL
            );",
        )?;
        Ok(())
    }

    /// Persist a checkpoint on the given branch. The branch's parent is the
    /// latest checkpoint recorded for that branch (or `from` when provided).
    pub fn create_checkpoint(
        &self,
        session_id: &str,
        branch: &str,
        from_parent: Option<&str>,
        sequence: i64,
        summary: &str,
    ) -> Result<StoredCheckpoint> {
        self.ensure_tables()?;
        if branch.trim().is_empty() {
            return Err(anyhow!("checkpoint branch must not be empty"));
        }
        if sequence < 0 {
            return Err(anyhow!("checkpoint sequence must not be negative"));
        }
        let parent = match from_parent {
            Some(id) => id.to_string(),
            None => self
                .latest_checkpoint(branch)?
                .map(|checkpoint| checkpoint.checkpoint_id)
                .unwrap_or_default(),
        };
        let checkpoint = StoredCheckpoint {
            checkpoint_id: format!("cp_{}", uuid::Uuid::new_v4()),
            session_id: session_id.to_string(),
            parent_checkpoint_id: parent,
            branch: branch.to_string(),
            sequence,
            summary: summary.to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.conn.execute(
            "INSERT INTO harness_checkpoints(
                checkpoint_id, session_id, parent_checkpoint_id, branch, sequence, summary, created_at
            ) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                checkpoint.checkpoint_id,
                checkpoint.session_id,
                checkpoint.parent_checkpoint_id,
                checkpoint.branch,
                checkpoint.sequence,
                checkpoint.summary,
                checkpoint.created_at,
            ],
        )?;
        Ok(checkpoint)
    }

    /// Latest checkpoint recorded on a branch.
    pub fn latest_checkpoint(&self, branch: &str) -> Result<Option<StoredCheckpoint>> {
        self.ensure_tables()?;
        let mut stmt = self.conn.prepare(
            "SELECT checkpoint_id, session_id, parent_checkpoint_id, branch, sequence, summary, created_at
             FROM harness_checkpoints WHERE branch = ?1
             ORDER BY created_at DESC, checkpoint_id DESC LIMIT 1",
        )?;
        let checkpoint = stmt
            .query_row(params![branch], |row| {
                Ok(StoredCheckpoint {
                    checkpoint_id: row.get(0)?,
                    session_id: row.get(1)?,
                    parent_checkpoint_id: row.get(2)?,
                    branch: row.get(3)?,
                    sequence: row.get(4)?,
                    summary: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .optional()?;
        Ok(checkpoint)
    }

    /// Walk a checkpoint lineage from `checkpoint_id` to the branch root.
    pub fn lineage(&self, checkpoint_id: &str) -> Result<Vec<StoredCheckpoint>> {
        self.ensure_tables()?;
        let mut lineage = Vec::new();
        let mut current = Some(checkpoint_id.to_string());
        let mut guard = 0;
        while let Some(id) = current {
            guard += 1;
            if guard > 1024 {
                return Err(anyhow!("checkpoint lineage exceeded 1024 hops"));
            }
            let mut stmt = self.conn.prepare(
                "SELECT checkpoint_id, session_id, parent_checkpoint_id, branch, sequence, summary, created_at
                 FROM harness_checkpoints WHERE checkpoint_id = ?1",
            )?;
            let Some(checkpoint) = stmt
                .query_row(params![id], |row| {
                    Ok(StoredCheckpoint {
                        checkpoint_id: row.get(0)?,
                        session_id: row.get(1)?,
                        parent_checkpoint_id: row.get(2)?,
                        branch: row.get(3)?,
                        sequence: row.get(4)?,
                        summary: row.get(5)?,
                        created_at: row.get(6)?,
                    })
                })
                .optional()?
            else {
                break;
            };
            current = if checkpoint.parent_checkpoint_id.is_empty() {
                None
            } else {
                Some(checkpoint.parent_checkpoint_id.clone())
            };
            lineage.push(checkpoint);
        }
        Ok(lineage)
    }

    /// Enqueue a task onto a branch queue.
    pub fn enqueue(&self, session_id: &str, branch: &str, task: &str) -> Result<QueuedTask> {
        self.ensure_tables()?;
        if task.trim().is_empty() {
            return Err(anyhow!("queued task must not be empty"));
        }
        let queued = QueuedTask {
            queue_id: format!("q_{}", uuid::Uuid::new_v4()),
            session_id: session_id.to_string(),
            branch: branch.to_string(),
            task: task.to_string(),
            status: "pending".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.conn.execute(
            "INSERT INTO harness_task_queue(queue_id, session_id, branch, task, status, created_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                queued.queue_id,
                queued.session_id,
                queued.branch,
                queued.task,
                queued.status,
                queued.created_at,
            ],
        )?;
        Ok(queued)
    }

    /// Claim the next pending task on a branch (FIFO).
    pub fn claim_next(&self, branch: &str) -> Result<Option<QueuedTask>> {
        self.ensure_tables()?;
        let mut stmt = self.conn.prepare(
            "SELECT queue_id, session_id, branch, task, status, created_at
             FROM harness_task_queue WHERE branch = ?1 AND status = 'pending'
             ORDER BY created_at ASC, queue_id ASC LIMIT 1",
        )?;
        let claimed = stmt
            .query_row(params![branch], |row| {
                Ok(QueuedTask {
                    queue_id: row.get(0)?,
                    session_id: row.get(1)?,
                    branch: row.get(2)?,
                    task: row.get(3)?,
                    status: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })
            .optional()?;
        let Some(task) = claimed else {
            return Ok(None);
        };
        self.conn.execute(
            "UPDATE harness_task_queue SET status = 'claimed' WHERE queue_id = ?1",
            params![task.queue_id],
        )?;
        Ok(Some(QueuedTask {
            status: "claimed".to_string(),
            ..task
        }))
    }

    /// Record the compatibility fingerprint captured at session start.
    pub fn save_resume_fingerprint(&self, fingerprint: &ResumeFingerprint) -> Result<()> {
        self.ensure_tables()?;
        self.conn.execute(
            "INSERT INTO harness_resume_fingerprints(
                session_id, workspace_id, model_id, policy_id, package_version
            ) VALUES (?1,?2,?3,?4,?5)
            ON CONFLICT(session_id) DO UPDATE SET
              workspace_id=excluded.workspace_id,
              model_id=excluded.model_id,
              policy_id=excluded.policy_id,
              package_version=excluded.package_version",
            params![
                fingerprint.session_id,
                fingerprint.workspace_id,
                fingerprint.model_id,
                fingerprint.policy_id,
                fingerprint.package_version,
            ],
        )?;
        Ok(())
    }

    pub fn resume_fingerprint(&self, session_id: &str) -> Result<Option<ResumeFingerprint>> {
        self.ensure_tables()?;
        let mut stmt = self.conn.prepare(
            "SELECT session_id, workspace_id, model_id, policy_id, package_version
             FROM harness_resume_fingerprints WHERE session_id = ?1",
        )?;
        let fingerprint = stmt
            .query_row(params![session_id], |row| {
                Ok(ResumeFingerprint {
                    session_id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    model_id: row.get(2)?,
                    policy_id: row.get(3)?,
                    package_version: row.get(4)?,
                })
            })
            .optional()?;
        Ok(fingerprint)
    }

    /// Validate a resume request against the persisted fingerprint.
    ///
    /// Returns the list of checks that failed; an empty list means resume may
    /// proceed. Sequence validation uses the highest stored event seq.
    pub fn validate_resume(
        &self,
        request: &ResumeContext,
        checks: &BTreeSet<ResumeCheck>,
    ) -> Result<Vec<&'static str>> {
        let mut failed = Vec::new();
        if checks.contains(&ResumeCheck::Sequence) {
            let last = self.last_sequence(&request.session_id)?;
            if request.from_sequence > last + 1 {
                failed.push(ResumeCheck::Sequence.as_str());
            }
        }
        if let Some(fingerprint) = self.resume_fingerprint(&request.session_id)? {
            if checks.contains(&ResumeCheck::Workspace)
                && fingerprint.workspace_id != request.workspace_id
            {
                failed.push(ResumeCheck::Workspace.as_str());
            }
            if checks.contains(&ResumeCheck::Model) && fingerprint.model_id != request.model_id {
                failed.push(ResumeCheck::Model.as_str());
            }
            if checks.contains(&ResumeCheck::Policy) && fingerprint.policy_id != request.policy_id {
                failed.push(ResumeCheck::Policy.as_str());
            }
            if checks.contains(&ResumeCheck::Package)
                && fingerprint.package_version != request.package_version
            {
                failed.push(ResumeCheck::Package.as_str());
            }
        }
        Ok(failed)
    }

    fn last_sequence(&self, session_id: &str) -> Result<i64> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(MAX(seq), 0) FROM harness_session_events WHERE session_id = ?1",
        )?;
        Ok(stmt.query_row(params![session_id], |row| row.get(0))?)
    }

    /// Replay a batch of lifecycle events with idempotency guarantees.
    ///
    /// A re-delivered `idempotency_key` is recorded as duplicated, never
    /// re-executed, so replay cannot duplicate tool calls, approvals,
    /// mutations, charges, or checkpoints. Gaps in the sequence are reported
    /// as out-of-order instead of being invented.
    pub fn replay_events(
        &self,
        session_id: &str,
        events: &[(i64, &str, &str)],
    ) -> Result<ReplayReport> {
        self.ensure_tables()?;
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS harness_event_dedup (
                session_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                idempotency_key TEXT NOT NULL,
                event_kind TEXT NOT NULL,
                applied_at TEXT NOT NULL,
                PRIMARY KEY(session_id, idempotency_key)
            );",
        )?;
        let mut report = ReplayReport::default();
        for (seq, idempotency_key, event_kind) in events {
            let inserted = self.conn.execute(
                "INSERT OR IGNORE INTO harness_event_dedup(
                        session_id, seq, idempotency_key, event_kind, applied_at
                    ) VALUES (?1,?2,?3,?4,?5)",
                params![
                    session_id,
                    seq,
                    idempotency_key,
                    event_kind,
                    chrono::Utc::now().to_rfc3339()
                ],
            )?;
            if inserted == 0 {
                report.duplicated.push(*seq);
                continue;
            }
            let last = self.last_sequence(session_id)?;
            if *seq > last + 1 {
                report.out_of_order.push(*seq);
                continue;
            }
            self.append_session_event(session_id, *seq, event_kind)?;
            report.accepted.push(*seq);
        }
        Ok(report)
    }

    fn append_session_event(&self, session_id: &str, seq: i64, event_kind: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO harness_session_events(session_id, seq, event_json)
             VALUES (?1,?2,?3)",
            params![
                session_id,
                seq,
                serde_json::json!({ "kind": event_kind, "seq": seq }).to_string()
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory_store::StoredSession;

    fn conn() -> Connection {
        Connection::open_in_memory().unwrap()
    }

    #[test]
    fn checkpoint_lineage_walks_to_branch_root() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);
        let root = store
            .create_checkpoint("s1", "main", None, 1, "root")
            .unwrap();
        let child = store
            .create_checkpoint("s1", "main", Some(&root.checkpoint_id), 5, "mid")
            .unwrap();
        let leaf = store
            .create_checkpoint("s1", "main", Some(&child.checkpoint_id), 9, "tip")
            .unwrap();

        let lineage = store.lineage(&leaf.checkpoint_id).unwrap();
        assert_eq!(lineage.len(), 3);
        assert_eq!(lineage[0].checkpoint_id, leaf.checkpoint_id);
        assert_eq!(lineage[2].checkpoint_id, root.checkpoint_id);
        assert!(lineage[2].parent_checkpoint_id.is_empty());
    }

    #[test]
    fn checkpoint_without_parent_uses_branch_tip() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);
        let first = store.create_checkpoint("s1", "main", None, 1, "a").unwrap();
        let second = store.create_checkpoint("s1", "main", None, 4, "b").unwrap();
        assert_eq!(second.parent_checkpoint_id, first.checkpoint_id);
    }

    #[test]
    fn empty_branch_is_rejected() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);
        assert!(store.create_checkpoint("s1", "  ", None, 1, "x").is_err());
    }

    #[test]
    fn queue_claims_tasks_fifo() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);
        store.enqueue("s1", "main", "first").unwrap();
        store.enqueue("s1", "main", "second").unwrap();

        let claimed = store.claim_next("main").unwrap().unwrap();
        assert_eq!(claimed.task, "first");
        assert_eq!(claimed.status, "claimed");

        let next = store.claim_next("main").unwrap().unwrap();
        assert_eq!(next.task, "second");

        assert!(store.claim_next("main").unwrap().is_none());
    }

    #[test]
    fn replay_deduplicates_and_reports_order_gaps() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);

        let first = store
            .replay_events(
                "s1",
                &[
                    (1, "idem-1", "tool_call_started"),
                    (2, "idem-2", "tool_call_finished"),
                ],
            )
            .unwrap();
        assert_eq!(first.accepted, vec![1, 2]);
        assert!(first.duplicated.is_empty());

        let replay = store
            .replay_events(
                "s1",
                &[
                    (1, "idem-1", "tool_call_started"),
                    (5, "idem-5", "checkpoint_created"),
                ],
            )
            .unwrap();
        assert_eq!(replay.duplicated, vec![1]);
        assert_eq!(replay.out_of_order, vec![5]);
        assert!(replay.accepted.is_empty());
    }

    #[test]
    fn resume_validates_every_fingerprint_field() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);
        super::super::memory_store::save_session(
            &conn,
            &StoredSession {
                session_id: "s1".into(),
                task: "task".into(),
                workspace_id: "ws".into(),
                status: "running".into(),
                created_at: chrono::Utc::now().to_rfc3339(),
                updated_at: chrono::Utc::now().to_rfc3339(),
            },
        )
        .unwrap();
        store
            .save_resume_fingerprint(&ResumeFingerprint {
                session_id: "s1".into(),
                workspace_id: "ws".into(),
                model_id: "model-a".into(),
                policy_id: "policy-a".into(),
                package_version: "0.3.1".into(),
            })
            .unwrap();

        let ok = store
            .validate_resume(
                &ResumeContext {
                    session_id: "s1".into(),
                    from_sequence: 1,
                    workspace_id: "ws".into(),
                    model_id: "model-a".into(),
                    policy_id: "policy-a".into(),
                    package_version: "0.3.1".into(),
                },
                &ResumeCheck::all(),
            )
            .unwrap();
        assert!(ok.is_empty());

        let drifted = store
            .validate_resume(
                &ResumeContext {
                    session_id: "s1".into(),
                    from_sequence: 1,
                    workspace_id: "other".into(),
                    model_id: "model-b".into(),
                    policy_id: "policy-b".into(),
                    package_version: "9.9.9".into(),
                },
                &ResumeCheck::all(),
            )
            .unwrap();
        assert_eq!(
            failed_checks(drifted),
            BTreeSet::from(["workspace", "model", "policy", "package"])
        );
    }

    #[test]
    fn resume_rejects_sequence_beyond_next() {
        let conn = conn();
        let store = LifecycleStore::new(&conn);
        store
            .replay_events("s1", &[(1, "idem-1", "task_started")])
            .unwrap();
        let failed = store
            .validate_resume(
                &ResumeContext {
                    session_id: "s1".into(),
                    from_sequence: 9,
                    workspace_id: "ws".into(),
                    model_id: "m".into(),
                    policy_id: "p".into(),
                    package_version: "0.3.1".into(),
                },
                &BTreeSet::from([ResumeCheck::Sequence]),
            )
            .unwrap();
        assert_eq!(failed, vec!["sequence"]);
    }

    fn failed_checks(failed: Vec<&'static str>) -> BTreeSet<&'static str> {
        failed.into_iter().collect()
    }
}
