//! Thin persistence bridges for the memory domain.
//!
//! S106-002: governance logic (semantic dedup, consolidation, retention) now
//! lives in `brainiak_memory::governance`. These bridges keep only the raw
//! CRUD SQL needed by API handlers and expose a scoped handle so the domain
//! can operate through it (RULE-1: domain owns the logic; storage stays thin).

use crate::{Storage, StoredFact};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde_json;

impl Storage {
    // --- memory (raw events / episodes / facts) ---

    pub fn save_memory_event(
        &self,
        id: &str,
        workspace_id: &str,
        event_type: &str,
        source: &str,
        payload_json: &str,
        sensitivity: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let rows_affected = self.conn.execute(
            "INSERT INTO memory_raw_events(id,workspace_id,event_type,source,payload,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO NOTHING",
            params![id, workspace_id, event_type, source, payload_json, sensitivity, now],
        )?;
        Ok(rows_affected > 0)
    }

    pub fn save_episode(
        &self,
        id: &str,
        workspace_id: &str,
        title: &str,
        summary: &str,
        themes_json: &str,
        sensitivity: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let rows_affected = self.conn.execute(
            "INSERT INTO memory_episodes(id,workspace_id,title,summary,themes,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO NOTHING",
            params![id, workspace_id, title, summary, themes_json, sensitivity, now],
        )?;
        Ok(rows_affected > 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_fact(
        &self,
        id: &str,
        workspace_id: &str,
        project_id: Option<&str>,
        fact: &str,
        themes_json: &str,
        category: &str,
        language: Option<&str>,
        tags_json: &str,
        confidence: f64,
        sensitivity: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let rows_affected = self.conn.execute(
            "INSERT INTO memory_facts(id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) ON CONFLICT(id) DO NOTHING",
            params![id, workspace_id, project_id, fact, themes_json, category, language, tags_json, confidence, sensitivity, now],
        )?;
        Ok(rows_affected > 0)
    }

    /// List facts for a workspace, ordered by most recent first.
    #[allow(clippy::too_many_arguments)]
    pub fn list_facts(
        &self,
        workspace_id: &str,
        project_id: Option<&str>,
        query: Option<&str>,
        theme: Option<&str>,
        category: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<StoredFact>> {
        let mut sql = String::from(
            "SELECT id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at
             FROM memory_facts WHERE workspace_id=?1"
        );
        let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> =
            vec![Box::new(workspace_id.to_string())];

        if let Some(pid) = project_id {
            sql.push_str(&format!(" AND project_id=?{}", params_vec.len() + 1));
            params_vec.push(Box::new(pid.to_string()));
        }

        if let Some(q) = query
            && !q.is_empty()
        {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(
                " AND (LOWER(fact) LIKE ?{idx} OR LOWER(themes) LIKE ?{idx})"
            ));
            params_vec.push(Box::new(format!("%{}%", q.to_lowercase())));
        }

        if let Some(t) = theme
            && !t.is_empty()
        {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(" AND LOWER(themes) LIKE ?{idx}"));
            params_vec.push(Box::new(format!("%{}%", t.to_lowercase())));
        }

        if let Some(c) = category
            && !c.is_empty()
        {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(" AND category=?{idx}"));
            params_vec.push(Box::new(c.to_string()));
        }

        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        let limit_idx = params_vec.len() + 1;
        sql.push_str(&limit_idx.to_string());
        params_vec.push(Box::new(limit as i64));

        sql.push_str(" OFFSET ?");
        let offset_idx = params_vec.len() + 1;
        sql.push_str(&offset_idx.to_string());
        params_vec.push(Box::new(offset as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params_vec.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            let themes_raw: String = row.get(4)?;
            let tags_raw: String = row.get(7)?;
            Ok(StoredFact {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                project_id: row.get(2)?,
                fact: row.get(3)?,
                themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                category: row.get(5)?,
                language: row.get(6)?,
                tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                confidence: row.get(8)?,
                sensitivity: row.get(9)?,
                created_at: row.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Count facts matching optional filters.
    pub fn count_facts(
        &self,
        workspace_id: &str,
        project_id: Option<&str>,
        query: Option<&str>,
        theme: Option<&str>,
        category: Option<&str>,
    ) -> Result<usize> {
        let mut sql = String::from("SELECT COUNT(*) FROM memory_facts WHERE workspace_id=?1");
        let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> =
            vec![Box::new(workspace_id.to_string())];

        if let Some(pid) = project_id {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(" AND project_id=?{idx}"));
            params_vec.push(Box::new(pid.to_string()));
        }

        if let Some(q) = query
            && !q.is_empty()
        {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(
                " AND (LOWER(fact) LIKE ?{idx} OR LOWER(themes) LIKE ?{idx})"
            ));
            params_vec.push(Box::new(format!("%{}%", q.to_lowercase())));
        }

        if let Some(t) = theme
            && !t.is_empty()
        {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(" AND LOWER(themes) LIKE ?{idx}"));
            params_vec.push(Box::new(format!("%{}%", t.to_lowercase())));
        }

        if let Some(c) = category
            && !c.is_empty()
        {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(" AND category=?{idx}"));
            params_vec.push(Box::new(c.to_string()));
        }

        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params_vec.iter().map(|p| p.as_ref()).collect();
        let count: i64 = self
            .conn
            .query_row(&sql, param_refs.as_slice(), |row| row.get(0))?;
        Ok(count as usize)
    }

    // --- deletion helpers (UX-2402) ---

    pub fn delete_episode(&self, workspace_id: &str, episode_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM memory_episodes WHERE id = ?1 AND workspace_id = ?2",
            params![episode_id, workspace_id],
        )?;
        Ok(())
    }

