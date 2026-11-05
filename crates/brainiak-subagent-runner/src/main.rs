//! brainiak-subagent runner (S90-003): standalone subagent profile manager.
//!
//! The CLI dispatches `brainiak subagent <subcommand>` here via process
//! dispatch. This runner owns the real work: create/install/list/test/models
//! setup. The CLI becomes a thin argv-forwarder; `brainiak_subagents` is
//! unlinked from the CLI's runtime path once S90-003 wave 2 lands.
//!
//! ABI: JSON on stdout for machine-readable commands (`manifest`, `models`,
//! `test`, `list`). Human-readable text for `setup`, `create`, `install`.

use anyhow::{Result, anyhow};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "brainiak-subagent",
    version,
    about = "Brainiak subagent runner"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Print the runner manifest (ABI contract) as JSON
    Manifest,
    /// Show supported providers and known profiles
    Setup,
    /// Create a new subagent profile
    Create {
        /// Profile name (e.g. context-librarian, safe-coder)
        profile: String,
        /// Provider id (copilot, claude-code, cursor, ...)
        #[arg(long)]
        provider: String,
        /// Workspace id
        #[arg(long)]
        workspace: String,
        /// Model selection strategy
        #[arg(long, default_value = "prefer-free-or-included")]
        model_strategy: String,
        /// Install immediately after creation
        #[arg(long, default_value_t = false)]
        install: bool,
        /// Install at user-global scope instead of workspace
        #[arg(long, default_value_t = false)]
        global: bool,
    },
    /// List models available for a provider
    Models {
        /// Provider id
        provider: String,
    },
    /// Validate a stored subagent profile
    Test {
        /// Profile id
        id: String,
    },
    /// Install a stored subagent profile into its workspace
    Install {
        /// Profile id
        id: String,
    },
    /// List stored subagent profiles
    List,
}

fn brainiak_home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".brainiak")
}

