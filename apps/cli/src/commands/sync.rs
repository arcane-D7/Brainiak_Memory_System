//! `sync` command group — S84-002: process dispatch to `brainiak-sync`.
//!
//! Config writes stay host-side (storage is the trust anchor); every
//! operation forwards to the module binary.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(storage: &Storage, base: &std::path::Path, command: SyncCommands) -> Result<()> {
    match command {
        SyncCommands::Setup {
            workspace,
            provider,
            url,
            api_key,
            database,
            conflict_strategy,
        } => {
            // Setup stays host-side: it writes the sync config into storage
            // (trust anchor). The module reads it at push/pull time.
            const SYNC_CFG_KEY: &str = "sync_config";
            let cfg = serde_json::json!({
                "provider": provider,
                "url": url,
                "api_key_ref": api_key,
                "database_name": database,
                "conflict_strategy": conflict_strategy,
            });
            let key = format!("{SYNC_CFG_KEY}_{workspace}");
            storage.put_config(&key, &serde_json::to_string(&cfg)?)?;
            println!(
                "sync_configured:{workspace} provider:{}",
                cfg["provider"].as_str().unwrap_or("?")
            );
        }
        SyncCommands::Push { workspace } => {
            let args = vec!["push".into(), "--workspace".into(), workspace];
            dispatch_to_module("sync", &args)?;
        }
        SyncCommands::Pull { workspace, since } => {
            let mut args = vec!["pull".into(), "--workspace".into(), workspace];
            if let Some(s) = since {
                args.push("--since".into());
                args.push(s);
            }
            dispatch_to_module("sync", &args)?;
        }
        SyncCommands::Status { workspace } => {
            let args = vec!["status".into(), "--workspace".into(), workspace];
            dispatch_to_module("sync", &args)?;
        }
        SyncCommands::Schema { provider } => {
            let args = vec!["schema".into(), "--provider".into(), provider];
            dispatch_to_module("sync", &args)?;
        }
    }
    Ok(())
}
