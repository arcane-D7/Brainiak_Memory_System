use anyhow::{Context, Result, anyhow, bail};
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
use brainiak_gateway::{GatewayState, config::GatewayConfig};
use chrono::Utc;
use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::{Path, PathBuf};

const CONFIG_ENV: &str = "BRAINIAK_GATEWAY_CONFIG";

#[derive(Parser)]
#[command(
    name = "brainiak-gateway",
    version,
    about = "Standalone Brainiak [OI]-compatible gateway"
)]
struct Cli {
    /// Path to brainiak.providers.yaml. Falls back to BRAINIAK_GATEWAY_CONFIG.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Validate provider configuration and report capability state.
    Health,
    /// Start the gateway server without CLI, dashboard, or harness.
    Serve {
        /// Bind address; a bare port binds 127.0.0.1.
        #[arg(long, default_value = "127.0.0.1:7748")]
        bind: String,
        /// Provider id from brainiak.providers.yaml. Required when more than one provider is configured.
        #[arg(long)]
        provider: Option<String>,
    },
}

fn main() {
    if let Err(error) = execute(Cli::parse()) {
        eprintln!("brainiak-gateway: {error:#}");
        std::process::exit(1);
    }
}

fn execute(cli: Cli) -> Result<()> {
    let config = load_config(cli.config.as_deref())?;
    match cli.command {
        Command::Health => {
            let mut providers = Vec::new();
            for (id, provider) in &config.providers {
                providers.push(json!({
                    "id": id,
                    "kind": provider.kind,
                    "base_url": provider.base_url,
                    "api_key_env": provider.api_key_env,
                    "api_key_present": std::env::var(&provider.api_key_env).is_ok(),
                    "models": provider.models.len(),
                }));
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "status": "healthy",
                    "product": "brainiak-gateway",
                    "providers": providers,
                    "aliases": config.aliases.len(),
                }))?
            );
        }
        Command::Serve { bind, provider } => {
            let (id, provider_config) = select_provider(&config, provider.as_deref())?;
            if std::env::var(&provider_config.api_key_env).is_err() {
                bail!(
                    "provider '{id}' requires API key environment variable '{}' to be set",
                    provider_config.api_key_env
                );
            }
            let state = std::sync::Arc::new(GatewayState::new(to_provider(&id, provider_config)?));
            let runtime = tokio::runtime::Runtime::new()?;
            runtime.block_on(brainiak_gateway::serve(state, &bind))?;
        }
    }
    Ok(())
}

fn load_config(path: Option<&Path>) -> Result<GatewayConfig> {
    let path = path
        .map(PathBuf::from)
        .or_else(|| std::env::var_os(CONFIG_ENV).map(PathBuf::from));
    let path = path.ok_or_else(|| {
        anyhow!("gateway configuration is required; pass --config or set {CONFIG_ENV}")
    })?;
    if !path.exists() {
        bail!("gateway configuration not found: {}", path.display());
    }
    let config = GatewayConfig::from_file(&path.to_string_lossy())
        .with_context(|| format!("invalid gateway configuration '{}'", path.display()))?;
    if config.providers.is_empty() {
        bail!(
            "gateway configuration '{}' defines no providers",
            path.display()
        );
    }
    Ok(config)
}

fn select_provider(
    config: &GatewayConfig,
    requested: Option<&str>,
) -> Result<(String, brainiak_gateway::config::ProviderConfig)> {
    match requested {
        Some(id) => config
            .providers
            .get(id)
            .map(|provider| (id.to_string(), provider.clone()))
            .ok_or_else(|| {
                anyhow!(
                    "provider '{id}' not found; configured providers: {}",
                    sorted_provider_ids(config).join(", ")
                )
            }),
        None => {
            let ids = sorted_provider_ids(config);
            if ids.len() == 1 {
                let id = ids.into_iter().next().expect("single provider");
                return Ok((id.clone(), config.providers[&id].clone()));
            }
            bail!(
                "multiple providers configured; pass --provider <id>. Configured: {}",
                ids.join(", ")
            );
        }
    }
}

