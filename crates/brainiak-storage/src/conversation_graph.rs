//! Conversation graph storage — persists conversation nodes and edges to SQLite.
//!
//! This module provides CRUD operations for the `conversation_nodes` and
//! `conversation_edges` tables introduced in Sprint 33. Conversation turns are
//! saved as typed nodes connected by typed edges, enabling deterministic
//! retrieval of relevant context instead of linear history replay.
//!
//! Secrets are NEVER stored in clear text — `content_redacted` must already be
//! sanitized before persistence.

use crate::{Result, Storage, StorageError};
use rusqlite::params;

/// A conversation graph node row — a single typed turn or artifact.
///
/// Mirrors the `conversation_nodes` table. `content_redacted` must already be
/// sanitized (secrets replaced with placeholders) before being stored.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StoredConversationNode {
    pub id: String,
    pub project_id: String,
    pub conversation_id: String,
    pub node_type: String,
    pub timestamp: String,
    pub content_redacted: String,
    pub content_hash: String,
    pub embedding_id: Option<String>,
    pub source: String,
    pub security_label: String,
    pub confidence: f64,
    pub metadata: String,
}

/// A conversation graph edge row — a typed relationship between two nodes.
///
/// Mirrors the `conversation_edges` table.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StoredConversationEdge {
    pub id: String,
    pub source_node_id: String,
    pub target_node_id: String,
    pub edge_type: String,
    pub weight: f64,
    pub created_at: String,
    pub metadata: String,
}

impl Storage {
    /// Appends a conversation node to the `conversation_nodes` table.
    ///
    /// Replaces the row on id conflict (upsert) so re-imports are idempotent.
    pub fn append_conversation_node(&self, node: &StoredConversationNode) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversation_nodes(
                id, project_id, conversation_id, node_type, timestamp,
                content_redacted, content_hash, embedding_id, source,
                security_label, confidence, metadata
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
            ON CONFLICT(id) DO UPDATE SET
                project_id=excluded.project_id,
                conversation_id=excluded.conversation_id,
                node_type=excluded.node_type,
                timestamp=excluded.timestamp,
                content_redacted=excluded.content_redacted,
                content_hash=excluded.content_hash,
                embedding_id=excluded.embedding_id,
                source=excluded.source,
                security_label=excluded.security_label,
                confidence=excluded.confidence,
                metadata=excluded.metadata",
            params![
                node.id,
                node.project_id,
                node.conversation_id,
                node.node_type,
                node.timestamp,
                node.content_redacted,
                node.content_hash,
                node.embedding_id,
                node.source,
                node.security_label,
                node.confidence,
                node.metadata,
            ],
        )?;
        Ok(())
    }

    /// Appends a conversation edge to the `conversation_edges` table.
    ///
    /// Replaces the row on id conflict (upsert) so re-imports are idempotent.
    pub fn append_conversation_edge(&self, edge: &StoredConversationEdge) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversation_edges(
                id, source_node_id, target_node_id, edge_type, weight,
                created_at, metadata
            ) VALUES (?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(id) DO UPDATE SET
                source_node_id=excluded.source_node_id,
                target_node_id=excluded.target_node_id,
                edge_type=excluded.edge_type,
                weight=excluded.weight,
                metadata=excluded.metadata",
            params![
                edge.id,
                edge.source_node_id,
                edge.target_node_id,
                edge.edge_type,
                edge.weight,
                edge.created_at,
                edge.metadata,
            ],
        )?;
        Ok(())
    }

    /// Returns all conversation nodes for a specific conversation, ordered
    /// by timestamp ascending (oldest first).
    pub fn list_conversation_nodes(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<StoredConversationNode>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, conversation_id, node_type, timestamp,
                    content_redacted, content_hash, embedding_id, source,
                    security_label, confidence, metadata
             FROM conversation_nodes WHERE conversation_id=?1 ORDER BY timestamp ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], map_conversation_node)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Returns all conversation nodes for a specific project, ordered by
    /// timestamp descending (newest first). Used for cross-conversation
    /// retrieval.
    pub fn list_project_conversation_nodes(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<StoredConversationNode>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, conversation_id, node_type, timestamp,
                    content_redacted, content_hash, embedding_id, source,
                    security_label, confidence, metadata
             FROM conversation_nodes WHERE project_id=?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![project_id, limit as i64], map_conversation_node)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Returns all conversation edges where the given node is the source,
    /// ordered by creation time ascending.
    pub fn list_conversation_edges(
        &self,
        source_node_id: &str,
    ) -> Result<Vec<StoredConversationEdge>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, source_node_id, target_node_id, edge_type, weight,
                    created_at, metadata
             FROM conversation_edges WHERE source_node_id=?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![source_node_id], map_conversation_edge)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Returns all conversation edges for a set of node ids (both as source
    /// and target). Used to traverse the graph during retrieval.
    pub fn list_conversation_edges_for_nodes(
        &self,
        node_ids: &[&str],
    ) -> Result<Vec<StoredConversationEdge>> {
        if node_ids.is_empty() {
            return Ok(Vec::new());
        }
        // Use anonymous (?) placeholders so params are consumed sequentially.
        // The same set of node ids is bound twice: once for source_node_id,
        // once for target_node_id.
        let placeholders = (0..node_ids.len())
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT id, source_node_id, target_node_id, edge_type, weight,
                    created_at, metadata
             FROM conversation_edges
             WHERE source_node_id IN ({placeholders}) OR target_node_id IN ({placeholders})
             ORDER BY created_at ASC"
        );
        // Build owned param values so the references live long enough.
        let owned: Vec<String> = node_ids.iter().map(|s| s.to_string()).collect();
        let mut params_vec: Vec<&dyn rusqlite::ToSql> = Vec::with_capacity(owned.len() * 2);
        for s in &owned {
            params_vec.push(s);
        }
        for s in &owned {
            params_vec.push(s);
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_vec.as_slice(), map_conversation_edge)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Counts the number of conversation nodes for a conversation.
    pub fn count_conversation_nodes(&self, conversation_id: &str) -> Result<i64> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM conversation_nodes WHERE conversation_id=?1",
            params![conversation_id],
            |row| row.get(0),
        )?;
        Ok(count)
    }
}

