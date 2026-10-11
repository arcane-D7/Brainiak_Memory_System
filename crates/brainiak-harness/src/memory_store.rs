//! Harness persistence: failure episodes, sessions, learning blocks
//! (S77-001, S77-002, S77-004).
//!
//! Backed by the main SQLite storage (`auth.db`) via additive migration —
//! the tables are created lazily on first access by the harness modules.

use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Failure episodes (S77-001)
// ---------------------------------------------------------------------------

/// One failed attempt, clustered by (tool, error_class).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailureEpisode {
    pub id: String,
    pub tool: String,
    pub error_class: String,
    pub error_message: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub args_digest: Option<String>,
    #[serde(default)]
    pub stack_digest: Option<String>,
    #[serde(default)]
    pub task_context_summary: Option<String>,
    pub created_at: String,
}

pub const FAILURE_RETENTION_DEFAULT: i64 = 25;

/// Write one failure episode. No-op table creation is idempotent.
pub fn record_failure_episode(conn: &rusqlite::Connection, episode: &FailureEpisode) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS failure_episodes (
            id TEXT PRIMARY KEY,
            tool TEXT NOT NULL,
            error_class TEXT NOT NULL,
            error_message TEXT NOT NULL,
            language TEXT,
            args_digest TEXT,
            stack_digest TEXT,
            task_context_summary TEXT,
            cluster_key TEXT NOT NULL,
            distilled INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_failure_episodes_cluster
            ON failure_episodes(cluster_key, distilled, created_at DESC);",
    )?;
    let cluster_key = format!("{}:{}", episode.tool, episode.error_class);
    conn.execute(
        "INSERT INTO failure_episodes(id,tool,error_class,error_message,language,args_digest,stack_digest,task_context_summary,cluster_key,distilled,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,0,?10)",
        params![
            episode.id,
            episode.tool,
            episode.error_class,
            episode.error_message,
            episode.language,
            episode.args_digest,
            episode.stack_digest,
            episode.task_context_summary,
            cluster_key,
            episode.created_at,
        ],
    )?;
    Ok(())
}

/// A cluster of similar failures.
#[derive(Debug, Clone, Serialize)]
pub struct FailureCluster {
    pub cluster_key: String,
    pub tool: String,
    pub error_class: String,
    pub count: i64,
}

