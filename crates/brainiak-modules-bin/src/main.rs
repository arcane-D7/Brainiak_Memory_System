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
    /// Backup: run a backup (S87-001 direct subcommand)
    BackupRun {
        #[arg(long)]
        workspace: String,
    },
    /// Backup: restore (S87-001 direct subcommand)
    BackupRestore {
        #[arg(long)]
        workspace: String,
    },
    /// Backup: list archives (S87-001 direct subcommand)
    BackupList,
    /// Backup: encryption round-trip test (S87-001 direct subcommand)
    BackupTest,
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

/// Load or create the device backup key (moved from the CLI in S84-002).
fn load_or_create_backup_key(key_path: &std::path::Path) -> Result<[u8; 32]> {
    let created = !key_path.exists();
    let key = brainiak_backup::load_or_create_backup_key(key_path)?;
    if created {
        println!("backup_key_generated:{}", key_path.display());
    }
    Ok(key)
}

/// Real backup operations (S87-001). Output shapes preserved from the
/// pre-decoupling CLI implementation (golden-tested at the CLI layer).
fn backup_command(base: &std::path::Path, args: &[String]) -> Result<()> {
    let backup_dir = base.join("backups");
    std::fs::create_dir_all(&backup_dir)?;
    let db_path = base.join("auth.db");
    let db_path_str = db_path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("invalid db path"))?;
    let key_path = base.join("secrets").join("backup.key");
    let op = args.first().map(String::as_str).unwrap_or("list");
    let flag = |name: &str| -> Option<String> {
        args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
    };
    match op {
        "test" => {
            let key = load_or_create_backup_key(&key_path)?;
            let nonce = brainiak_backup::generate_nonce();
            let probe = b"brainiak-backup-probe";
            let (manifest, encrypted) =
                brainiak_backup::create_backup_payload("__probe__", probe, &key, &nonce)?;
            let restored = brainiak_backup::restore_with_manifest(&manifest, &encrypted, &key)?;
            if restored.as_slice() == probe.as_slice() {
                println!("backup_test:ok encryption:ok");
            } else {
                println!("backup_test:failed reason:encryption_roundtrip_mismatch");
            }
        }
        "run" => {
            let workspace = flag("--workspace")
                .ok_or_else(|| anyhow::anyhow!("brainiak-backup run --workspace <id>"))?;
            let key = load_or_create_backup_key(&key_path)?;
            let nonce = brainiak_backup::generate_nonce();
            let memory_graph = brainiak_memory::load_graph_db(db_path_str, &workspace)?;
            let payload = serde_json::to_vec(&memory_graph)?;
            let (manifest, encrypted) =
                brainiak_backup::create_backup_payload(&workspace, &payload, &key, &nonce)?;
            let blob = brainiak_backup::export_encrypted_base64(&encrypted);
            let save = serde_json::to_vec_pretty(
                &serde_json::json!({"manifest": manifest, "payload": blob}),
            )?;
            std::fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
            std::fs::write(backup_dir.join(format!("{}_latest.json", workspace)), &save)?;
            println!(
                "backup_created:{} episodes:{} facts:{} events:{}",
                manifest.id,
                memory_graph.episodes.len(),
                memory_graph.facts.len(),
                memory_graph.raw_events.len()
            );
        }
        "restore" => {
            let workspace = flag("--workspace")
                .ok_or_else(|| anyhow::anyhow!("brainiak-backup restore --workspace <id>"))?;
            let key = load_or_create_backup_key(&key_path)?;
            let latest = backup_dir.join(format!("{}_latest.json", workspace));
            let legacy = backup_dir.join(format!("{}.json", workspace));
            let src = if latest.exists() { latest } else { legacy };
            let value: serde_json::Value = serde_json::from_slice(&std::fs::read(src)?)?;
            let manifest: brainiak_backup::BackupManifest = serde_json::from_value(
                value
                    .get("manifest")
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("missing manifest"))?,
            )?;
            let payload_b64 = value
                .get("payload")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing payload"))?;
            let encrypted = brainiak_backup::import_encrypted_base64(payload_b64)?;
            let raw = brainiak_backup::restore_with_manifest(&manifest, &encrypted, &key)?;
            let graph: brainiak_memory::MemoryGraph =
                serde_json::from_slice(&raw).unwrap_or_default();
            let mut ep_count = 0usize;
            let mut fact_count = 0usize;
            let mut ev_count = 0usize;
            for ep in &graph.episodes {
                if brainiak_memory::create_episode_db(
                    db_path_str,
                    &workspace,
                    &ep.title,
                    &ep.summary,
                    ep.themes.clone(),
                    &ep.sensitivity,
                )
                .is_ok()
                {
                    ep_count += 1;
                }
            }
            for fact in &graph.facts {
                if brainiak_memory::add_fact_db(
                    db_path_str,
                    &workspace,
                    None,
                    &fact.fact,
                    fact.themes.clone(),
                    &fact.category,
                    fact.language.as_deref(),
                    fact.tags.clone(),
                    fact.confidence as f64,
                    &fact.sensitivity,
                    None,
                    None,
                )
                .is_ok()
                {
                    fact_count += 1;
                }
            }
            for ev in &graph.raw_events {
                if brainiak_memory::record_event_db(
                    db_path_str,
                    &workspace,
                    None,
                    &ev.event_type,
                    &ev.source,
                    ev.payload.clone(),
                    &ev.sensitivity,
                )
                .is_ok()
                {
                    ev_count += 1;
                }
            }
            let target = base.join("workspaces").join(&workspace).join("memory.json");
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let _ = std::fs::write(target, &raw);
            println!("backup_restored episodes:{ep_count} facts:{fact_count} events:{ev_count}");
        }
        "list" => {
            let mut entries: Vec<_> = std::fs::read_dir(&backup_dir)?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .collect();
            entries.sort_by_key(|e| e.file_name());
            if entries.is_empty() {
                println!("no_backups");
                return Ok(());
            }
            println!(
                "{:<36}  {:<20}  {:>8}  workspace",
                "id", "created_at", "size"
            );
            println!("{}", "-".repeat(80));
            for entry in entries {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let raw = std::fs::read_to_string(entry.path()).unwrap_or_default();
                let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                let bid = v
                    .pointer("/manifest/id")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?");
                let ws = v
                    .pointer("/manifest/workspace_id")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?");
                let ts = v
                    .pointer("/manifest/created_at")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?");
                println!(
                    "{:<36}  {:<20}  {:>6}KB  {}",
                    bid,
                    &ts[..ts.len().min(19)],
                    size / 1024,
                    ws
                );
            }
        }
        other => anyhow::bail!("unknown brainiak-backup op '{other}' (run|restore|list|test)"),
    }
    Ok(())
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
        // S87-001 direct backup subcommands (the CLI dispatches here).
        Some(Commands::BackupRun { workspace }) => {
            backup_command(
                &brainiak_home(),
                &["run".into(), "--workspace".into(), workspace],
            )?;
        }
        Some(Commands::BackupRestore { workspace }) => {
            backup_command(
                &brainiak_home(),
                &["restore".into(), "--workspace".into(), workspace],
            )?;
        }
        Some(Commands::BackupList) => {
            backup_command(&brainiak_home(), &["list".into()])?;
        }
        Some(Commands::BackupTest) => {
            backup_command(&brainiak_home(), &["test".into()])?;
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
                    // S87-001: real backup operations. The CLI forwards argv:
                    //   brainiak-backup run --workspace <id>
                    //   brainiak-backup restore --workspace <id>
                    //   brainiak-backup list
                    //   brainiak-backup test
                    backup_command(&base, &args)?;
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
