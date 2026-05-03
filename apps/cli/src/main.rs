use anyhow::{Result, anyhow};
use brainiak_auth::{hash_password, verify_password};
use brainiak_core::{AppConfig, RuntimeMode, StorageMode, Workspace};
use brainiak_git::{changed_files, current_branch};
use brainiak_indexer::build_index;
use brainiak_storage::Storage;
use chrono::Utc;
use clap::{Parser, Subcommand};
use dirs::home_dir;
use std::fs;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "brainiak")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init { #[arg(long)] password: String },
    Login { #[arg(long)] password: String },
    Workspace { #[command(subcommand)] command: WorkspaceCommands },
    Index { #[command(subcommand)] command: IndexCommands },
}

#[derive(Subcommand)]
enum WorkspaceCommands {
    Create { id: String, #[arg(long)] path: String, #[arg(long, default_value = "local_only")] storage: String, #[arg(long, default_value = "external_ide_subagent")] runtime: String },
    List,
    Status { id: String },
}

#[derive(Subcommand)]
enum IndexCommands {
    Rebuild { #[arg(long)] workspace: String },
    Status { #[arg(long)] workspace: String },
}

fn brainiak_home() -> Result<PathBuf> {
    let Some(home) = home_dir() else { return Err(anyhow!("could not resolve home")); };
    Ok(home.join(".brainiak"))
}

fn ensure_layout(base: &PathBuf) -> Result<()> {
    for path in [base.to_path_buf(), base.join("global"), base.join("workspaces"), base.join("logs"), base.join("secrets")] {
        fs::create_dir_all(path)?;
    }
    Ok(())
}

fn parse_storage(input: &str) -> StorageMode {
    match input { "local_plus_backup" | "local-plus-backup" => StorageMode::LocalPlusBackup, "online_only" | "online-only" => StorageMode::OnlineOnly, _ => StorageMode::LocalOnly }
}

fn parse_runtime(input: &str) -> RuntimeMode {
    match input { "deterministic_only" | "deterministic-only" => RuntimeMode::DeterministicOnly, "local_micro_agent" | "local-micro-agent" => RuntimeMode::LocalMicroAgent, "hybrid" => RuntimeMode::Hybrid, _ => RuntimeMode::ExternalIdeSubagent }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let base = brainiak_home()?;
    ensure_layout(&base)?;
    let db_path = base.join("auth.db");
    let storage = Storage::open(db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?)?;

    match cli.command {
        Commands::Init { password } => {
            let cfg = AppConfig::default();
            storage.put_config("config", &toml::to_string(&cfg)?)?;
            let hash = hash_password(&password)?;
            storage.upsert_user(&hash, "recovery-key-placeholder")?;
            println!("Brainiak initialized at {}", base.display());
        }
        Commands::Login { password } => {
            let Some(hash) = storage.get_user_hash()? else { return Err(anyhow!("run `brainiak init --password <pwd>` first")); };
            let ok = verify_password(&password, &hash)?;
            println!("{}", if ok { "login_ok" } else { "login_failed" });
        }
        Commands::Workspace { command } => match command {
            WorkspaceCommands::Create { id, path, storage: storage_mode, runtime } => {
                let workspace = Workspace { id: id.clone(), name: id.clone(), roots: vec![path], storage_mode: parse_storage(&storage_mode), runtime_mode: parse_runtime(&runtime), created_at: Utc::now() };
                storage.create_workspace(&workspace)?;
                let ws_dir = base.join("workspaces").join(&id);
                fs::create_dir_all(ws_dir)?;
                println!("workspace_created:{id}");
            }
            WorkspaceCommands::List => {
                for ws in storage.list_workspaces()? { println!("{} -> {:?} / {:?}", ws.id, ws.storage_mode, ws.runtime_mode); }
            }
            WorkspaceCommands::Status { id } => {
                let all = storage.list_workspaces()?;
                let ws = all.into_iter().find(|w| w.id == id);
                println!("{}", serde_json::to_string_pretty(&ws)?);
            }
        },
        Commands::Index { command } => match command {
            IndexCommands::Rebuild { workspace } => {
                let all = storage.list_workspaces()?;
                let ws = all.into_iter().find(|w| w.id == workspace).ok_or_else(|| anyhow!("workspace not found"))?;
                let index = build_index(&ws.roots)?;
                let branch = ws.roots.first().and_then(|r| current_branch(r).ok()).unwrap_or_else(|| "unknown".to_string());
                let changed = ws.roots.first().and_then(|r| changed_files(r).ok()).unwrap_or_default();
                let payload = serde_json::json!({"workspace": ws.id, "branch": branch, "changed_files": changed, "index": index});
                let out_path = base.join("workspaces").join(&workspace).join("index.json");
                fs::write(&out_path, serde_json::to_vec_pretty(&payload)?)?;
                println!("index_rebuilt:{}", out_path.display());
            }
            IndexCommands::Status { workspace } => {
                let out_path = base.join("workspaces").join(&workspace).join("index.json");
                if out_path.exists() { println!("{}", fs::read_to_string(out_path)?); }
                else { println!("index_missing"); }
            }
        }
    }

    Ok(())
}
