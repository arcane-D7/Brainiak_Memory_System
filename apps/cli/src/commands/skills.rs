//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(storage: &Storage, base: &std::path::Path, command: SkillCommands) -> Result<()> {
    let db_path = base.join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())?;

    match command {
        SkillCommands::Create {
            workspace,
            name,
            description,
            instructions,
            trigger_conditions,
            recommended_tools,
            confidence,
        } => {
            let triggers: Vec<String> = if trigger_conditions.is_empty() {
                vec![]
            } else {
                trigger_conditions
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .collect()
            };
            let tools: Vec<String> = if recommended_tools.is_empty() {
                vec![]
            } else {
                recommended_tools
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .collect()
            };
            let now = Utc::now();
            let skill = brainiak_core::WorkflowSkill {
                id: uuid::Uuid::new_v4().to_string(),
                workspace_id: workspace.clone(),
                name,
                description,
                trigger_conditions: triggers,
                recommended_tools: tools,
                instructions,
                source_conversations: vec![],
                source_events: vec![],
                confidence,
                status: brainiak_core::SkillStatus::Candidate,
                created_at: now,
                updated_at: now,
            };
            storage.save_workflow_skill(&skill)?;
            println!(
                "skill_created: id={} name={} confidence={:.2}",
                skill.id, skill.name, confidence
            );
        }
        SkillCommands::List { workspace, status } => {
            let skills = if let Some(ref ws) = workspace {
                storage.list_workflow_skills(ws, status.as_deref())?
            } else {
                // List skills across all workspaces (no filter)
                let mut all = Vec::new();
                for ws_entry in storage.list_workspaces()? {
                    let mut ws_skills =
                        storage.list_workflow_skills(&ws_entry.id, status.as_deref())?;
                    all.append(&mut ws_skills);
                }
                all
            };
            if skills.is_empty() {
                println!("No workflow skills found.");
                println!("Skills are auto-extracted from rich conversations.");
                println!(
                    "  1. Import conversations: brainiak conversations import-all --workspace <ws>"
                );
                println!("  2. Skills will appear as candidates; approve with:");
                println!("     brainiak skills approve --id <skill_id>");
            } else {
                for s in &skills {
                    println!(
                        "{:<36} {:<30} ws={} status={:?} confidence={:.2} triggers={:?}",
                        s.id, s.name, s.workspace_id, s.status, s.confidence, s.trigger_conditions
                    );
                }
            }
        }
        SkillCommands::Approve { id } => {
            if let Some(skills) = find_skill(&storage, &id) {
                let mut s = skills;
                s.status = brainiak_core::SkillStatus::Approved;
                s.updated_at = Utc::now();
                storage.save_workflow_skill(&s)?;
                println!("skill_approved: id={id} name={}", s.name);
            } else {
                println!("Skill '{id}' not found.");
            }
        }
        SkillCommands::Reject { id } => {
            if let Some(skills) = find_skill(&storage, &id) {
                let mut s = skills;
                s.status = brainiak_core::SkillStatus::Rejected;
                s.updated_at = Utc::now();
                storage.save_workflow_skill(&s)?;
                println!("skill_rejected: id={id} name={}", s.name);
            } else {
                println!("Skill '{id}' not found.");
            }
        }
    }

    Ok(())
}