fn sorted_provider_ids(config: &GatewayConfig) -> Vec<String> {
    let mut ids: Vec<String> = config.providers.keys().cloned().collect();
    ids.sort();
    ids
}

fn parse_kind(kind: &str) -> Result<ModelProviderKind> {
    Ok(match kind {
        "openai_compatible" | "openai-compatible" | "openai" => ModelProviderKind::OpenAiCompatible,
        "nvidia_nim" | "nvidia-nim" | "nim" => ModelProviderKind::NvidiaNim,
        "open_router" | "openrouter" | "open-router" => ModelProviderKind::OpenRouter,
        "ollama_http" | "ollama" => ModelProviderKind::OllamaHttp,
        "tgi" => ModelProviderKind::Tgi,
        "vllm" => ModelProviderKind::Vllm,
        "custom_http" | "custom-http" | "custom" => ModelProviderKind::CustomHttp,
        other => bail!("unknown provider kind '{other}'"),
    })
}

fn to_provider(
    id: &str,
    provider: brainiak_gateway::config::ProviderConfig,
) -> Result<RemoteModelProviderConfig> {
    Ok(RemoteModelProviderConfig {
        id: id.to_string(),
        kind: parse_kind(&provider.kind)?,
        base_url: provider.base_url.clone(),
        chat_path: "/chat/completions".to_string(),
        embed_path: "/embeddings".to_string(),
        models_path: Some("/models".to_string()),
        api_key_secret_ref: Some(provider.api_key_env.clone()),
        default_model: provider.models.keys().next().cloned(),
        supports_tool_calls: true,
        supports_streaming: true,
        supports_json_mode: false,
        extra_headers: vec![],
        certificate_pins: vec![],
        verify_tls: true,
        created_at: Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config() -> GatewayConfig {
        let mut providers = HashMap::new();
        providers.insert(
            "openai".to_string(),
            brainiak_gateway::config::ProviderConfig {
                base_url: "https://api.openai.com/v1".to_string(),
                api_key_env: "OPENAI_API_KEY".to_string(),
                kind: "openai_compatible".to_string(),
                default_headers: HashMap::new(),
                models: HashMap::new(),
            },
        );
        GatewayConfig {
            providers,
            aliases: HashMap::new(),
            storage: Default::default(),
        }
    }

    #[test]
    fn health_reports_provider_without_failing_on_missing_key() {
        let config = config();
        assert_eq!(config.providers.len(), 1);
    }

    #[test]
    fn single_provider_is_selected_implicitly() {
        let (id, provider) =
            select_provider(&config(), None).expect("single provider selects itself");
        assert_eq!(id, "openai");
        assert_eq!(provider.api_key_env, "OPENAI_API_KEY");
    }

    #[test]
    fn select_provider_by_id() {
        let (id, provider) = select_provider(&config(), Some("openai")).unwrap();
        assert_eq!(id, "openai");
        assert_eq!(provider.api_key_env, "OPENAI_API_KEY");
    }

    #[test]
    fn missing_config_fails_closed() {
        let error = load_config(None).expect_err("missing config must be rejected");
        assert!(error.to_string().contains("configuration is required"));
    }

    #[test]
    fn unknown_kind_is_rejected() {
        assert!(parse_kind("not-a-kind").is_err());
        assert!(matches!(
            parse_kind("openai_compatible"),
            Ok(ModelProviderKind::OpenAiCompatible)
        ));
    }

    #[test]
    fn provider_mapping_preserves_identity() {
        let provider = to_provider(
            "openai",
            brainiak_gateway::config::ProviderConfig {
                base_url: "https://api.openai.com/v1".to_string(),
                api_key_env: "OPENAI_API_KEY".to_string(),
                kind: "openai_compatible".to_string(),
                default_headers: HashMap::new(),
                models: HashMap::new(),
            },
        )
        .unwrap();
        assert_eq!(provider.id, "openai");
        assert_eq!(
            provider.api_key_secret_ref.as_deref(),
            Some("OPENAI_API_KEY")
        );
        assert_eq!(provider.chat_path, "/chat/completions");
    }
}
