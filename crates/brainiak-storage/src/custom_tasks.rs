use crate::Storage;
use anyhow::Result;
use rusqlite::params;

impl Storage {
    // --- custom_tasks ---

    /// Save (insert or replace) a custom task definition.
    pub fn save_custom_task(
        &self,
        workspace_id: &str,
        id: &str,
        command: &str,
        args_json: &str,
        timeout_secs: Option<u64>,
    ) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO custom_tasks(id,workspace_id,command,args_json,timeout_secs,created_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(workspace_id,id) DO UPDATE SET
               command=excluded.command,
               args_json=excluded.args_json,
               timeout_secs=excluded.timeout_secs",
            params![id, workspace_id, command, args_json, timeout_secs, now],
        )?;
        Ok(())
    }

    /// Load all custom tasks for a workspace.
    pub fn load_custom_tasks(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<brainiak_sandbox::CustomTask>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,command,args_json,timeout_secs FROM custom_tasks WHERE workspace_id=?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let args_json: String = row.get(2)?;
            let args: Vec<String> = serde_json::from_str(&args_json).unwrap_or_default();
            Ok(brainiak_sandbox::CustomTask {
                id: row.get(0)?,
                command: row.get(1)?,
                args,
                timeout_secs: row.get(3)?,
            })
        })?;
        let rows: Vec<brainiak_sandbox::CustomTask> = rows.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
