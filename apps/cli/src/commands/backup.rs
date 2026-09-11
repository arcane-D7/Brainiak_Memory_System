//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: BackupCommands,
) -> Result<()> {
    let backup_dir = base.join("backups");
    fs::create_dir_all(&backup_dir)?;
    let db_path = base.join("auth.db");
    let db_path_str = db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?;
    // Key file lives outside SQLite ΓÇö one 32-byte random key per device.
    let key_path = base.join("secrets").join("backup.key");
    match command {
        BackupCommands::Setup { provider } => {
            let valid = [
                "local", "s3", "r2", "b2", "gcs", "azure", "gdrive", "custom",
            ];
            if !valid.contains(&provider.as_str()) {
                eprintln!(
                    "warning: '{}' is not a known provider. Valid: {}",
                    provider,
                    valid.join(", ")
                );
            }
            storage.put_config("backup_provider", &provider)?;
            println!("backup_provider_set:{}", provider);
        }
        BackupCommands::Test => {
            let provider = storage
                .get_config("backup_provider")?
                .unwrap_or_else(|| "none".to_string());
            if provider == "none" {
                println!("backup_test:not_configured");
                println!("Run: brainiak backup setup --provider <name>");
                return Ok(());
            }
            // Verify the backup key exists and that encrypt/decrypt round-trips cleanly.
            let key = load_or_create_backup_key(&key_path)?;
            let nonce = generate_nonce();
            let probe = b"brainiak-backup-probe";
            let (manifest, encrypted) = create_backup_payload("__probe__", probe, &key, &nonce)?;
            let restored = restore_with_manifest(&manifest, &encrypted, &key)?;
            if restored.as_slice() == probe.as_slice() {
                println!("backup_test:ok provider:{provider} encryption:ok");
            } else {
                println!("backup_test:failed reason:encryption_roundtrip_mismatch");
            }
        }
        BackupCommands::Run { workspace } => {
            // Load or create the device backup key.
            let key = load_or_create_backup_key(&key_path)?;
            let nonce = generate_nonce();
            // Serialize the full memory graph FROM SQLite (episodes + facts + events).
            let memory_graph = brainiak_memory::load_graph_db(db_path_str, &workspace)?;
            let payload = serde_json::to_vec(&memory_graph)?;
            let (manifest, encrypted) = create_backup_payload(&workspace, &payload, &key, &nonce)?;
            let blob = export_encrypted_base64(&encrypted);
            let save = serde_json::to_vec_pretty(
                &serde_json::json!({"manifest": manifest, "payload": blob}),
            )?;
            // Uniquely-named archive preserves backup history.
            fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
            // Latest-pointer so restore works without specifying a backup ID.
            fs::write(backup_dir.join(format!("{}_latest.json", workspace)), &save)?;
            let ep_count = memory_graph.episodes.len();
            let fact_count = memory_graph.facts.len();
            let ev_count = memory_graph.raw_events.len();
            println!(
                "backup_created:{} episodes:{ep_count} facts:{fact_count} events:{ev_count}",
                manifest.id
            );
        }
        BackupCommands::Restore { workspace } => {
            let key = load_or_create_backup_key(&key_path)?;
            let latest = backup_dir.join(format!("{}_latest.json", workspace));
            let legacy = backup_dir.join(format!("{}.json", workspace));
            let src = if latest.exists() { latest } else { legacy };
            let value: serde_json::Value = serde_json::from_slice(&fs::read(src)?)?;
            let manifest: brainiak_backup::BackupManifest = serde_json::from_value(
                value
                    .get("manifest")
                    .cloned()
                    .ok_or_else(|| anyhow!("missing manifest"))?,
            )?;
            let payload_b64 = value
                .get("payload")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing payload"))?;
            let encrypted = import_encrypted_base64(payload_b64)?;
            let raw = restore_with_manifest(&manifest, &encrypted, &key)?;
            // --- Re-insert into SQLite ---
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
            // Also write the flat-file fallback for legacy paths.
            let target = base.join("workspaces").join(&workspace).join("memory.json");
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let _ = fs::write(target, &raw);
            println!("backup_restored episodes:{ep_count} facts:{fact_count} events:{ev_count}");
        }
        BackupCommands::List => {
            let mut entries: Vec<_> = fs::read_dir(&backup_dir)?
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
                let raw = fs::read_to_string(entry.path()).unwrap_or_default();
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
    }

    Ok(())
}