/// Clustered episode counts.
pub fn list_failure_clusters(conn: &rusqlite::Connection) -> Result<Vec<FailureCluster>> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS failure_episodes (
            id TEXT PRIMARY KEY,
            tool TEXT NOT NULL,
            error_class TEXT NOT NULL,
            error_message TEXT NOT NULL,
            language TEXT,
            args_digest TEXT,
            stack_digest TEXT,
            task_context_summary TEXT,
            cluster_key TEXT NOT NULL,
            distilled INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );",
    )?;
    let mut stmt = conn.prepare(
        "SELECT cluster_key,
                substr(cluster_key, 1, instr(cluster_key || ':', ':') - 1) AS tool,
                substr(cluster_key, instr(cluster_key || ':', ':') + 1) AS error_class,
                COUNT(*) as count
         FROM failure_episodes WHERE distilled = 0
         GROUP BY cluster_key ORDER BY count DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(FailureCluster {
            cluster_key: row.get(0)?,
            tool: row.get(1)?,
            error_class: row.get(2)?,
            count: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Fetch all undistilled episodes of a cluster (distillation input).
pub fn cluster_episodes(
    conn: &rusqlite::Connection,
    cluster_key: &str,
) -> Result<Vec<FailureEpisode>> {
    let mut stmt = conn.prepare(
        "SELECT id,tool,error_class,error_message,language,args_digest,stack_digest,task_context_summary,created_at
         FROM failure_episodes WHERE cluster_key = ?1 AND distilled = 0 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![cluster_key], |row| {
        Ok(FailureEpisode {
            id: row.get(0)?,
            tool: row.get(1)?,
            error_class: row.get(2)?,
            error_message: row.get(3)?,
            language: row.get(4)?,
            args_digest: row.get(5)?,
            stack_digest: row.get(6)?,
            task_context_summary: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Mark a cluster as distilled (episodes retained for audit, excluded from
/// future triggers).
pub fn mark_cluster_distilled(conn: &rusqlite::Connection, cluster_key: &str) -> Result<()> {
    conn.execute(
        "UPDATE failure_episodes SET distilled = 1 WHERE cluster_key = ?1",
        params![cluster_key],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Learning blocks (S77-002 output)
// ---------------------------------------------------------------------------

/// A distilled learning block, first-class memory, searchable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearningBlock {
    pub id: String,
    pub cluster_key: String,
    pub root_cause_pattern: String,
    pub correct_approach: String,
    pub prevention_rule: String,
    pub sources: Vec<String>,
    pub created_at: String,
}

pub fn save_learning_block(conn: &rusqlite::Connection, block: &LearningBlock) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS learning_blocks (
            id TEXT PRIMARY KEY,
            cluster_key TEXT NOT NULL,
            content_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );",
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO learning_blocks(id,cluster_key,content_json,created_at) VALUES (?1,?2,?3,?4)",
        params![
            block.id,
            block.cluster_key,
            serde_json::to_string(block)?,
            block.created_at,
        ],
    )?;
    Ok(())
}

/// Search learning blocks by simple keyword match over the stored JSON
/// (full hybrid/embedding search is layered in brainiak-memory).
pub fn search_learning_blocks(
    conn: &rusqlite::Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<LearningBlock>> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS learning_blocks (
            id TEXT PRIMARY KEY,
            cluster_key TEXT NOT NULL,
            content_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );",
    )?;
    let pattern = format!("%{}%", query.to_lowercase());
    let mut stmt = conn.prepare(
        "SELECT content_json FROM learning_blocks
         WHERE lower(content_json) LIKE ?1
         ORDER BY created_at DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![pattern, limit as i64], |row| {
        let json: String = row.get(0)?;
        Ok(serde_json::from_str::<LearningBlock>(&json)
            .expect("learning_blocks row must be valid JSON"))
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

// ---------------------------------------------------------------------------
// Harness sessions (S77-004)
// ---------------------------------------------------------------------------

/// A persisted harness session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub session_id: String,
    pub task: String,
    pub workspace_id: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

pub fn save_session(conn: &rusqlite::Connection, session: &StoredSession) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS harness_sessions (
            session_id TEXT PRIMARY KEY,
            task TEXT NOT NULL,
            workspace_id TEXT NOT NULL,
            status TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS harness_session_events (
            session_id TEXT NOT NULL,
            seq INTEGER NOT NULL,
            event_json TEXT NOT NULL,
            PRIMARY KEY(session_id, seq)
        );",
    )?;
    conn.execute(
        "INSERT INTO harness_sessions(session_id,task,workspace_id,status,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(session_id) DO UPDATE SET
           status=excluded.status, updated_at=excluded.updated_at",
        params![
            session.session_id,
            session.task,
            session.workspace_id,
            session.status,
            session.created_at,
            session.updated_at,
        ],
    )?;
    Ok(())
}

/// Append one event to a session — flushed immediately (crash-safe: a kill
/// loses at most the in-flight step, never the whole session).
pub fn append_session_event(
    conn: &rusqlite::Connection,
    session_id: &str,
    seq: i64,
    event_json: &str,
) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS harness_session_events (
            session_id TEXT NOT NULL,
            seq INTEGER NOT NULL,
            event_json TEXT NOT NULL,
            PRIMARY KEY(session_id, seq)
        );",
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO harness_session_events(session_id,seq,event_json) VALUES (?1,?2,?3)",
        params![session_id, seq, event_json],
    )?;
    Ok(())
}

pub fn list_session_events(conn: &rusqlite::Connection, session_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT event_json FROM harness_session_events WHERE session_id = ?1 ORDER BY seq ASC",
    )?;
    let rows = stmt.query_map(params![session_id], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Fetch session events at or after a confirmed sequence cursor.
///
/// Reconnect resumes from a server-confirmed sequence and never invents
/// missing events: callers pass the last sequence they applied, and only
/// strictly newer rows are returned. Gaps must be reported by the caller
/// (see `LifecycleStore::replay_events`), never filled in.
pub fn list_session_events_from(
    conn: &rusqlite::Connection,
    session_id: &str,
    from_seq_exclusive: i64,
    limit: usize,
) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare(
        "SELECT seq, event_json FROM harness_session_events
         WHERE session_id = ?1 AND seq > ?2 ORDER BY seq ASC LIMIT ?3",
    )?;
    let rows = stmt.query_map(
        params![session_id, from_seq_exclusive, limit as i64],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Highest confirmed event sequence for a session (0 when no events exist).
pub fn last_session_event_seq(conn: &rusqlite::Connection, session_id: &str) -> Result<i64> {
    let mut stmt = conn.prepare(
        "SELECT COALESCE(MAX(seq), 0) FROM harness_session_events WHERE session_id = ?1",
    )?;
    Ok(stmt.query_row(params![session_id], |row| row.get(0))?)
}

pub fn list_sessions(conn: &rusqlite::Connection, limit: usize) -> Result<Vec<StoredSession>> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS harness_sessions (
            session_id TEXT PRIMARY KEY,
            task TEXT NOT NULL,
            workspace_id TEXT NOT NULL,
            status TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );",
    )?;
    let mut stmt = conn.prepare(
        "SELECT session_id,task,workspace_id,status,created_at,updated_at
         FROM harness_sessions ORDER BY updated_at DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |row| {
        Ok(StoredSession {
            session_id: row.get(0)?,
            task: row.get(1)?,
            workspace_id: row.get(2)?,
            status: row.get(3)?,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn get_session(conn: &rusqlite::Connection, session_id: &str) -> Result<Option<StoredSession>> {
    let mut stmt = conn.prepare(
        "SELECT session_id,task,workspace_id,status,created_at,updated_at
         FROM harness_sessions WHERE session_id = ?1",
    )?;
    let mut rows = stmt.query(params![session_id])?;
    if let Some(row) = rows.next()? {
        return Ok(Some(StoredSession {
            session_id: row.get(0)?,
            task: row.get(1)?,
            workspace_id: row.get(2)?,
            status: row.get(3)?,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
        }));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_conn() -> rusqlite::Connection {
        rusqlite::Connection::open_in_memory().unwrap()
    }

    fn episode(tool: &str, class: &str) -> FailureEpisode {
        FailureEpisode {
            id: uuid::Uuid::new_v4().to_string(),
            tool: tool.into(),
            error_class: class.into(),
            error_message: "boom".into(),
            language: Some("rust".into()),
            args_digest: None,
            stack_digest: None,
            task_context_summary: None,
            created_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    #[test]
    fn episodes_cluster_by_tool_and_class() {
        let conn = memory_conn();
        for _ in 0..3 {
            record_failure_episode(&conn, &episode("write_file", "PermissionDenied")).unwrap();
        }
        record_failure_episode(&conn, &episode("read_file", "NotFound")).unwrap();
        let clusters = list_failure_clusters(&conn).unwrap();
        assert_eq!(clusters.len(), 2);
        let top = &clusters[0];
        assert_eq!(top.count, 3);
        assert_eq!(top.tool, "write_file");
        assert_eq!(top.error_class, "PermissionDenied");
    }

    #[test]
    fn distillation_marks_and_excludes() {
        let conn = memory_conn();
        for _ in 0..2 {
            record_failure_episode(&conn, &episode("t", "E")).unwrap();
        }
        mark_cluster_distilled(&conn, "t:E").unwrap();
        let clusters = list_failure_clusters(&conn).unwrap();
        assert!(clusters.is_empty(), "distilled clusters excluded");
        let eps = cluster_episodes(&conn, "t:E").unwrap();
        assert!(eps.is_empty());
    }

    #[test]
    fn learning_blocks_roundtrip_and_search() {
        let conn = memory_conn();
        let block = LearningBlock {
            id: "lb1".into(),
            cluster_key: "write_file:PermissionDenied".into(),
            root_cause_pattern: "readonly dir".into(),
            correct_approach: "chown or sudo".into(),
            prevention_rule: "check perms first".into(),
            sources: vec!["https://doc.rust-lang.org/std/io".into()],
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        save_learning_block(&conn, &block).unwrap();
        let found = search_learning_blocks(&conn, "readonly", 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].prevention_rule, "check perms first");
        let none = search_learning_blocks(&conn, "zzz_no_match", 10).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn sessions_persist_events_in_order() {
        let conn = memory_conn();
        let s = StoredSession {
            session_id: "s1".into(),
            task: "t".into(),
            workspace_id: "default".into(),
            status: "running".into(),
            created_at: "now".into(),
            updated_at: "now".into(),
        };
        save_session(&conn, &s).unwrap();
        append_session_event(&conn, "s1", 0, r#"{"event":"task_started"}"#).unwrap();
        append_session_event(&conn, "s1", 1, r#"{"event":"tool_call_started"}"#).unwrap();
        let events = list_session_events(&conn, "s1").unwrap();
        assert_eq!(events.len(), 2);
        assert!(events[0].contains("task_started"));
        let loaded = get_session(&conn, "s1").unwrap().unwrap();
        assert_eq!(loaded.task, "t");
        assert_eq!(list_sessions(&conn, 10).unwrap().len(), 1);
    }

    #[test]
    fn events_from_cursor_never_invents_missing_rows() {
        let conn = memory_conn();
        let s = StoredSession {
            session_id: "s2".into(),
            task: "t".into(),
            workspace_id: "default".into(),
            status: "running".into(),
            created_at: "now".into(),
            updated_at: "now".into(),
        };
        save_session(&conn, &s).unwrap();
        append_session_event(&conn, "s2", 1, r#"{"seq":1}"#).unwrap();
        append_session_event(&conn, "s2", 2, r#"{"seq":2}"#).unwrap();
        append_session_event(&conn, "s2", 3, r#"{"seq":3}"#).unwrap();
        // Cursor 0 → all three rows, strictly newer first.
        let all = list_session_events_from(&conn, "s2", 0, 50).unwrap();
        assert_eq!(
            all.iter().map(|(seq, _)| *seq).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        // Cursor 2 → only seq 3; seq 1-2 are never re-delivered.
        let tail = list_session_events_from(&conn, "s2", 2, 50).unwrap();
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].0, 3);
        // Cursor at the tip → empty, not an invented event.
        assert!(
            list_session_events_from(&conn, "s2", 3, 50)
                .unwrap()
                .is_empty()
        );
        assert_eq!(last_session_event_seq(&conn, "s2").unwrap(), 3);
        assert_eq!(last_session_event_seq(&conn, "missing").unwrap(), 0);
    }
}