fn map_conversation_node(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredConversationNode> {
    Ok(StoredConversationNode {
        id: row.get(0)?,
        project_id: row.get(1)?,
        conversation_id: row.get(2)?,
        node_type: row.get(3)?,
        timestamp: row.get(4)?,
        content_redacted: row.get(5)?,
        content_hash: row.get(6)?,
        embedding_id: row.get(7)?,
        source: row.get(8)?,
        security_label: row.get(9)?,
        confidence: row.get(10)?,
        metadata: row.get(11)?,
    })
}

fn map_conversation_edge(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredConversationEdge> {
    Ok(StoredConversationEdge {
        id: row.get(0)?,
        source_node_id: row.get(1)?,
        target_node_id: row.get(2)?,
        edge_type: row.get(3)?,
        weight: row.get(4)?,
        created_at: row.get(5)?,
        metadata: row.get(6)?,
    })
}

// Silence unused-import warning for StorageError when only Result is used.
#[allow(dead_code)]
fn _ensure_storage_error_imported() -> StorageError {
    StorageError::NotFound(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Storage;

    fn in_memory() -> Storage {
        Storage::open(":memory:").unwrap()
    }

    fn make_node(id: &str, conversation_id: &str, project_id: &str) -> StoredConversationNode {
        StoredConversationNode {
            id: id.to_string(),
            project_id: project_id.to_string(),
            conversation_id: conversation_id.to_string(),
            node_type: "user_request".to_string(),
            timestamp: chrono::Utc::now().to_rfc3339(),
            content_redacted: "How do I fix the build?".to_string(),
            content_hash: "abc123".to_string(),
            embedding_id: None,
            source: "copilot".to_string(),
            security_label: "internal".to_string(),
            confidence: 0.8,
            metadata: "{}".to_string(),
        }
    }

    fn make_edge(id: &str, source: &str, target: &str) -> StoredConversationEdge {
        StoredConversationEdge {
            id: id.to_string(),
            source_node_id: source.to_string(),
            target_node_id: target.to_string(),
            edge_type: "mentions_file".to_string(),
            weight: 1.0,
            created_at: chrono::Utc::now().to_rfc3339(),
            metadata: "{}".to_string(),
        }
    }

    #[test]
    fn append_and_list_node() {
        let storage = in_memory();
        let node = make_node("n1", "conv_1", "proj_1");
        storage.append_conversation_node(&node).unwrap();

        let retrieved = storage.list_conversation_nodes("conv_1").unwrap();
        assert_eq!(retrieved.len(), 1);
        assert_eq!(retrieved[0].id, "n1");
        assert_eq!(retrieved[0].node_type, "user_request");
        assert!((retrieved[0].confidence - 0.8).abs() < f64::EPSILON);
    }

    #[test]
    fn append_node_is_idempotent_upsert() {
        let storage = in_memory();
        let mut node = make_node("n1", "conv_1", "proj_1");
        storage.append_conversation_node(&node).unwrap();

        // Re-insert with updated content — should replace, not duplicate.
        node.content_redacted = "Updated content".to_string();
        storage.append_conversation_node(&node).unwrap();

        let retrieved = storage.list_conversation_nodes("conv_1").unwrap();
        assert_eq!(retrieved.len(), 1);
        assert_eq!(retrieved[0].content_redacted, "Updated content");
    }

    #[test]
    fn list_nodes_filters_by_conversation() {
        let storage = in_memory();
        storage
            .append_conversation_node(&make_node("n1", "conv_a", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n2", "conv_b", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n3", "conv_a", "proj_1"))
            .unwrap();

        let conv_a = storage.list_conversation_nodes("conv_a").unwrap();
        assert_eq!(conv_a.len(), 2);
        let conv_b = storage.list_conversation_nodes("conv_b").unwrap();
        assert_eq!(conv_b.len(), 1);
    }

    #[test]
    fn list_project_nodes_across_conversations() {
        let storage = in_memory();
        storage
            .append_conversation_node(&make_node("n1", "conv_a", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n2", "conv_b", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n3", "conv_c", "proj_2"))
            .unwrap();

        let proj_1 = storage
            .list_project_conversation_nodes("proj_1", 100)
            .unwrap();
        assert_eq!(proj_1.len(), 2);
        let proj_2 = storage
            .list_project_conversation_nodes("proj_2", 100)
            .unwrap();
        assert_eq!(proj_2.len(), 1);
    }

    #[test]
    fn append_and_list_edge() {
        let storage = in_memory();
        storage
            .append_conversation_node(&make_node("n1", "conv_1", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n2", "conv_1", "proj_1"))
            .unwrap();
        let edge = make_edge("e1", "n1", "n2");
        storage.append_conversation_edge(&edge).unwrap();

        let retrieved = storage.list_conversation_edges("n1").unwrap();
        assert_eq!(retrieved.len(), 1);
        assert_eq!(retrieved[0].id, "e1");
        assert_eq!(retrieved[0].edge_type, "mentions_file");
        assert!((retrieved[0].weight - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn append_edge_is_idempotent_upsert() {
        let storage = in_memory();
        let mut edge = make_edge("e1", "n1", "n2");
        storage.append_conversation_edge(&edge).unwrap();

        edge.weight = 0.5;
        storage.append_conversation_edge(&edge).unwrap();

        let retrieved = storage.list_conversation_edges("n1").unwrap();
        assert_eq!(retrieved.len(), 1);
        assert!((retrieved[0].weight - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn list_edges_for_nodes_returns_both_directions() {
        let storage = in_memory();
        storage
            .append_conversation_edge(&make_edge("e1", "n1", "n2"))
            .unwrap();
        storage
            .append_conversation_edge(&make_edge("e2", "n3", "n1"))
            .unwrap();
        storage
            .append_conversation_edge(&make_edge("e3", "n4", "n5"))
            .unwrap();

        let edges = storage.list_conversation_edges_for_nodes(&["n1"]).unwrap();
        assert_eq!(edges.len(), 2);
    }

    #[test]
    fn list_edges_for_empty_node_ids_returns_empty() {
        let storage = in_memory();
        let edges = storage.list_conversation_edges_for_nodes(&[]).unwrap();
        assert!(edges.is_empty());
    }

    #[test]
    fn count_nodes_for_conversation() {
        let storage = in_memory();
        storage
            .append_conversation_node(&make_node("n1", "conv_1", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n2", "conv_1", "proj_1"))
            .unwrap();
        storage
            .append_conversation_node(&make_node("n3", "conv_2", "proj_1"))
            .unwrap();

        assert_eq!(storage.count_conversation_nodes("conv_1").unwrap(), 2);
        assert_eq!(storage.count_conversation_nodes("conv_2").unwrap(), 1);
        assert_eq!(storage.count_conversation_nodes("conv_missing").unwrap(), 0);
    }

    #[test]
    fn node_with_optional_embedding_id() {
        let storage = in_memory();
        let mut node = make_node("n1", "conv_1", "proj_1");
        node.embedding_id = Some("emb_123".to_string());
        storage.append_conversation_node(&node).unwrap();

        let retrieved = storage.list_conversation_nodes("conv_1").unwrap();
        assert_eq!(retrieved[0].embedding_id.as_deref(), Some("emb_123"));
    }

    #[test]
    fn node_metadata_roundtrip() {
        let storage = in_memory();
        let mut node = make_node("n1", "conv_1", "proj_1");
        node.metadata = r#"{"files":["src/main.rs"],"symbols":["main"]}"#.to_string();
        storage.append_conversation_node(&node).unwrap();

        let retrieved = storage.list_conversation_nodes("conv_1").unwrap();
        assert_eq!(retrieved[0].metadata, node.metadata);
    }
}
