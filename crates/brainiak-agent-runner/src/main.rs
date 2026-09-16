//! brainiak-agent runner (S87-002): standalone harness-loop executor.
//!
//! The CLI dispatches `brainiak agent run` here via process dispatch. The
//! runner loads the agent profile from `~/.brainiak/agents/`, resolves the
//! model provider, builds the harness loop (tools via the MCP canonical
//! provider), streams JSON events on stdout (`--json`), and persists run
//! history to SQLite.

use anyhow::{Result, anyhow};
use brainiak_agents::run_managed_agent;
use brainiak_storage::Storage;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "brainiak-agent", version, about = "Brainiak agent runner")]
struct AgentCli {
    #[command(subcommand)]
    command: Option<AgentCommands>,
}

#[derive(Subcommand)]
enum AgentCommands {
    /// Print the runner manifest (ABI contract)
    Manifest,
    /// Run a managed agent on a task
    Run {
        /// Agent profile id (as saved by `brainiak agent create`)
        #[arg(long)]
        id: String,
        /// The task to execute
        #[arg(long)]
        task: String,
        /// Override workspace
        #[arg(long)]
        workspace: Option<String>,
        /// Max loop steps
        #[arg(long, default_value_t = 10)]
        max_steps: u32,
        /// Emit JSON events on stdout
        #[arg(long, default_value_t = false)]
        json: bool,
    },
}

fn brainiak_home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".brainiak")
}

fn main() -> Result<()> {
    let cli = AgentCli::parse();
    let base = brainiak_home();
    let db_path = base.join("auth.db");
    let storage = Storage::open(db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?)?;
    match cli.command {
        None => {
            println!(
                "usage: brainiak-agent manifest | brainiak-agent run --id <id> --task <task> [--json]"
            );
        }
        Some(AgentCommands::Manifest) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "name": "brainiak-agent",
                    "version": env!("CARGO_PKG_VERSION"),
                    "abi_version": 1u32,
                }))?
            );
        }
        Some(AgentCommands::Run {
            id,
            task,
            workspace,
            max_steps,
            json,
        }) => {
            let agents_dir = base.join("agents");
            let profile_path = agents_dir.join(format!("{id}.json"));
            let raw = std::fs::read_to_string(&profile_path).map_err(|_| {
                anyhow!("agent profile '{id}' not found — run: brainiak agent create")
            })?;
            let profile: brainiak_agents::ManagedAgentProfile = serde_json::from_str(&raw)?;
            let ws_id = workspace.as_deref().unwrap_or(&profile.workspace_id);

            let stored = storage
                .get_model_provider(&profile.model_provider_id)?
                .ok_or_else(|| {
                    anyhow!("provider '{}' not registered", profile.model_provider_id)
                })?;
            let prov_config = brainiak_storage::stored_to_provider_config(&stored)
                .ok_or_else(|| anyhow!("provider config corrupted"))?;
            let client: std::sync::Arc<dyn brainiak_models::ModelClient> =
                std::sync::Arc::from(brainiak_models::create_client(prov_config)?);

            let index = {
                let idx_path = base.join("workspaces").join(ws_id).join("index.json");
                if idx_path.exists() {
                    let raw = std::fs::read_to_string(idx_path)?;
                    let value: serde_json::Value = serde_json::from_str(&raw)?;
                    serde_json::from_value(value["index"].clone()).unwrap_or_default()
                } else {
                    brainiak_indexer::IndexOutput::default()
                }
            };
            let policy = brainiak_policy::WorkspacePolicy {
                workspace_id: ws_id.to_string(),
                ..Default::default()
            };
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
            let _ = max_steps; // profile max_steps honored by the runner internally
            let finished_at = chrono::Utc::now().to_rfc3339();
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
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&serde_json::json!({
                        "event": "agent_run_complete",
                        "agent_id": result.agent_id,
                        "success": result.success,
                        "final_response": result.final_response,
                    }))?
                );
            } else {
                println!("agent_run:{} success:{}", stored_run.id, stored_run.success);
                if let Some(resp) = &result.final_response {
                    println!("{resp}");
                }
            }
        }
    }
    Ok(())
}
