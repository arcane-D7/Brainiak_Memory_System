use crate::Storage;
use anyhow::Result;
use brainiak_core::{StorageMode, Workspace};
use chrono::{DateTime, Utc};
use rusqlite::params;
use serde_json;

impl Storage {
    pub fn create_workspace(&self, workspace: &Workspace) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO workspaces(id,name,roots,storage_mode,runtime_mode,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                workspace.id,
                workspace.name,
                serde_json::to_string(&workspace.roots)?,
                serde_json::to_string(&workspace.storage_mode)?,
                serde_json::to_string(&workspace.runtime_mode)?,
                workspace.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn delete_workspace(&self, workspace_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM workspaces WHERE id=?1", params![workspace_id])?;
        Ok(())
    }

    pub fn list_workspaces(&self) -> Result<Vec<Workspace>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,roots,storage_mode,runtime_mode,created_at FROM workspaces ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let created_at: String = row.get(5)?;
            let dt = DateTime::parse_from_rfc3339(&created_at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(Workspace {
                id: row.get(0)?,
                name: row.get(1)?,
                roots: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(2)?)
                    .unwrap_or_default(),
                storage_mode: serde_json::from_str::<crate::StorageMode>(&row.get::<_, String>(3)?)
                    .unwrap_or(StorageMode::LocalOnly),
                runtime_mode: serde_json::from_str::<crate::RuntimeMode>(&row.get::<_, String>(4)?)
                    .unwrap_or(brainiak_core::RuntimeMode::ExternalIdeSubagent),
                created_at: dt,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_workspace(&self, workspace_id: &str) -> Result<Option<Workspace>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,roots,storage_mode,runtime_mode,created_at FROM workspaces WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            let created_at: String = row.get(5)?;
            let dt = DateTime::parse_from_rfc3339(&created_at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(Some(Workspace {
                id: row.get(0)?,
                name: row.get(1)?,
                roots: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(2)?)
                    .unwrap_or_default(),
                storage_mode: serde_json::from_str::<crate::StorageMode>(&row.get::<_, String>(3)?)
                    .unwrap_or(StorageMode::LocalOnly),
                runtime_mode: serde_json::from_str::<crate::RuntimeMode>(&row.get::<_, String>(4)?)
                    .unwrap_or(brainiak_core::RuntimeMode::ExternalIdeSubagent),
                created_at: dt,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn set_workspace_mode(&self, workspace_id: &str, storage_mode: StorageMode) -> Result<()> {
        self.conn.execute(
            "UPDATE workspaces SET storage_mode=?1 WHERE id=?2",
            params![serde_json::to_string(&storage_mode)?, workspace_id],
        )?;
        Ok(())
    }

    pub fn save_workspace_policy(&self, workspace_id: &str, policy_json: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO workspace_policies(workspace_id,policy_json,updated_at) VALUES (?1,?2,?3)
             ON CONFLICT(workspace_id) DO UPDATE SET policy_json=excluded.policy_json, updated_at=excluded.updated_at",
            params![workspace_id, policy_json, now],
        )?;
        Ok(())
    }

    pub fn load_workspace_policy(&self, workspace_id: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT policy_json FROM workspace_policies WHERE workspace_id=?1")?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }
}
