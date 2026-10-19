//! PII redaction-override persistence (UX-2801).
//!
//! Users can review PII detected in context packs and explicitly override
//! individual matches ("show this anyway"). Overrides persist in SQLite so
//! they survive restarts and are applied on every subsequent
//! `prepare_context_pack` run for the same `(workspace, file, line, pii_type)`
//! coordinate.

use crate::{PiiOverride, Storage};
use anyhow::Result;
use rusqlite::params;

impl Storage {
    /// Record a user-approved exception to PII redaction.
    pub fn add_pii_override(&self, override_: &PiiOverride) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO pii_overrides
               (id, workspace_id, file, line, pii_type, created_at, created_by)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                override_.id,
                override_.workspace_id,
                override_.file,
                override_.line,
                override_.pii_type,
                override_.created_at,
                override_.created_by,
            ],
        )?;
        Ok(())
    }

    /// Load all overrides for a workspace.
    pub fn list_pii_overrides(&self, workspace_id: &str) -> Result<Vec<PiiOverride>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, workspace_id, file, line, pii_type, created_at, created_by
             FROM pii_overrides WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], map_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Remove a single override by id (scoped to the workspace).
    pub fn remove_pii_override(&self, workspace_id: &str, id: &str) -> Result<usize> {
        Ok(self
            .conn
            .execute(
                "DELETE FROM pii_overrides WHERE workspace_id = ?1 AND id = ?2",
                params![workspace_id, id],
            )?)
    }
}

fn map_row(row: &rusqlite::Row<'_>) -> std::result::Result<PiiOverride, rusqlite::Error> {
    Ok(PiiOverride {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        file: row.get(2)?,
        line: row.get(3)?,
        pii_type: row.get(4)?,
        created_at: row.get(5)?,
        created_by: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn storage() -> Storage {
        Storage::open(":memory:").unwrap()
    }

    fn override_(id: &str, pii_type: &str) -> PiiOverride {
        PiiOverride {
            id: id.to_string(),
            workspace_id: "ws-1".to_string(),
            file: "src/config.rs".to_string(),
            line: 42,
            pii_type: pii_type.to_string(),
            created_at: Utc::now().to_rfc3339(),
            created_by: "user".to_string(),
        }
    }

    #[test]
    fn add_and_list_pii_override() {
        let s = storage();
        s.add_pii_override(&override_("p1", "email")).unwrap();
        let list = s.list_pii_overrides("ws-1").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "p1");
        assert_eq!(list[0].pii_type, "email");
        // Scoped to the workspace: another workspace sees nothing.
        assert!(s.list_pii_overrides("ws-2").unwrap().is_empty());
    }

    #[test]
    fn overrides_survive_reopen() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_string();
        {
            let s = Storage::open(&path).unwrap();
            s.add_pii_override(&override_("p2", "api_key_sk")).unwrap();
        }
        let s2 = Storage::open(&path).unwrap();
        let list = s2.list_pii_overrides("ws-1").unwrap();
        assert_eq!(list.len(), 1, "PII overrides must survive a restart");
        assert_eq!(list[0].id, "p2");
    }

    #[test]
    fn remove_pii_override_scoped() {
        let s = storage();
        s.add_pii_override(&override_("p3", "ssn")).unwrap();
        // Removing from a different workspace must be a no-op.
        assert_eq!(s.remove_pii_override("ws-9", "p3").unwrap(), 0);
        assert_eq!(s.list_pii_overrides("ws-1").unwrap().len(), 1);
        assert_eq!(s.remove_pii_override("ws-1", "p3").unwrap(), 1);
        assert!(s.list_pii_overrides("ws-1").unwrap().is_empty());
    }
}