fn parse_strategy(s: &str) -> brainiak_subagents::ModelStrategy {
    match s {
        "prefer-low-cost" => brainiak_subagents::ModelStrategy::PreferLowCost,
        "prefer-balanced" => brainiak_subagents::ModelStrategy::PreferBalanced,
        "prefer-best" => brainiak_subagents::ModelStrategy::PreferBest,
        "manual" => brainiak_subagents::ModelStrategy::Manual,
        _ => brainiak_subagents::ModelStrategy::PreferFreeOrIncluded,
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let base = brainiak_home();
    let dir = base.join("subagents");
    std::fs::create_dir_all(&dir)?;

    match cli.command {
        None => {
            println!(
                "usage: brainiak-subagent manifest | setup | create <profile> --provider <p> --workspace <ws> | models <provider> | test <id> | install <id> | list"
            );
        }
        Some(Commands::Manifest) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "name": "brainiak-subagent",
                    "version": env!("CARGO_PKG_VERSION"),
                    "abi_version": 1u32,
                }))?
            );
        }
        Some(Commands::Setup) => {
            println!(
                "supported_providers:{}",
                brainiak_subagents::supported_providers().join(",")
            );
            println!(
                "known_profiles:{}",
                brainiak_subagents::known_profiles().join(",")
            );
            println!();
            println!(
                "Usage: brainiak subagent create <profile> --provider <provider> --workspace <ws> [--install] [--global]"
            );
        }
        Some(Commands::Create {
            profile,
            provider,
            workspace,
            model_strategy,
            install,
            global,
        }) => {
            let strategy = parse_strategy(&model_strategy);
            let generated = if global {
                brainiak_subagents::generate_profile_global(
                    &profile, &provider, &workspace, strategy,
                )
            } else {
                brainiak_subagents::generate_profile(&profile, &provider, &workspace, strategy)
            };
            let out = dir.join(format!("{}.json", generated.id));
            brainiak_subagents::save_profile(
                out.to_str()
                    .ok_or_else(|| anyhow!("invalid profile path"))?,
                &generated,
            )?;
            if install {
                let install_base: PathBuf = if global {
                    std::env::var_os("USERPROFILE")
                        .or_else(|| std::env::var_os("HOME"))
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."))
                } else {
                    // Resolve workspace root from storage when available; fall back to cwd.
                    let db_path = base.join("auth.db");
                    let ws_root = if db_path.exists() {
                        brainiak_storage::Storage::open(
                            db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?,
                        )
                        .ok()
                        .and_then(|s| s.list_workspaces().ok())
                        .and_then(|ws| {
                            ws.iter()
                                .find(|w| w.id == workspace)
                                .and_then(|w| w.roots.first().cloned())
                        })
                        .unwrap_or_else(|| ".".to_string())
                    } else {
                        ".".to_string()
                    };
                    PathBuf::from(ws_root)
                };
                let installed =
                    brainiak_subagents::install_profile(&generated, &install_base, false)?;
                println!(
                    "subagent_installed:{} scope:{} files:{}",
                    generated.id,
                    if global { "global" } else { "project" },
                    installed.join(",")
                );
            } else {
                println!(
                    "subagent_created:{} scope:{}",
                    generated.id,
                    if matches!(generated.scope, brainiak_subagents::InstallScope::Global) {
                        "global"
                    } else {
                        "project"
                    }
                );
            }
        }
        Some(Commands::Models { provider }) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&brainiak_subagents::provider_models(&provider))?
            );
        }
        Some(Commands::Test { id }) => {
            let path = dir.join(format!("{}.json", id));
            if !path.exists() {
                println!("subagent_test:missing id:{id}");
                println!("Run: brainiak subagent list  (to see known profile IDs)");
                return Ok(());
            }
            let raw = std::fs::read(&path)?;
            match serde_json::from_slice::<brainiak_subagents::SubagentProfile>(&raw) {
                Err(e) => println!("subagent_test:invalid_json error:{e}"),
                Ok(profile) => {
                    println!("[ok] file: {}", path.display());
                    println!("[ok] id: {}", profile.id);
                    println!("[ok] profile: {}", profile.profile);
                    println!("[ok] provider: {}", profile.provider);
                    println!("[ok] workspace: {}", profile.workspace);
                    println!("[ok] permissions: {}", profile.permissions.join(", "));
                    println!("[ok] tools_allowed: {}", profile.tools_allowed.join(", "));
                    if !profile.tools_denied.is_empty() {
                        println!("[ok] tools_denied: {}", profile.tools_denied.join(", "));
                    }
                    println!("[ok] generated_files: {}", profile.generated_files.len());
                    for gf in &profile.generated_files {
                        println!("       - {}", gf.path);
                    }
                    println!("subagent_test:ok");
                }
            }
        }
        Some(Commands::Install { id }) => {
            let path = dir.join(format!("{}.json", id));
            if !path.exists() {
                println!("subagent_not_found:{id}");
            } else {
                let profile: brainiak_subagents::SubagentProfile =
                    serde_json::from_slice(&std::fs::read(&path)?)?;
                let db_path = base.join("auth.db");
                let ws_root = if db_path.exists() {
                    brainiak_storage::Storage::open(
                        db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?,
                    )
                    .ok()
                    .and_then(|s| s.list_workspaces().ok())
                    .and_then(|ws| {
                        ws.iter()
                            .find(|w| w.id == profile.workspace)
                            .and_then(|w| w.roots.first().cloned())
                    })
                    .unwrap_or_else(|| ".".to_string())
                } else {
                    ".".to_string()
                };
                let installed = brainiak_subagents::install_profile(
                    &profile,
                    std::path::Path::new(&ws_root),
                    false,
                )?;
                println!("subagent_installed:{id} files:{}", installed.join(","));
            }
        }
        Some(Commands::List) => {
            let mut entries: Vec<_> = std::fs::read_dir(&dir)?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .collect();
            entries.sort_by_key(|e| e.file_name());
            if entries.is_empty() {
                println!("no_subagents");
                return Ok(());
            }
            println!(
                "{:<36}  {:<20}  {:<15}  workspace",
                "id", "profile", "provider"
            );
            println!("{}", "-".repeat(80));
            for entry in entries {
                let raw = std::fs::read_to_string(entry.path()).unwrap_or_default();
                let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let profile = v.get("profile").and_then(|x| x.as_str()).unwrap_or("?");
                let provider = v.get("provider").and_then(|x| x.as_str()).unwrap_or("?");
                let workspace = v.get("workspace").and_then(|x| x.as_str()).unwrap_or("?");
                println!(
                    "{:<36}  {:<20}  {:<15}  {}",
                    id, profile, provider, workspace
                );
            }
        }
    }
    Ok(())
}
