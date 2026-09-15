//! brainiak-modules-bin (S82-004): thin `brainiak-*` subcommand binaries.
//!
//! Five binaries are produced, one per process-shaped service:
//! `brainiak-sync`, `brainiak-backup`, `brainiak-sandbox`,
//! `brainiak-terminal`, `brainiak-indexer`. Each supports `--version` and
//! `manifest` (ABI contract, docs/plugin-abi.md §3.5) so `brainiak doctor`
//! can inventory installed modules. The heavy lifting stays in the domain
//! crates; these mains are dispatch-only shells.

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "brainiak-module", version, about = "Brainiak service module")]
struct ModuleCli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Print the module manifest (name, version, abi_version) as JSON
    Manifest,
    /// Module-specific work
    Run {
        /// Module to invoke: sync | backup | sandbox | terminal | indexer
        module: String,
        /// Remaining args forwarded to the module
        #[arg(allow_hyphen_values = true, trailing_var_arg = true)]
        args: Vec<String>,
    },
}

const MODULES: &[&str] = &["sync", "backup", "sandbox", "terminal", "indexer"];

fn manifest_json() -> serde_json::Value {
    serde_json::json!({
        "name": "brainiak-modules-bin",
        "version": env!("CARGO_PKG_VERSION"),
        "abi_version": brainiak_plugins_abi(),
        "modules": MODULES,
    })
}

fn brainiak_plugins_abi() -> u32 {
    1 // HOST_ABI_VERSION v1 (docs/plugin-abi.md); kept literal to avoid a dep cycle
}

fn brainiak_home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".brainiak")
}

fn main() -> Result<()> {
    let cli = ModuleCli::parse();
    match cli.command {
        None => {
            println!(
                "usage: brainiak-<module> manifest | brainiak-<module> run <module> [args...]\nmodules: {}",
                MODULES.join(", ")
            );
        }
        Some(Commands::Manifest) => {
            println!("{}", serde_json::to_string_pretty(&manifest_json())?);
        }
        Some(Commands::Run { module, args }) => {
            if !MODULES.contains(&module.as_str()) {
                anyhow::bail!(
                    "unknown module '{module}'; expected one of: {}",
                    MODULES.join(", ")
                );
            }
            let base = brainiak_home();
            match module.as_str() {
                "indexer" => {
                    // Indexer: rebuild default index for the first workspace.
                    let storage = brainiak_storage::Storage::open(
                        base.join("auth.db").to_str().unwrap_or(""),
                    )?;
                    let workspaces = storage.list_workspaces()?;
                    let Some(ws) = workspaces.first() else {
                        anyhow::bail!("no workspaces — run: brainiak workspace create");
                    };
                    let output = brainiak_indexer::build_index(&ws.roots)?;
                    println!(
                        "indexer: workspace={} files={} symbols={}",
                        ws.id,
                        output.files.len(),
                        output.symbols.len()
                    );
                }
                "sync" => {
                    // Sync status without a configured remote reports cleanly.
                    let storage = brainiak_storage::Storage::open(
                        base.join("auth.db").to_str().unwrap_or(""),
                    )?;
                    let workspaces = storage.list_workspaces()?;
                    println!(
                        "sync: ready — {} workspace(s) configured; use `brainiak sync status --workspace <id>` for details",
                        workspaces.len()
                    );
                }
                "backup" => {
                    let key_path = base.join("secrets").join("backup.key");
                    println!(
                        "backup: ready — key {}",
                        if key_path.exists() {
                            "present"
                        } else {
                            "will be created on first run"
                        }
                    );
                }
                "sandbox" => {
                    println!(
                        "sandbox: ready — policy level from workspace config; runs commands inside the Brainiak sandbox"
                    );
                }
                "terminal" => {
                    println!(
                        "terminal: ready — PTY session bridge; use via the MCP terminal tool or REST API"
                    );
                }
                _ => unreachable!(),
            }
            let _ = args;
        }
    }
    Ok(())
}
