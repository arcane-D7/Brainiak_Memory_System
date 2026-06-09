use crate::Storage;
use anyhow::Result;
use brainiak_core::{SkillStatus, WorkflowSkill};
use chrono::Utc;
use rusqlite::params;
use serde_json;

impl Storage {
    // --- workflow_skills (Phase 7) ---

    pub fn save_workflow_skill(&self, skill: &WorkflowSkill) -> Result<()> {
        let triggers = serde_json::to_string(&skill.trigger_conditions).unwrap_or_default();
        let tools = serde_json::to_string(&skill.recommended_tools).unwrap_or_default();
        let convs = serde_json::to_string(&skill.source_conversations).unwrap_or_default();
        let events = serde_json::to_string(&skill.source_events).unwrap_or_default();
        let status_str =
            serde_json::to_string(&skill.status).unwrap_or_else(|_| "\"candidate\"".to_string());
        self.conn.execute(
            "INSERT INTO workflow_skills(id,workspace_id,name,description,
               trigger_conditions_json,recommended_tools_json,instructions,
               source_conversations_json,source_events_json,confidence,status,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET
               description=excluded.description,
               trigger_conditions_json=excluded.trigger_conditions_json,
               recommended_tools_json=excluded.recommended_tools_json,
               instructions=excluded.instructions,
               confidence=excluded.confidence,
               status=excluded.status,
               updated_at=excluded.updated_at",
            params![
                skill.id,
                skill.workspace_id,
                skill.name,
                skill.description,
                triggers,
                tools,
                skill.instructions,
                convs,
                events,
                skill.confidence,
                status_str,
                skill.created_at.to_rfc3339(),
                skill.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_workflow_skills(
        &self,
        workspace_id: &str,
        status: Option<&str>,
    ) -> Result<Vec<WorkflowSkill>> {
        let st = status.unwrap_or("");
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,description,trigger_conditions_json,
               recommended_tools_json,instructions,source_conversations_json,
               source_events_json,confidence,status,created_at,updated_at
             FROM workflow_skills
             WHERE workspace_id=?1 AND (?2='' OR status=?2)
             ORDER BY confidence DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id, st], map_workflow_skill)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn get_workflow_skill(&self, id: &str) -> Result<Option<WorkflowSkill>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,description,trigger_conditions_json,
               recommended_tools_json,instructions,source_conversations_json,
               source_events_json,confidence,status,created_at,updated_at
             FROM workflow_skills WHERE id=?1",
        )?;
        let mut rows = stmt.query_map(params![id], map_workflow_skill)?;
        Ok(rows.next().and_then(|r| r.ok()))
    }
}

fn map_workflow_skill(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkflowSkill> {
    let triggers_str: String = row.get(4)?;
    let tools_str: String = row.get(5)?;
    let convs_str: String = row.get(7)?;
    let events_str: String = row.get(8)?;
    let status_str: String = row.get(10)?;
    Ok(WorkflowSkill {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        trigger_conditions: serde_json::from_str(&triggers_str).unwrap_or_default(),
        recommended_tools: serde_json::from_str(&tools_str).unwrap_or_default(),
        instructions: row.get(6)?,
        source_conversations: serde_json::from_str(&convs_str).unwrap_or_default(),
        source_events: serde_json::from_str(&events_str).unwrap_or_default(),
        confidence: row.get(9)?,
        status: serde_json::from_str(&status_str).unwrap_or(SkillStatus::Candidate),
        created_at: row
            .get::<_, String>(11)?
            .parse()
            .ok()
            .unwrap_or_else(Utc::now),
        updated_at: row
            .get::<_, String>(12)?
            .parse()
            .ok()
            .unwrap_or_else(Utc::now),
    })
}
