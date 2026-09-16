//! brainiak-driver-anthropic (S87-003): first real model driver process.
//!
//! Speaks the S85-003 stdio line-delimited JSON protocol:
//!   → {"op":"health"}             ← {"ok":true,"message":"..."}
//!   → {"op":"list_models"}        ← {"ok":true,"models":[...]}
//!   → {"op":"chat","request":{}}  ← {"ok":true,"response":{...}}
//!
//! The Anthropic adapter logic stays in `brainiak-models::AnthropicClient`;
//! this binary is the process boundary around it. The API key comes from
//! BRAINIAK_ANTHROPIC_API_KEY or the stored provider config passed via
//! BRAiniak_DRIVER_CONFIG (JSON).

use anyhow::{Result, anyhow};
use brainiak_core::RemoteModelProviderConfig;
use brainiak_models::{AnthropicClient, ModelClient};
use clap::{Parser, Subcommand};
use std::io::{BufRead, BufReader, Write};

#[derive(Parser)]
#[command(name = "brainiak-driver-anthropic", version)]
struct DriverCli {
    #[command(subcommand)]
    command: Option<DriverCommands>,
}

#[derive(Subcommand)]
enum DriverCommands {
    /// Print the driver manifest (ABI contract)
    Manifest,
    /// Serve the stdio JSON-RPC protocol
    Driver,
}

fn load_config() -> Result<RemoteModelProviderConfig> {
    if let Ok(raw) = std::env::var("BRAINIAK_DRIVER_CONFIG") {
        return serde_json::from_str(&raw).map_err(|e| anyhow!("driver config: {e}"));
    }
    // Default: Anthropic public endpoint, key from env.
    let key = std::env::var("BRAINIAK_ANTHROPIC_API_KEY").unwrap_or_default();
    Ok(RemoteModelProviderConfig {
        id: "anthropic".into(),
        kind: brainiak_core::ModelProviderKind::OpenAiCompatible,
        base_url: "https://api.anthropic.com".into(),
        chat_path: "/v1/messages".into(),
        embed_path: String::new(),
        models_path: None,
        api_key_secret_ref: if key.is_empty() {
            None
        } else {
            Some("env:BRAINIAK_ANTHROPIC_API_KEY".into())
        },
        default_model: Some("".into()),
        supports_tool_calls: true,
        supports_streaming: true,
        supports_json_mode: false,
        extra_headers: vec![],
        certificate_pins: vec![],
        verify_tls: false,
        created_at: chrono::Utc::now(),
    })
}

fn main() -> Result<()> {
    let cli = DriverCli::parse();
    match cli.command {
        None => {
            println!(
                "usage: brainiak-driver-anthropic manifest | brainiak-driver-anthropic driver"
            );
        }
        Some(DriverCommands::Manifest) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "provider_id": "anthropic",
                    "driver_version": env!("CARGO_PKG_VERSION"),
                    "abi_version": 1u32,
                    "models": [{"id": "claude-opus-4-8", "context_window": 872000, "max_output": 128000}],
                    "capabilities": {"thinking": true, "tools": true, "vision": true},
                }))?
            );
        }
        Some(DriverCommands::Driver) => {
            let config = load_config()?;
            let client = AnthropicClient::new(config)?;
            let rt = tokio::runtime::Runtime::new()?;
            let stdin = std::io::stdin();
            let mut stdout = std::io::stdout();
            for line in BufReader::new(stdin.lock()).lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let req: serde_json::Value = serde_json::from_str(&line)?;
                let reply = match req.get("op").and_then(|v| v.as_str()) {
                    Some("health") => {
                        let h = rt.block_on(client.health_check())?;
                        serde_json::json!({"ok": h.ok, "message": h.message})
                    }
                    Some("list_models") => {
                        let models = rt.block_on(client.list_models())?;
                        serde_json::json!({"ok": true, "models": models})
                    }
                    Some("chat") => {
                        let request: brainiak_models::ChatRequest = serde_json::from_value(
                            req.get("request").cloned().unwrap_or_default(),
                        )?;
                        let response = rt.block_on(client.chat(request))?;
                        serde_json::json!({"ok": true, "response": response})
                    }
                    other => {
                        serde_json::json!({"ok": false, "error": format!("unknown op: {other:?}")})
                    }
                };
                writeln!(stdout, "{}", serde_json::to_string(&reply)?)?;
                stdout.flush()?;
            }
        }
    }
    Ok(())
}
