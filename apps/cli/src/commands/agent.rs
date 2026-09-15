//! `agent` command group — S84-004: agent commands keep local imports of
//! the runner (agent.rs is the module's CLI surface; the runner binary
//! dispatch lands with the S85 driver work).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;
use brainiak_agents::{ManagedAgentProfile, build_agent_profile, parse_role, run_managed_agent};

pub(crate) fn run(storage: &Storage, base: &std::path::Path, command: AgentCommands) -> Result<()> {
    let agents_dir = base.join("agents");
    fs::create_dir_all(&agents_dir)?;

    fn load_agents(dir: &std::path::Path) -> Vec<ManagedAgentProfile> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return vec![];
        };
        entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|e| {
                fs::read_to_string(e.path())
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
            })
            .collect()
    }

    fn save_agent(dir: &std::path::Path, profile: &ManagedAgentProfile) -> Result<()> {
        let path = dir.join(format!("{}.json", profile.id));
        fs::write(path, serde_json::to_vec_pretty(profile)?)?;
        Ok(())
    }

    match command {
        AgentCommands::Create {
            workspace,
            role,
            provider,
            model,
            max_steps,
        } => {
            let profile =
                build_agent_profile(&workspace, parse_role(&role), &provider, &model, max_steps);
            save_agent(&agents_dir, &profile)?;
            println!("agent_created:{}", profile.id);
        }
        AgentCommands::List { workspace } => {
            let agents = load_agents(&agents_dir);
            let filtered: Vec<_> = if let Some(ref ws) = workspace {
                agents
                    .into_iter()
                    .filter(|a| a.workspace_id == *ws)
                    .collect()
            } else {
                agents
            };
            for a in &filtered {
                println!(
                    "{} ({}) ws={} provider={} model={}",
                    a.id, a.role, a.workspace_id, a.model_provider_id, a.model_id
                );
            }
            if filtered.is_empty() {
                if workspace.is_some() {
                    println!("no_agents_for_workspace");
                } else {
                    println!("no_agents");
                    println!(
                        "Create one with: brainiak agent create --workspace <ws> --role <role> --provider <provider> --model <model>"
                    );
                }
            }
        }
        AgentCommands::Show { id } => {
            let agents = load_agents(&agents_dir);
            let agent = agents
                .into_iter()
                .find(|a| a.id == id || a.id.starts_with(&id));
            println!("{}", serde_json::to_string_pretty(&agent)?);
        }
        AgentCommands::Run {
            id,
            task,
            workspace,
            max_steps,
        } => {
            let agents = load_agents(&agents_dir);
            let mut profile = agents
                .into_iter()
                .find(|a| a.id == id || a.id.starts_with(&id))
                .ok_or_else(|| anyhow!("agent '{}' not found", id))?;

            // Apply CLI override for max_steps
            if let Some(ms) = max_steps {
                profile.max_steps = ms;
            }

            // Load model provider config from SQLite
            let stored = storage
                        .get_model_provider(&profile.model_provider_id)?
                        .ok_or_else(|| anyhow!(
                            "provider '{}' not registered.\nRun: brainiak model add --id {} --kind <kind> --base-url <url>",
                            profile.model_provider_id,
                            profile.model_provider_id
                        ))?;
            let prov_config = stored_to_provider_config(&stored).ok_or_else(|| {
                anyhow!(
                    "provider '{}' config is corrupted in storage",
                    profile.model_provider_id
                )
            })?;
            let client: std::sync::Arc<dyn brainiak_models::ModelClient> =
                std::sync::Arc::from(brainiak_models::create_client(prov_config)?);

            // Load workspace index if available
            let ws_id = workspace.as_deref().unwrap_or(&profile.workspace_id);
            let index = {
                let idx_path = base.join("workspaces").join(ws_id).join("index.json");
                if idx_path.exists() {
                    let raw = fs::read_to_string(idx_path)?;
                    let value: serde_json::Value = serde_json::from_str(&raw)?;
                    serde_json::from_value(value["index"].clone()).unwrap_or_default()
                } else {
                    brainiak_indexer::IndexOutput::default()
                }
            };

            // Load or default policy
            let policy = WorkspacePolicy {
                workspace_id: ws_id.to_string(),
                ..Default::default()
            };

            // Resolve workspace root path from storage; fall back to "."
            let workspace_root = storage
                .list_workspaces()
                .unwrap_or_default()
                .into_iter()
                .find(|w| w.id == ws_id)
                .and_then(|w| w.roots.into_iter().next())
                .unwrap_or_else(|| ".".to_string());

            let rt = tokio::runtime::Runtime::new()?;
            let started_at = chrono::Utc::now().to_rfc3339();
            let result = rt.block_on(run_managed_agent(
                &profile,
                &task,
                &index,
                &policy,
                client,
                &workspace_root,
            ))?;
            let finished_at = chrono::Utc::now().to_rfc3339();
            // Persist run history to SQLite.
            let run_id = format!("run_{}", uuid::Uuid::new_v4());
            let stored_run = brainiak_storage::StoredAgentRun {
                id: run_id,
                agent_id: result.agent_id.clone(),
                workspace_id: result.workspace_id.clone(),
                task: result.task.clone(),
                steps_json: serde_json::to_string(&result.steps)
                    .unwrap_or_else(|_| "[]".to_string()),
                final_response: result.final_response.clone(),
                success: result.success,
                error: result.error.clone(),
                started_at,
                finished_at,
            };
            let _ = storage.save_agent_run(&stored_run);
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        AgentCommands::RunHistory { workspace, limit } => {
            let runs = storage.list_agent_runs(&workspace, limit)?;
            if runs.is_empty() {
                println!("no_runs");
            } else {
                println!(
                    "{:<36}  {:<36}  {:<7}  {:<19}  task",
                    "run_id", "agent_id", "success", "finished_at"
                );
                println!("{}", "-".repeat(100));
                for r in &runs {
                    let ts = &r.finished_at[..r.finished_at.len().min(19)];
                    let task_preview = if r.task.len() > 40 {
                        format!("{}ΓÇª", &r.task[..39])
                    } else {
                        r.task.clone()
                    };
                    println!(
                        "{:<36}  {:<36}  {:<7}  {:<19}  {}",
                        r.id, r.agent_id, r.success, ts, task_preview
                    );
                }
            }
        }
    }

    Ok(())
}
