use crate::{Storage, StoredGraphEdge, StoredGraphNode};
use anyhow::Result;
use rusqlite::params;

impl Storage {
    // --- graph_nodes ---

    pub fn upsert_graph_node(&self, node: &StoredGraphNode) -> Result<()> {
        self.conn.execute(
            "INSERT INTO graph_nodes(id,workspace_id,kind,label,path,evidence_level,metadata_json,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET label=excluded.label, path=excluded.path,
               evidence_level=excluded.evidence_level, metadata_json=excluded.metadata_json,
               updated_at=excluded.updated_at",
            params![
                node.id, node.workspace_id, node.kind, node.label,
                node.path, node.evidence_level, node.metadata_json, node.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn query_graph_nodes(
        &self,
        workspace_id: &str,
        kind: Option<&str>,
    ) -> Result<Vec<StoredGraphNode>> {
        let (sql, param_kind): (&str, Option<&str>) = if kind.is_some() {
            (
                "SELECT id,workspace_id,kind,label,path,evidence_level,metadata_json,updated_at
              FROM graph_nodes WHERE workspace_id=?1 AND kind=?2 ORDER BY updated_at DESC",
                kind,
            )
        } else {
            (
                "SELECT id,workspace_id,kind,label,path,evidence_level,metadata_json,updated_at
              FROM graph_nodes WHERE workspace_id=?1 ORDER BY updated_at DESC",
                None,
            )
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = if let Some(k) = param_kind {
            stmt.query_map(params![workspace_id, k], map_graph_node)?
        } else {
            stmt.query_map(params![workspace_id], map_graph_node)?
        };
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- graph_edges ---

    pub fn upsert_graph_edge(&self, edge: &StoredGraphEdge) -> Result<()> {
        self.conn.execute(
            "INSERT INTO graph_edges(id,workspace_id,source_id,target_id,kind,weight,metadata_json,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET weight=excluded.weight, metadata_json=excluded.metadata_json",
            params![
                edge.id, edge.workspace_id, edge.source_id, edge.target_id,
                edge.kind, edge.weight, edge.metadata_json, edge.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn query_graph_edges(
        &self,
        workspace_id: &str,
        source_id: Option<&str>,
    ) -> Result<Vec<StoredGraphEdge>> {
        let (sql, param_src): (&str, Option<&str>) =
            if source_id.is_some() {
                ("SELECT id,workspace_id,source_id,target_id,kind,weight,metadata_json,created_at
              FROM graph_edges WHERE workspace_id=?1 AND source_id=?2", source_id)
            } else {
                ("SELECT id,workspace_id,source_id,target_id,kind,weight,metadata_json,created_at
              FROM graph_edges WHERE workspace_id=?1", None)
            };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = if let Some(s) = param_src {
            stmt.query_map(params![workspace_id, s], map_graph_edge)?
        } else {
            stmt.query_map(params![workspace_id], map_graph_edge)?
        };
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

fn map_graph_node(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredGraphNode> {
    Ok(StoredGraphNode {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        kind: row.get(2)?,
        label: row.get(3)?,
        path: row.get(4)?,
        evidence_level: row.get(5)?,
        metadata_json: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn map_graph_edge(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredGraphEdge> {
    Ok(StoredGraphEdge {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        source_id: row.get(2)?,
        target_id: row.get(3)?,
        kind: row.get(4)?,
        weight: row.get(5)?,
        metadata_json: row.get(6)?,
        created_at: row.get(7)?,
    })
}
