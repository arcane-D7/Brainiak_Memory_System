use crate::Storage;
use anyhow::Result;
use brainiak_core::EventMemory;
use chrono::Utc;
use rusqlite::params;

impl Storage {
    // --- event_memory (Phase 6) ---

    /// Convenience: record an event to event_memory with auto-generated ID and timestamp.
    ///
    /// If `dedupe_key` is provided and an event with the same composite key
    /// (`workspace_id`, `dedupe_key`, `event_type`, `sensitivity`) already
    /// exists, the existing row is returned instead of inserting a new one.
    #[allow(clippy::too_many_arguments)]
    pub fn record_event_memory(
        &self,
        workspace_id: &str,
        event_type: &str,
        source: &str,
        project_id: Option<&str>,
        file_path: Option<&str>,
        conversation_id: Option<&str>,
        symbol: Option<&str>,
        context_pack_id: Option<&str>,
        payload: serde_json::Value,
        sensitivity: &str,
        dedupe_key: Option<&str>,
    ) -> Result<String> {
        let id = format!("evt_{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let payload_json = serde_json::to_string(&payload).unwrap_or_default();
        self.conn.execute(
            "INSERT INTO event_memory(id,workspace_id,event_type,source,project_id,
               file_path,conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at,dedupe_key)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(workspace_id,dedupe_key,event_type,sensitivity) DO NOTHING",
            params![
                id,
                workspace_id,
                event_type,
                source,
                project_id,
                file_path,
                conversation_id,
                symbol,
                context_pack_id,
                payload_json,
                sensitivity,
                now,
                dedupe_key,
            ],
        )?;
        // If dedupe_key was provided and insert did nothing, retrieve the existing id.
        if dedupe_key.is_some()
            && self.conn.changes() == 0
            && let Ok(existing) = self.conn.query_row(
                "SELECT id FROM event_memory
                 WHERE workspace_id=?1 AND dedupe_key=?2 AND event_type=?3 AND sensitivity=?4
                 LIMIT 1",
                params![
                    workspace_id,
                    dedupe_key.unwrap_or(""),
                    event_type,
                    sensitivity
                ],
                |row| row.get::<_, String>(0),
            )
        {
            return Ok(existing);
        }
        Ok(id)
    }

    pub fn save_event_memory(&self, event: &EventMemory) -> Result<()> {
        self.conn.execute(
            "INSERT INTO event_memory(id,workspace_id,event_type,source,project_id,
               file_path,conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                event.id,
                event.workspace_id,
                event.event_type,
                event.source,
                event.project_id,
                event.file_path,
                event.conversation_id,
                event.symbol,
                event.context_pack_id,
                event.payload_json,
                event.sensitivity,
                event.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn search_event_memory(
        &self,
        workspace_id: &str,
        query: Option<&str>,
        project_id: Option<&str>,
        event_type: Option<&str>,
        limit: u32,
    ) -> Result<Vec<EventMemory>> {
        let pid = project_id.unwrap_or("");
        let etype = event_type.unwrap_or("");

        // When a query is provided, use FTS5 MATCH for full-text search with ranking.
        // Otherwise fall back to simple filtered listing.
        if let Some(q) = query
            && !q.is_empty()
        {
            // Sanitize the query for FTS5 — escape double quotes and wrap in quotes
            // to treat it as a phrase search, preventing FTS5 syntax errors.
            let sanitized = q.replace('"', "\"\"");
            let fts_query = format!("\"{sanitized}\"");

            let mut stmt = self.conn.prepare(
                "SELECT e.id,e.workspace_id,e.event_type,e.source,e.project_id,e.file_path,
                   e.conversation_id,e.symbol,e.context_pack_id,e.payload_json,e.sensitivity,e.created_at
                 FROM event_memory e
                 JOIN event_memory_fts f ON e.rowid = f.rowid
                 WHERE e.workspace_id=?1
                   AND event_memory_fts MATCH ?2
                   AND (?3='' OR e.project_id=?3)
                   AND (?4='' OR e.event_type=?4)
                 ORDER BY rank
                 LIMIT ?5",
            )?;
            let rows = stmt.query_map(
                params![workspace_id, fts_query, pid, etype, limit as i64],
                |row| {
                    Ok(EventMemory {
                        id: row.get(0)?,
                        workspace_id: row.get(1)?,
                        event_type: row.get(2)?,
                        source: row.get(3)?,
                        project_id: row.get(4)?,
                        file_path: row.get(5)?,
                        conversation_id: row.get(6)?,
                        symbol: row.get(7)?,
                        context_pack_id: row.get(8)?,
                        payload_json: row.get(9)?,
                        sensitivity: row.get(10)?,
                        created_at: row
                            .get::<_, String>(11)?
                            .parse()
                            .ok()
                            .unwrap_or_else(Utc::now),
                    })
                },
            )?;
            return Ok(rows.collect::<Result<Vec<_>, _>>()?);
        }

        // No query — fall back to simple filtered listing (no FTS)
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,event_type,source,project_id,file_path,
               conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at
             FROM event_memory
             WHERE workspace_id=?1
               AND (?2='' OR project_id=?2)
               AND (?3='' OR event_type=?3)
             ORDER BY created_at DESC LIMIT ?4",
        )?;
        let rows = stmt.query_map(params![workspace_id, pid, etype, limit as i64], |row| {
            Ok(EventMemory {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                event_type: row.get(2)?,
                source: row.get(3)?,
                project_id: row.get(4)?,
                file_path: row.get(5)?,
                conversation_id: row.get(6)?,
                symbol: row.get(7)?,
                context_pack_id: row.get(8)?,
                payload_json: row.get(9)?,
                sensitivity: row.get(10)?,
                created_at: row
                    .get::<_, String>(11)?
                    .parse()
                    .ok()
                    .unwrap_or_else(Utc::now),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
