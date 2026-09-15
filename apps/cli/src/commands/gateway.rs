//! `gateway` command group — S84-004: process dispatch to `brainiak-gateway`.
//!
//! The gateway server runs as its own module binary; the CLI forwards argv.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: GatewayCommands,
) -> Result<()> {
    match command {
        GatewayCommands::Serve {
            addr,
            config,
            profiles,
            policies,
        } => {
            let mut args = vec!["serve".into(), "--addr".into(), addr];
            if let Some(c) = config {
                args.push("--config".into());
                args.push(c);
            }
            if let Some(p) = profiles {
                args.push("--profiles".into());
                args.push(p);
            }
            if let Some(p) = policies {
                args.push("--policies".into());
                args.push(p);
            }
            dispatch_to_module("gateway", &args)?;
        }
        GatewayCommands::Status => {
            if resolve_module_binary("gateway").is_some() {
                dispatch_to_module("gateway", &["status".into()])?;
            } else {
                // Fallback: local status check without the binary (config-only).
                let home =
                    home_dir().ok_or_else(|| anyhow!("could not determine home directory"))?;
                let db_path = home.join(".brainiak").join("gateway.db");
                println!("brainiak-gateway: status");
                if db_path.exists() {
                    println!("  storage: {} (exists)", db_path.display());
                } else {
                    println!("  storage: {} (not found)", db_path.display());
                }
                println!(
                    "  auth: {}",
                    if std::env::var("BRAINIAK_GATEWAY_TOKEN").is_ok() {
                        "enabled"
                    } else {
                        "disabled"
                    }
                );
            }
        }
    }
    Ok(())
}
