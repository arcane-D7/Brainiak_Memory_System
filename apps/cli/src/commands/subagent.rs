//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: SubagentCommands,
) -> Result<()> {
    let dir = base.join("subagents");
    fs::create_dir_all(&dir)?;
    match command {
        SubagentCommands::Setup => {
            println!("supported_providers:{}", supported_providers().join(","));
            println!("known_profiles:{}", known_profiles().join(","));
            println!();
            println!(
                "Usage: brainiak subagent create <profile> --provider <provider> --workspace <ws> [--install] [--global]"
            );
        }
        SubagentCommands::Create {
            profile,
            provider,
            workspace,
            model_strategy,
            install,
            global,
        } => {
            let strategy = match model_strategy.as_str() {
                "prefer-low-cost" => ModelStrategy::PreferLowCost,
                "prefer-balanced" => ModelStrategy::PreferBalanced,
                "prefer-best" => ModelStrategy::PreferBest,
                "manual" => ModelStrategy::Manual,
                _ => ModelStrategy::PreferFreeOrIncluded,
            };
            let generated = if global {
                generate_profile_global(&profile, &provider, &workspace, strategy)
            } else {
                generate_profile(&profile, &provider, &workspace, strategy)
            };
            let out = dir.join(format!("{}.json", generated.id));
            save_profile(
                out.to_str()
                    .ok_or_else(|| anyhow!("invalid profile path"))?,
                &generated,
            )?;
            if install {
                let install_base: std::path::PathBuf = if global {
                    dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."))
                } else {
                    let ws_roots = storage.list_workspaces()?;
                    let ws_root = ws_roots
                        .iter()
                        .find(|w| w.id == workspace)
                        .and_then(|w| w.roots.first().cloned())
                        .unwrap_or_else(|| ".".to_string());
                    std::path::PathBuf::from(ws_root)
                };
                let installed = install_profile(&generated, &install_base, false)?;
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
                    if matches!(generated.scope, InstallScope::Global) {
                        "global"
                    } else {
                        "project"
                    }
                );
            }
        }
        SubagentCommands::Models { provider } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&provider_models(&provider))?
            );
        }
        SubagentCommands::Test { id } => {
            let path = dir.join(format!("{}.json", id));
            if !path.exists() {
                println!("subagent_test:missing id:{id}");
                println!("Run: brainiak subagent list  (to see known profile IDs)");
                return Ok(());
            }
            let raw = fs::read(&path)?;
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
        SubagentCommands::Install { id } => {
            let path = dir.join(format!("{}.json", id));
            if !path.exists() {
                println!("subagent_not_found:{id}");
            } else {
                let profile: brainiak_subagents::SubagentProfile =
                    serde_json::from_slice(&fs::read(&path)?)?;
                // Install into the workspace root
                let ws_roots = storage.list_workspaces()?;
                let ws_root = ws_roots
                    .iter()
                    .find(|w| w.id == profile.workspace)
                    .and_then(|w| w.roots.first().cloned())
                    .unwrap_or_else(|| ".".to_string());
                let installed = install_profile(&profile, std::path::Path::new(&ws_root), false)?;
                println!("subagent_installed:{id} files:{}", installed.join(","));
            }
        }
    }

    Ok(())
}
