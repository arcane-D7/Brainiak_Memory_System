use crate::Storage;
use anyhow::Result;
use brainiak_core::{
    CompactionMarker, Conversation, ConversationImportRun, ConversationMessage, ConversationSource,
};
use chrono::{DateTime, Utc};
use rusqlite::params;
use serde_json;

impl Storage {
    // --- conversations (Phase 5) ---

    pub fn save_conversation(&self, conv: &Conversation) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversations(id,workspace_id,project_id,source,source_external_id,
               source_path,title,message_count,content_hash,started_at,last_message_at,
               imported_at,last_imported_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET
               message_count=excluded.message_count,
               content_hash=excluded.content_hash,
               last_message_at=excluded.last_message_at,
               last_imported_at=excluded.last_imported_at,
               title=COALESCE(excluded.title, conversations.title)",
            params![
                conv.id,
                conv.workspace_id,
                conv.project_id,
                serde_json::to_string(&conv.source).unwrap_or_default(),
                conv.source_external_id,
                conv.source_path,
                conv.title,
                conv.message_count as i64,
                conv.content_hash,
                conv.started_at.as_ref().map(|d| d.to_rfc3339()),
                conv.last_message_at.as_ref().map(|d| d.to_rfc3339()),
                conv.imported_at.to_rfc3339(),
                conv.last_imported_at.as_ref().map(|d| d.to_rfc3339()),
            ],
        )?;
        Ok(())
    }

    pub fn list_conversations(&self, workspace_id: &str) -> Result<Vec<Conversation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,project_id,source,source_external_id,source_path,
               title,message_count,content_hash,started_at,last_message_at,imported_at,last_imported_at
             FROM conversations WHERE workspace_id=?1 ORDER BY last_message_at DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let source_str: String = row.get(3)?;
            Ok(Conversation {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                project_id: row.get(2)?,
                source: serde_json::from_str(&source_str)
                    .unwrap_or(ConversationSource::GenericChat),
                source_external_id: row.get(4)?,
                source_path: row.get(5)?,
                title: row.get(6)?,
                message_count: row.get::<_, i64>(7)? as u32,
                content_hash: row.get(8)?,
                started_at: row.get::<_, Option<String>>(9)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                last_message_at: row.get::<_, Option<String>>(10)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                imported_at: row
                    .get::<_, String>(11)?
                    .parse()
                    .ok()
                    .unwrap_or_else(Utc::now),
                last_imported_at: row.get::<_, Option<String>>(12)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn save_conversation_message(&self, msg: &ConversationMessage) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversation_messages(id,conversation_id,message_index,role,content,
               tool_calls_json,timestamp,metadata_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
               content=excluded.content,
               tool_calls_json=excluded.tool_calls_json,
               metadata_json=excluded.metadata_json",
            params![
                msg.id,
                msg.conversation_id,
                msg.message_index as i64,
                msg.role,
                msg.content,
                msg.tool_calls_json,
                msg.timestamp.as_ref().map(|d| d.to_rfc3339()),
                msg.metadata_json,
            ],
        )?;
        Ok(())
    }

    pub fn list_conversation_messages(
        &self,
        conversation_id: &str,
        limit: u32,
    ) -> Result<Vec<ConversationMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,conversation_id,message_index,role,content,tool_calls_json,timestamp,metadata_json
             FROM conversation_messages WHERE conversation_id=?1 ORDER BY message_index ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![conversation_id, limit as i64], |row| {
            Ok(ConversationMessage {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_index: row.get::<_, i64>(2)? as u32,
                role: row.get(3)?,
                content: row.get(4)?,
                tool_calls_json: row.get(5)?,
                timestamp: row.get::<_, Option<String>>(6)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                metadata_json: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn search_conversation_messages(
        &self,
        workspace_id: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<ConversationMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT cm.id,cm.conversation_id,cm.message_index,cm.role,cm.content,
               cm.tool_calls_json,cm.timestamp,cm.metadata_json
             FROM conversation_messages cm
             JOIN conversations c ON cm.conversation_id = c.id
             WHERE c.workspace_id=?1 AND cm.content LIKE ?2
             ORDER BY cm.message_index ASC LIMIT ?3",
        )?;
        let pattern = format!("%{}%", query);
        let rows = stmt.query_map(params![workspace_id, pattern, limit as i64], |row| {
            Ok(ConversationMessage {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_index: row.get::<_, i64>(2)? as u32,
                role: row.get(3)?,
                content: row.get(4)?,
                tool_calls_json: row.get(5)?,
                timestamp: row.get::<_, Option<String>>(6)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                metadata_json: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn save_compaction_marker(&self, marker: &CompactionMarker) -> Result<()> {
        self.conn.execute(
            "INSERT INTO compaction_markers(id,conversation_id,message_index,marker_type,
               label,summary,detected_automatically,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
               label=excluded.label,
               summary=excluded.summary",
            params![
                marker.id,
                marker.conversation_id,
                marker.message_index as i64,
                marker.marker_type,
                marker.label,
                marker.summary,
                marker.detected_automatically as i32,
                marker.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_compaction_markers(&self, conversation_id: &str) -> Result<Vec<CompactionMarker>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,conversation_id,message_index,marker_type,label,summary,
               detected_automatically,created_at
             FROM compaction_markers WHERE conversation_id=?1 ORDER BY message_index ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(CompactionMarker {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_index: row.get::<_, i64>(2)? as u32,
                marker_type: row.get(3)?,
                label: row.get(4)?,
                summary: row.get(5)?,
                detected_automatically: row.get::<_, i32>(6)? != 0,
                created_at: row
                    .get::<_, String>(7)?
                    .parse()
                    .ok()
                    .unwrap_or_else(Utc::now),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn save_import_run(&self, run: &ConversationImportRun) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversation_import_runs(id,source_id,workspace_id,project_id,
               source_path,started_at,finished_at,status,messages_imported,messages_skipped,errors_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET
               finished_at=excluded.finished_at,
               status=excluded.status,
               messages_imported=excluded.messages_imported,
               messages_skipped=excluded.messages_skipped,
               errors_json=excluded.errors_json",
            params![
                run.id,
                run.source_id,
                run.workspace_id,
                run.project_id,
                run.source_path,
                run.started_at.to_rfc3339(),
                run.finished_at.as_ref().map(|d| d.to_rfc3339()),
                run.status,
                run.messages_imported as i64,
                run.messages_skipped as i64,
                run.errors_json,
            ],
        )?;
        Ok(())
    }
}
