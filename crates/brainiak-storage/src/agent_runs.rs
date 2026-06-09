use crate::{Storage, StoredAgentRun};
use anyhow::Result;
use rusqlite::params;

impl Storage {
    // --- agent_runs ---

    /// Persist a completed agent run to the database.
    pub fn save_agent_run(&self, run: &StoredAgentRun) -> Result<()> {
        self.conn.execute(
            "INSERT INTO agent_runs(id,agent_id,workspace_id,task,steps_json,final_response,success,error,started_at,finished_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET
               steps_json=excluded.steps_json,
               final_response=excluded.final_response,
               success=excluded.success,
               error=excluded.error,
               finished_at=excluded.finished_at",
            params![
                run.id, run.agent_id, run.workspace_id, run.task,
                run.steps_json, run.final_response, run.success as i32, run.error,
                run.started_at, run.finished_at,
            ],
        )?;
        Ok(())
    }

    /// List agent runs for a workspace, most recent first.
    pub fn list_agent_runs(&self, workspace_id: &str, limit: usize) -> Result<Vec<StoredAgentRun>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,agent_id,workspace_id,task,steps_json,final_response,success,error,started_at,finished_at
             FROM agent_runs WHERE workspace_id=?1 ORDER BY finished_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workspace_id, limit as i64], |row| {
            Ok(StoredAgentRun {
                id: row.get(0)?,
                agent_id: row.get(1)?,
                workspace_id: row.get(2)?,
                task: row.get(3)?,
                steps_json: row.get(4)?,
                final_response: row.get(5)?,
                success: row.get::<_, i32>(6)? != 0,
                error: row.get(7)?,
                started_at: row.get(8)?,
                finished_at: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Get a single agent run by ID.
    pub fn get_agent_run(&self, run_id: &str) -> Result<Option<StoredAgentRun>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,agent_id,workspace_id,task,steps_json,final_response,success,error,started_at,finished_at
             FROM agent_runs WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![run_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(StoredAgentRun {
                id: row.get(0)?,
                agent_id: row.get(1)?,
                workspace_id: row.get(2)?,
                task: row.get(3)?,
                steps_json: row.get(4)?,
                final_response: row.get(5)?,
                success: row.get::<_, i32>(6)? != 0,
                error: row.get(7)?,
                started_at: row.get(8)?,
                finished_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }
}