    pub fn delete_fact(&self, workspace_id: &str, fact_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM memory_facts WHERE id = ?1 AND workspace_id = ?2",
            params![fact_id, workspace_id],
        )?;
        Ok(())
    }

    pub fn delete_conversation(&self, workspace_id: &str, conv_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM conversations WHERE id = ?1 AND workspace_id = ?2",
            params![conv_id, workspace_id],
        )?;
        Ok(())
    }

    /// Persist a raw memory event (S90 write-handler bridge). Mirrors
    /// `brainiak_memory::record_event_db` semantics so the API handler no
    /// longer links the migrated crate. Returns the generated event id.
    pub fn record_event(
        &self,
        workspace_id: &str,
        project_id: Option<&str>,
        event_type: &str,
        source: &str,
        payload_json: &str,
        sensitivity: &str,
    ) -> Result<String> {
        let id = format!("evt_{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT OR IGNORE INTO memory_raw_events(id,workspace_id,project_id,event_type,source,payload,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, workspace_id, project_id, event_type, source, payload_json, sensitivity, now],
        )?;
        Ok(id)
    }

    /// Persist a semantic fact with full metadata (S90 write-handler bridge).
    /// Mirrors `brainiak_memory::add_fact_db`; columns `session_id` and
    /// `source_url` are accepted but silently dropped when the table lacks
    /// them (backward-compatible with older schemas). Returns the fact id.
    #[allow(clippy::too_many_arguments)]
    pub fn add_fact_full(
        &self,
        workspace_id: &str,
        project_id: Option<&str>,
        fact: &str,
        themes: &[String],
        category: &str,
        language: Option<&str>,
        tags: &[String],
        confidence: f64,
        sensitivity: &str,
        _session_id: Option<&str>,
        _source_url: Option<&str>,
    ) -> Result<String> {
        let id = format!("fact_{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let themes_json = serde_json::to_string(themes).unwrap_or_else(|_| "[]".to_string());
        let tags_json = serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string());
        self.conn.execute(
            "INSERT OR IGNORE INTO memory_facts(id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![id, workspace_id, project_id, fact, themes_json, category, language, tags_json, confidence, sensitivity, now],
        )?;
        Ok(id)
    }

    /// Find duplicate facts by exact text match (S90 write-handler bridge).
    /// Returns groups of facts sharing the same `fact` text within the
    /// workspace, mirroring `brainiak_memory::find_duplicate_facts_db`.
    pub fn find_duplicate_facts(&self, workspace_id: &str) -> Result<Vec<Vec<StoredFact>>> {
        let mut dup_stmt = self.conn.prepare(
            "SELECT fact, COUNT(*) as c FROM memory_facts WHERE workspace_id=?1 GROUP BY fact HAVING c > 1",
        )?;
        let dup_texts: Vec<String> = dup_stmt
            .query_map(params![workspace_id], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut groups = Vec::new();
        for fact_text in dup_texts {
            let mut stmt = self.conn.prepare(
                "SELECT id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at
                 FROM memory_facts WHERE workspace_id=?1 AND fact=?2 ORDER BY created_at DESC",
            )?;
            let facts: Vec<StoredFact> = stmt
                .query_map(params![workspace_id, &fact_text], |row| {
                    let themes_raw: String = row.get(4)?;
                    let tags_raw: String = row.get(7)?;
                    Ok(StoredFact {
                        id: row.get(0)?,
                        workspace_id: row.get(1)?,
                        project_id: row.get(2)?,
                        fact: row.get(3)?,
                        themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                        category: row.get(5)?,
                        language: row.get(6)?,
                        tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                        confidence: row.get(8)?,
                        sensitivity: row.get(9)?,
                        created_at: row.get(10)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if facts.len() > 1 {
                groups.push(facts);
            }
        }
        Ok(groups)
    }

    /// Merge duplicate facts by deleting the specified ids (S90 write-handler
    /// bridge). Mirrors `brainiak_memory::merge_duplicate_facts_db` (which also
    /// ignores `keep_id` — kept in the signature for contract parity).
    pub fn merge_duplicate_facts(
        &self,
        workspace_id: &str,
        _keep_id: &str,
        merge_ids: &[String],
    ) -> Result<()> {
        if merge_ids.is_empty() {
            return Ok(());
        }
        let placeholders: String = merge_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            "DELETE FROM memory_facts WHERE workspace_id=?1 AND id IN ({})",
            placeholders
        );
        let mut param_refs: Vec<&dyn rusqlite::types::ToSql> =
            Vec::with_capacity(merge_ids.len() + 1);
        param_refs.push(&workspace_id);
        for id in merge_ids {
            param_refs.push(id);
        }
        self.conn.execute(&sql, param_refs.as_slice())?;
        Ok(())
    }

    /// Search episodes by keyword in a workspace (thin read bridge).
    pub fn search_workspace_episodes(
        &self,
        workspace_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<crate::StoredEpisode>> {
        let q = format!("%{}%", query.to_lowercase());
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,title,summary,themes,related_events,sensitivity,created_at
             FROM memory_episodes
             WHERE workspace_id=?1 AND (LOWER(title) LIKE ?2 OR LOWER(summary) LIKE ?2)
             ORDER BY created_at DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![workspace_id, q, limit as i64], |row| {
            let themes_raw: String = row.get(4)?;
            let related_raw: String = row.get(5)?;
            Ok(crate::StoredEpisode {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                title: row.get(2)?,
                summary: row.get(3)?,
                related_events: serde_json::from_str(&related_raw).unwrap_or_default(),
                themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                sensitivity: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ------------------------------------------------------------------
    // S106-002 governance entry points (RULE-1: logic in the domain,
    // storage stays a thin handle).
    // ------------------------------------------------------------------

    /// Run domain semantic deduplication for a workspace.
    ///
    /// Delegates to `brainiak_memory::governance::find_duplicate_facts_semantic`
    /// with this `Storage` as the `MemoryStore` handle. When no embedding
    /// provider is injected, the domain falls back to exact-text grouping —
    /// same result shape as the legacy exact-match bridge.
    pub async fn run_semantic_dedup(
        &self,
        workspace_id: &str,
        provider: Option<&dyn brainiak_memory::EmbeddingProvider>,
        threshold: Option<f32>,
    ) -> Result<brainiak_memory::DeduplicationResult, anyhow::Error> {
        Ok(
            brainiak_memory::find_duplicate_facts_semantic(self, provider, workspace_id, threshold)
                .await?,
        )
    }

    /// Run domain retention/consolidation for a workspace.
    pub async fn run_retention(
        &self,
        workspace_id: &str,
        policy: &brainiak_memory::RetentionPolicy,
    ) -> Result<usize, anyhow::Error> {
        Ok(brainiak_memory::apply_retention_policy(
            self,
            workspace_id,
            policy,
        )?)
    }
}
