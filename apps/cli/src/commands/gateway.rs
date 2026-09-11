//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: GatewayCommands,
) -> Result<()> {
    use brainiak_core::RemoteModelProviderConfig;
    use brainiak_gateway::{GatewayState, serve as gateway_serve};

    match command {
        GatewayCommands::Serve {
            addr,
            config,
            profiles,
            policies,
        } => {
            // Load gateway config from YAML if provided
            let gateway_config = if let Some(ref config_path) = config {
                match brainiak_gateway::config::GatewayConfig::from_file(config_path) {
                    Ok(cfg) => {
                        eprintln!("brainiak-gateway: loaded config from {config_path}");
                        eprintln!(
                            "brainiak-gateway: {} providers, {} aliases",
                            cfg.providers.len(),
                            cfg.aliases.len()
                        );
                        cfg
                    }
                    Err(e) => {
                        return Err(anyhow!(
                            "failed to load gateway config from {config_path}: {e}"
                        ));
                    }
                }
            } else {
                eprintln!("brainiak-gateway: no config file provided, using defaults");
                brainiak_gateway::config::GatewayConfig::default()
            };

            // Load policy config if provided (UX-4407)
            if let Some(ref policies_path) = policies {
                match brainiak_gateway::policy::PolicyYamlConfig::from_file(policies_path) {
                    Ok(_policy_cfg) => {
                        eprintln!("brainiak-gateway: loaded policies from {policies_path}");
                    }
                    Err(e) => {
                        eprintln!(
                            "brainiak-gateway: WARNING ΓÇö failed to load policies from {policies_path}: {e}"
                        );
                    }
                }
            }

            // Load profiles if provided
            if let Some(ref _profiles_path) = profiles {
                eprintln!("brainiak-gateway: profiles loading not yet implemented");
            }

            // Build a default provider config (pass-through to first configured provider)
            let provider_config = RemoteModelProviderConfig {
                id: "brainiak-gateway".to_string(),
                kind: brainiak_core::ModelProviderKind::OpenAiCompatible,
                base_url: "http://localhost:7748".to_string(),
                chat_path: "/v1/chat/completions".to_string(),
                embed_path: String::new(),
                models_path: None,
                api_key_secret_ref: None,
                default_model: Some("default".to_string()),
                supports_tool_calls: true,
                supports_streaming: true,
                supports_json_mode: true,
                extra_headers: vec![],
                certificate_pins: vec![],
                verify_tls: true,
                created_at: chrono::Utc::now(),
            };

            // Open storage if configured
            let storage = brainiak_gateway::open_storage(&gateway_config);
            let storage_path = brainiak_gateway::resolve_storage_path(&gateway_config);

            // Print startup banner
            eprintln!("brainiak-gateway: listening on http://{addr}");
            eprintln!(
                "brainiak-gateway: upstream provider = {}",
                provider_config.id
            );
            eprintln!(
                "brainiak-gateway: loaded {} model aliases",
                gateway_config.aliases.len()
            );
            eprintln!(
                "brainiak-gateway: loaded {} providers",
                gateway_config.providers.len()
            );
            if let Some(ref path) = storage_path {
                eprintln!("brainiak-gateway: storage = {}", path.display());
            } else {
                eprintln!("brainiak-gateway: storage = in-memory only");
            }
            if brainiak_gateway::GatewayAuth::from_env().is_some() {
                eprintln!("brainiak-gateway: auth = enabled (BRAINIAK_GATEWAY_TOKEN)");
            } else {
                eprintln!("brainiak-gateway: auth = disabled");
            }

            // Build gateway state
            let state = if let Some(storage) = storage {
                GatewayState::with_storage(provider_config, gateway_config, storage)
            } else {
                GatewayState::with_config(provider_config, gateway_config)
            };
            let shared_state = std::sync::Arc::new(state);

            // Opt-in crash reporting bootstrap: only active when the
            // user enabled telemetry AND an endpoint is configured
            // (env var or future config file). Silent no-op otherwise.
            bootstrap_crash_reporting();

            // Run gateway server and wait for Ctrl+C
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(async {
                tokio::select! {
                    result = gateway_serve(shared_state, &addr) => {
                        if let Err(e) = result {
                            eprintln!("brainiak-gateway: server error: {e}");
                        }
                    }
                    _ = tokio::signal::ctrl_c() => {
                        eprintln!("\nbrainiak-gateway: shutting down (Ctrl+C received)");
                    }
                }
            });
        }
        GatewayCommands::Status => {
            println!("brainiak-gateway: status");
            let home = home_dir().ok_or_else(|| anyhow!("could not determine home directory"))?;
            let brainiak_dir = home.join(".brainiak");
            let db_path = brainiak_dir.join("gateway.db");
            if db_path.exists() {
                println!("  storage: {} (exists)", db_path.display());
            } else {
                println!("  storage: {} (not found)", db_path.display());
            }
            if std::env::var("BRAINIAK_GATEWAY_TOKEN").is_ok() {
                println!("  auth: enabled (BRAINIAK_GATEWAY_TOKEN set)");
            } else {
                println!("  auth: disabled");
            }
            if std::env::var("BRAINIAK_STORAGE_PATH").is_ok() {
                println!("  storage path: overridden by BRAINIAK_STORAGE_PATH");
            }
            println!("  default addr: 127.0.0.1:7748");
            println!("  endpoints:");
            println!("    GET  /health");
            println!("    GET  /v1/models");
            println!("    POST /v1/chat/completions");
            println!("    GET  /dashboard");
            println!("    GET  /metrics/*");
        }
    }

    Ok(())
}
