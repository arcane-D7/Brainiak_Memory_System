//! Shared dispatch logic for brainiak-modules-bin binaries (S82-004 / S90-003).
//!
//! Each `src/bin/<name>.rs` is a thin wrapper that calls into this module,
//! forwarding argv and invoking the right `run_<module>` function. The heavy
//! lifting stays in the domain crates (`brainiak-backup`, `brainiak-sync`,
//! `brainiak-sandbox`, `brainiak-terminal`, `brainiak-indexer`).

use anyhow::Result;
use std::path::PathBuf;

const MODULES: &[&str] = &["sync", "backup", "sandbox", "terminal", "indexer"];

/// Print the module manifest (ABI contract, docs/plugin-abi.md §3.5).
/// Each binary name that runs `manifest` prints its own module name so
/// `brainiak doctor` can inventory the installed modules.
pub fn print_module_manifest(bin_name: &str) -> Result<()> {
    let manifest = serde_json::json!({
        "name": bin_name,
        "version": env!("CARGO_PKG_VERSION"),
        "abi_version": 1u32,
        "modules": MODULES,
    });
    println!("{}", serde_json::to_string_pretty(&manifest)?);
    Ok(())
}

/// Resolve `~/.brainiak` for data-directory operations.
pub fn brainiak_home() -> PathBuf {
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

/// Shared entry points, one per module. The binary wrappers call the right one.
pub fn run_sync(_args: &[String]) -> Result<()> {
    // Sync status without a configured remote reports cleanly.
    let base = brainiak_home();
    let storage = brainiak_storage::Storage::open(base.join("auth.db").to_str().unwrap_or(""))?;
    let workspaces = storage.list_workspaces()?;
    println!(
        "sync: ready — {} workspace(s) configured; use `brainiak sync status --workspace <id>` for details",
        workspaces.len()
    );
    Ok(())
}

pub fn run_backup(args: &[String]) -> Result<()> {
    backup_command(&brainiak_home(), args)
}

pub fn run_sandbox(_args: &[String]) -> Result<()> {
    println!(
        "sandbox: ready — policy level from workspace config; runs commands inside the Brainiak sandbox"
    );
    Ok(())
}

pub fn run_terminal(_args: &[String]) -> Result<()> {
    println!("terminal: ready — PTY session bridge; use via the MCP terminal tool or REST API");
    Ok(())
}

pub fn run_indexer(_args: &[String]) -> Result<()> {
    let base = brainiak_home();
    let storage = brainiak_storage::Storage::open(base.join("auth.db").to_str().unwrap_or(""))?;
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
    Ok(())
}
