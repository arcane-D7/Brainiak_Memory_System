//! Adapter implementing `brainiak_memory::MemoryStore` for the SQLite-backed
//! `Storage` handle. This is the only place where storage-specific SQL lives;
//! governance logic itself stays in the domain crate (RULE-1).
//!
//! `MemoryStore` is synchronous: each method opens a short-lived connection
//! to the database path extracted from `Storage`. No `Send`/`Sync` bounds
//! are needed because the trait is not async and the connection never
//! crosses thread boundaries.

use rusqlite::params;

use brainiak_memory::governance::MemoryStore;
use brainiak_memory::{Episode, MemoryError, Result as MemResult, SemanticFact};

use crate::Storage;

/// Convert a rusqlite error into a domain error without leaking storage types.
fn map_err(e: rusqlite::Error) -> MemoryError {
    MemoryError::Io(std::io::Error::other(e.to_string()))
}

impl Storage {
    fn db_path_owned(&self) -> String {
        self.conn
            .path()
            .map(|p| p.to_string())
            .unwrap_or_else(|| ":memory:".to_string())
    }

    /// Path of the SQLite file backing this handle (`:memory:` when the
    /// connection is in-memory). API handlers need it to call the domain
    /// `*_db` functions, which take a path instead of a handle.
    pub fn db_path(&self) -> String {
        self.db_path_owned()
    }
}

impl MemoryStore for Storage {
    fn list_all_facts(&self, workspace_id: &str) -> MemResult<Vec<SemanticFact>> {
        let db_path = self.db_path_owned();
        let conn = rusqlite::Connection::open(&db_path).map_err(map_err)?;
        let mut stmt = conn
            .prepare(
                "SELECT id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,source_url,created_at
                 FROM memory_facts WHERE workspace_id=?1 ORDER BY created_at ASC",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![workspace_id], |row| {
                let evidence_raw: String = row.get(4)?;
                let themes_raw: String = row.get(5)?;
                let tags_raw: String = row.get(8)?;
                Ok(SemanticFact {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    project_id: row.get(2)?,
                    fact: row.get(3)?,
                    evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
                    themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                    category: row
                        .get::<_, String>(6)
                        .unwrap_or_else(|_| "general".to_string()),
                    language: row.get(7)?,
                    tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                    confidence: row.get(9)?,
                    sensitivity: row.get(10)?,
                    session_id: None,
                    source_url: row.get(11).ok(),
                    created_at: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
                })
            })
            .map_err(map_err)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_err)
    }

    fn delete_facts(&self, workspace_id: &str, fact_ids: &[String]) -> MemResult<()> {
        if fact_ids.is_empty() {
            return Ok(());
        }
        let db_path = self.db_path_owned();
        let conn = rusqlite::Connection::open(&db_path).map_err(map_err)?;
        let placeholders: String = fact_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            "DELETE FROM memory_facts WHERE workspace_id=?1 AND id IN ({})",
            placeholders
        );
        let mut param_refs: Vec<&dyn rusqlite::types::ToSql> =
            Vec::with_capacity(fact_ids.len() + 1);
        param_refs.push(&workspace_id);
        for id in fact_ids {
            param_refs.push(id);
        }
        conn.execute(&sql, param_refs.as_slice()).map_err(map_err)?;
        Ok(())
    }

    fn insert_consolidated_fact(
        &self,
        workspace_id: &str,
        fact: &SemanticFact,
    ) -> MemResult<String> {
        let db_path = self.db_path_owned();
        let conn = rusqlite::Connection::open(&db_path).map_err(map_err)?;
        let id = format!("fact_cons_{}", uuid::Uuid::new_v4());
        let now = chrono::Utc::now().to_rfc3339();
        let evidence_json = serde_json::to_string(&fact.evidence).unwrap_or_else(|_| "[]".into());
        let themes_json = serde_json::to_string(&fact.themes).unwrap_or_else(|_| "[]".into());
        let tags_json = serde_json::to_string(&fact.tags).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "INSERT INTO memory_facts(id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                id,
                workspace_id,
                fact.project_id,
                fact.fact,
                evidence_json,
                themes_json,
                fact.category,
                fact.language,
                tags_json,
                fact.confidence,
                fact.sensitivity,
                now,
            ],
        )
        .map_err(map_err)?;
        Ok(id)
    }

    fn list_episodes_older_than(
        &self,
        workspace_id: &str,
        older_than_rfc3339: &str,
    ) -> MemResult<Vec<Episode>> {
        let db_path = self.db_path_owned();
        let conn = rusqlite::Connection::open(&db_path).map_err(map_err)?;
        let mut stmt = conn
            .prepare(
                "SELECT id,workspace_id,title,summary,related_events,themes,sensitivity,created_at
                 FROM memory_episodes WHERE workspace_id=?1 AND created_at < ?2 ORDER BY created_at ASC",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![workspace_id, older_than_rfc3339], |row| {
                let related_raw: String = row.get(4)?;
                let themes_raw: String = row.get(5)?;
                Ok(Episode {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    title: row.get(2)?,
                    summary: row.get(3)?,
                    related_events: serde_json::from_str(&related_raw).unwrap_or_default(),
                    themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                    sensitivity: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })
            .map_err(map_err)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_err)
    }

    fn delete_episodes(&self, workspace_id: &str, episode_ids: &[String]) -> MemResult<()> {
        if episode_ids.is_empty() {
            return Ok(());
        }
        let db_path = self.db_path_owned();
        let conn = rusqlite::Connection::open(&db_path).map_err(map_err)?;
        let placeholders: String = episode_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "DELETE FROM memory_episodes WHERE workspace_id=?1 AND id IN ({})",
            placeholders
        );
        let mut param_refs: Vec<&dyn rusqlite::types::ToSql> =
            Vec::with_capacity(episode_ids.len() + 1);
        param_refs.push(&workspace_id);
        for id in episode_ids {
            param_refs.push(id);
        }
        conn.execute(&sql, param_refs.as_slice()).map_err(map_err)?;
        Ok(())
    }
}
