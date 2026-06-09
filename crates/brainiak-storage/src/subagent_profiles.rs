use crate::{Storage, StoredSubagentProfile};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;

impl Storage {
    // --- subagent_profiles ---

    pub fn save_subagent_profile(&self, p: &StoredSubagentProfile) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO subagent_profiles(id,provider_kind,workspace_id,profile_json,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET provider_kind=excluded.provider_kind,
               profile_json=excluded.profile_json, updated_at=excluded.updated_at",
            params![p.id, p.provider_kind, p.workspace_id, p.profile_json, p.created_at, now],
        )?;
        Ok(())
    }

    pub fn get_subagent_profile(&self, id: &str) -> Result<Option<StoredSubagentProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,provider_kind,workspace_id,profile_json,created_at,updated_at FROM subagent_profiles WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(StoredSubagentProfile {
                id: row.get(0)?,
                provider_kind: row.get(1)?,
                workspace_id: row.get(2)?,
                profile_json: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_all_subagent_profiles(&self) -> Result<Vec<StoredSubagentProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,provider_kind,workspace_id,profile_json,created_at,updated_at
             FROM subagent_profiles ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(StoredSubagentProfile {
                id: row.get(0)?,
                provider_kind: row.get(1)?,
                workspace_id: row.get(2)?,
                profile_json: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn list_subagent_profiles(&self, workspace_id: &str) -> Result<Vec<StoredSubagentProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,provider_kind,workspace_id,profile_json,created_at,updated_at FROM subagent_profiles WHERE workspace_id=?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            Ok(StoredSubagentProfile {
                id: row.get(0)?,
                provider_kind: row.get(1)?,
                workspace_id: row.get(2)?,
                profile_json: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
