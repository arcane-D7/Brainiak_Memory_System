//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(storage: &Storage, base: &std::path::Path, command: SyncCommands) -> Result<()> {
    use brainiak_sync::{SyncConfig, create_sync_provider, schema_template};
    let db_path = base.join("auth.db");
    let db_path_str = db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?;
    const SYNC_CFG_KEY: &str = "sync_config";

    match command {
        SyncCommands::Setup {
            workspace,
            provider,
            url,
            api_key,
            database,
            conflict_strategy,
        } => {
            let cfg = SyncConfig {
                provider: provider.clone(),
                url,
                api_key_ref: api_key,
                database_name: database,
                conflict_strategy,
            };
            let key = format!("{SYNC_CFG_KEY}_{workspace}");
            storage.put_config(&key, &serde_json::to_string(&cfg)?)?;
            println!("sync_configured provider:{provider} workspace:{workspace}");
            println!(
                "Run `brainiak sync schema --provider {provider}` to get the SQL to set up your database."
            );
        }
        SyncCommands::Push { workspace } => {
            let key = format!("{SYNC_CFG_KEY}_{workspace}");
            let cfg_str = storage.get_config(&key)?.ok_or_else(|| {
                        anyhow!("sync not configured for workspace '{workspace}'. Run `brainiak sync setup` first.")
                    })?;
            let cfg: SyncConfig = serde_json::from_str(&cfg_str)?;
            let provider = create_sync_provider(&cfg)?;
            // Load local memory as SyncPayload
            let graph = brainiak_memory::load_graph_db(db_path_str, &workspace)?;
            let payload = brainiak_sync::SyncPayload {
                episodes: graph
                    .episodes
                    .iter()
                    .map(|e| serde_json::to_value(e).unwrap_or_default())
                    .collect(),
                facts: graph
                    .facts
                    .iter()
                    .map(|f| serde_json::to_value(f).unwrap_or_default())
                    .collect(),
                events: graph
                    .raw_events
                    .iter()
                    .map(|e| serde_json::to_value(e).unwrap_or_default())
                    .collect(),
                synced_at: chrono::Utc::now().to_rfc3339(),
                schema_version: 1,
            };
            let rt = tokio::runtime::Runtime::new()?;
            let stats = rt.block_on(provider.push(&workspace, &payload))?;
            if let Some(err) = &stats.error {
                eprintln!("sync_push_error: {err}");
            }
            println!(
                "sync_pushed episodes:{} facts:{} events:{}",
                stats.pushed_episodes, stats.pushed_facts, stats.pushed_events
            );
        }
        SyncCommands::Pull { workspace, since } => {
            let key = format!("{SYNC_CFG_KEY}_{workspace}");
            let cfg_str = storage.get_config(&key)?.ok_or_else(|| {
                        anyhow!("sync not configured for workspace '{workspace}'. Run `brainiak sync setup` first.")
                    })?;
            let cfg: SyncConfig = serde_json::from_str(&cfg_str)?;
            let sync_provider = create_sync_provider(&cfg)?;
            let rt = tokio::runtime::Runtime::new()?;
            let payload = rt.block_on(sync_provider.pull(&workspace, since.as_deref()))?;
            // Merge into local SQLite
            let mut ep = 0usize;
            let mut fa = 0usize;
            let mut ev = 0usize;
            for episode in &payload.episodes {
                if let (Some(id), Some(title), Some(summary)) = (
                    episode.get("id").and_then(|v| v.as_str()),
                    episode.get("title").and_then(|v| v.as_str()),
                    episode.get("summary").and_then(|v| v.as_str()),
                ) {
                    let themes: Vec<String> = episode
                        .get("themes")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default();
                    let sensitivity = episode
                        .get("sensitivity")
                        .and_then(|v| v.as_str())
                        .unwrap_or("normal");
                    match storage.save_episode(
                        id,
                        &workspace,
                        title,
                        summary,
                        &serde_json::to_string(&themes)?,
                        sensitivity,
                    ) {
                        Ok(true) => ep += 1,
                        Ok(false) => {
                            eprintln!("warn: episode {id} already exists ΓÇö skipped")
                        }
                        Err(e) => eprintln!("error saving episode {id}: {e}"),
                    }
                }
            }
            for fact in &payload.facts {
                if let (Some(id), Some(f)) = (
                    fact.get("id").and_then(|v| v.as_str()),
                    fact.get("fact").and_then(|v| v.as_str()),
                ) {
                    let themes: Vec<String> = fact
                        .get("themes")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default();
                    let confidence = fact
                        .get("confidence")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5);
                    let sensitivity = fact
                        .get("sensitivity")
                        .and_then(|v| v.as_str())
                        .unwrap_or("normal");
                    match storage.save_fact(
                        id,
                        &workspace,
                        None,
                        f,
                        &serde_json::to_string(&themes)?,
                        "general",
                        None,
                        "[]",
                        confidence,
                        sensitivity,
                    ) {
                        Ok(true) => fa += 1,
                        Ok(false) => eprintln!("warn: fact {id} already exists ΓÇö skipped"),
                        Err(e) => eprintln!("error saving fact {id}: {e}"),
                    }
                }
            }
            for event in &payload.events {
                if let (Some(id), Some(et)) = (
                    event.get("id").and_then(|v| v.as_str()),
                    event.get("event_type").and_then(|v| v.as_str()),
                ) {
                    let source = event
                        .get("source")
                        .and_then(|v| v.as_str())
                        .unwrap_or("brainiak");
                    let payload_val = event.get("payload").cloned().unwrap_or_default();
                    let sensitivity = event
                        .get("sensitivity")
                        .and_then(|v| v.as_str())
                        .unwrap_or("normal");
                    match storage.save_memory_event(
                        id,
                        &workspace,
                        et,
                        source,
                        &payload_val.to_string(),
                        sensitivity,
                    ) {
                        Ok(true) => ev += 1,
                        Ok(false) => eprintln!("warn: event {id} already exists ΓÇö skipped"),
                        Err(e) => eprintln!("error saving event {id}: {e}"),
                    }
                }
            }
            println!("sync_pulled episodes:{ep} facts:{fa} events:{ev}");
        }
        SyncCommands::Status { workspace } => {
            let key = format!("{SYNC_CFG_KEY}_{workspace}");
            match storage.get_config(&key)? {
                None => println!("sync_not_configured workspace:{workspace}"),
                Some(cfg_str) => {
                    let cfg: SyncConfig = serde_json::from_str(&cfg_str)?;
                    let sync_provider = create_sync_provider(&cfg)?;
                    let rt = tokio::runtime::Runtime::new()?;
                    let status = rt.block_on(sync_provider.status(&workspace))?;
                    println!(
                        "sync_status provider:{} reachable:{} workspace:{}",
                        status.provider, status.remote_reachable, status.workspace_id
                    );
                }
            }
        }
        SyncCommands::Schema { provider } => match schema_template(&provider) {
            Some(sql) => println!("{sql}"),
            None => eprintln!(
                "no schema template for '{}'. Valid: supabase, turso, neon, mongo_atlas",
                provider
            ),
        },
    }

    Ok(())
}
