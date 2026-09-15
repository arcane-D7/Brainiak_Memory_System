//! `backup` command group — S84-002: process dispatch to `brainiak-backup`.
//!
//! The CLI no longer links `brainiak_backup`/`brainiak_memory`: every
//! operation forwards argv to the module binary (S82-004), preserving
//! output shapes. Host-resident bits (config writes) stay here.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: BackupCommands,
) -> Result<()> {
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
            dispatch_to_module("backup", &["test".into()])?;
        }
        BackupCommands::Run { workspace } => {
            dispatch_to_module("backup", &["run".into(), "--workspace".into(), workspace])?;
        }
        BackupCommands::Restore { workspace } => {
            dispatch_to_module(
                "backup",
                &["restore".into(), "--workspace".into(), workspace],
            )?;
        }
        BackupCommands::List => {
            dispatch_to_module("backup", &["list".into()])?;
        }
    }
    Ok(())
}
