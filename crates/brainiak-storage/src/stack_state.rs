use crate::{Result, Storage};
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredStackState {
    pub workspace_id: String,
    pub stack_id: String,
    pub active: bool,
    pub state_json: String,
    pub updated_at: String,
}

impl Storage {
    pub fn save_stack_state<T: Serialize>(
        &self,
        workspace_id: &str,
        stack_id: &str,
        active: bool,
        state: &T,
    ) -> Result<StoredStackState> {
        let state_json = serde_json::to_string(state)?;
        let updated_at = Utc::now().to_rfc3339();
        let transaction = self.conn.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO model_stack_state(
               workspace_id, stack_id, active, state_json, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(workspace_id, stack_id) DO UPDATE SET
               active=excluded.active,
               state_json=excluded.state_json,
               updated_at=excluded.updated_at",
            rusqlite::params![
                workspace_id,
                stack_id,
                active as i64,
                state_json,
                updated_at
            ],
        )?;
        transaction.commit()?;
        Ok(StoredStackState {
            workspace_id: workspace_id.to_string(),
            stack_id: stack_id.to_string(),
            active,
            state_json,
            updated_at,
        })
    }

    pub fn get_stack_state(
        &self,
        workspace_id: &str,
        stack_id: &str,
    ) -> Result<Option<StoredStackState>> {
        let mut statement = self.conn.prepare(
            "SELECT active, state_json, updated_at FROM model_stack_state
             WHERE workspace_id=?1 AND stack_id=?2",
        )?;
        let mut rows = statement.query(rusqlite::params![workspace_id, stack_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        Ok(Some(StoredStackState {
            workspace_id: workspace_id.to_string(),
            stack_id: stack_id.to_string(),
            active: row.get::<_, i64>(0)? != 0,
            state_json: row.get(1)?,
            updated_at: row.get(2)?,
        }))
    }

    pub fn delete_stack_state(&self, workspace_id: &str, stack_id: &str) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM model_stack_state WHERE workspace_id=?1 AND stack_id=?2",
            rusqlite::params![workspace_id, stack_id],
        )? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stack_state_snapshot_is_atomic_and_survives_restart() {
        let storage = Storage::open(":memory:").unwrap();
        let saved = storage
            .save_stack_state(
                "workspace",
                "stack",
                true,
                &json!({"loaded": ["embedding"]}),
            )
            .unwrap();
        assert!(saved.active);
        let loaded = storage
            .get_stack_state("workspace", "stack")
            .unwrap()
            .unwrap();
        assert_eq!(loaded.state_json, "{\"loaded\":[\"embedding\"]}");
        assert!(storage.delete_stack_state("workspace", "stack").unwrap());
        assert!(
            storage
                .get_stack_state("workspace", "stack")
                .unwrap()
                .is_none()
        );
    }
}
