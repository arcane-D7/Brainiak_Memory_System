//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(storage: &Storage, base: &std::path::Path, command: ModelCommands) -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;

    // Migrate a legacy providers.json to SQLite on first access.
    let providers_path = base.join("providers.json");
    if providers_path.exists() {
        eprintln!("warning: migrating ~/.brainiak/providers.json ΓåÆ SQLite storage");
        if let Ok(raw) = fs::read_to_string(&providers_path)
            && let Ok(legacy_providers) =
                serde_json::from_str::<Vec<RemoteModelProviderConfig>>(&raw)
        {
            for lp in &legacy_providers {
                let _ = storage.save_model_provider(&provider_config_to_stored(lp));
            }
            let migrated = providers_path.with_extension("json.migrated");
            let _ = fs::rename(&providers_path, &migrated);
            eprintln!(
                "warning: migrated {} provider(s); original renamed to {}",
                legacy_providers.len(),
                migrated.display()
            );
        }
    }

    match command {
        ModelCommands::Add {
            id,
            kind,
            base_url,
            api_key_env,
            default_model,
        } => {
            let kind = parse_kind(&kind)?;
            let config = RemoteModelProviderConfig {
                id: id.clone(),
                kind,
                base_url: base_url.clone(),
                chat_path: String::new(),
                embed_path: String::new(),
                models_path: None,
                // Accept a bare env var name (legacy) or a full secret_ref
                // scheme (env:VAR / keychain:NAME) as given.
                api_key_secret_ref: api_key_env.map(|v| {
                    if v.starts_with("env:") || v.starts_with("keychain:") {
                        v
                    } else {
                        format!("env:{v}")
                    }
                }),
                default_model,
                certificate_pins: vec![],
                verify_tls: true,
                supports_tool_calls: true,
                supports_streaming: false,
                supports_json_mode: false,
                extra_headers: vec![],
                created_at: Utc::now(),
            };
            validate_provider_config(&config)?;
            storage.save_model_provider(&provider_config_to_stored(&config))?;
            println!("provider_added:{id}");
        }
        ModelCommands::List => {
            let providers = storage.list_model_providers()?;
            if providers.is_empty() {
                println!("no_providers");
                println!("Add a provider with:");
                println!(
                    "  brainiak model add --id my_provider --kind openai_compatible --base-url <url> [--api-key-env OPENAI_API_KEY]"
                );
                println!("Then list available models: brainiak model models --id my_provider");
            } else {
                for p in &providers {
                    let base_url = &p.base_url;
                    let kind = &p.kind;
                    let default_model = p.default_model.as_deref().unwrap_or("(none)");
                    println!(
                        "{} ({}) -> {}  [default: {}]",
                        p.id, kind, base_url, default_model
                    );
                }
            }
        }
        ModelCommands::Remove { id } => match storage.get_model_provider(&id)? {
            None => println!("provider_not_found:{id}\nRun: brainiak model list"),
            Some(_) => {
                storage.delete_model_provider(&id)?;
                println!("provider_removed:{id}");
            }
        },
        ModelCommands::Test { id } => {
            let stored = storage
                .get_model_provider(&id)?
                .ok_or_else(|| anyhow!("provider '{}' not found.\nRun: brainiak model list", id))?;
            let config = stored_to_provider_config(&stored)
                .ok_or_else(|| anyhow!("provider '{}' config is corrupted in storage", id))?;
            let client = create_client(config)?;
            let health = rt.block_on(client.health_check())?;
            println!("health:{} message:{}", health.ok, health.message);
        }
        ModelCommands::Models { id } => {
            let stored = storage
                .get_model_provider(&id)?
                .ok_or_else(|| anyhow!("provider '{}' not found.\nRun: brainiak model list", id))?;
            let config = stored_to_provider_config(&stored)
                .ok_or_else(|| anyhow!("provider '{}' config is corrupted in storage", id))?;
            let client = create_client(config)?;
            let models = rt.block_on(client.list_models())?;
            for m in models {
                println!("{} ΓÇö {}", m.id, m.display_name);
            }
        }
        ModelCommands::Chat {
            provider,
            model,
            prompt,
            max_tokens,
            stream,
        } => {
            let stored = storage.get_model_provider(&provider)?.ok_or_else(|| {
                anyhow!(
                    "provider '{}' not found.\nRun: brainiak model list",
                    provider
                )
            })?;
            let config = stored_to_provider_config(&stored)
                .ok_or_else(|| anyhow!("provider '{}' config is corrupted in storage", provider))?;
            let default_model = config.default_model.clone().unwrap_or_default();
            let client = create_client(config)?;
            let request = ChatRequest {
                model: model.clone().unwrap_or(default_model),
                messages: vec![ChatMessage {
                    role: "user".to_string(),
                    content: prompt.clone(),
                    tool_call_id: None,
                    tool_calls: None,
                }],
                max_tokens: Some(max_tokens),
                ..Default::default()
            };
            if stream {
                use std::io::Write;
                let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(256);
                let rt2 = tokio::runtime::Runtime::new()?;
                let handle = rt2.spawn(async move { client.stream_chat(request, tx).await });
                while let Some(token) = rt.block_on(rx.recv()) {
                    print!("{token}");
                    std::io::stdout().flush()?;
                }
                println!();
                let _ = rt2.block_on(handle)?;
            } else {
                let response = rt.block_on(client.chat(request))?;
                if let Some(content) = response.content {
                    println!("{content}");
                } else if !response.tool_calls.is_empty() {
                    println!("{}", serde_json::to_string_pretty(&response.tool_calls)?);
                } else {
                    println!("{}", response.raw);
                }
            }
        }
        ModelCommands::Catalog { filter, json } => {
            let catalog = brainiak_models::default_model_catalog();
            let needle = filter.as_deref().unwrap_or("").to_lowercase();
            let entries: Vec<_> = catalog
                .entries
                .into_iter()
                .filter(|entry| {
                    needle.is_empty()
                        || entry.descriptor.id.contains(&needle)
                        || entry
                            .descriptor
                            .capabilities
                            .iter()
                            .any(|c| format!("{c:?}").to_lowercase().contains(&needle))
                        || entry.recipes.iter().any(|r| r.id.contains(&needle))
                })
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "catalog_revision": catalog.catalog_revision,
                        "entries": entries,
                    }))?
                );
                return Ok(());
            }
            println!(
                "Brainiak model catalog ΓÇö revision {}",
                catalog.catalog_revision
            );
            for entry in entries {
                let d = &entry.descriptor;
                println!();
                println!("{}  ({}, {})", d.id, d.display_name, d.publisher);
                println!(
                    "  capabilities: {}",
                    entry
                        .descriptor
                        .capabilities
                        .iter()
                        .map(|c| format!("{c:?}").to_lowercase())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                for recipe in &entry.recipes {
                    println!("  recipe: {}  format: {:?}", recipe.id, recipe.format);
                    println!("    runtime: {}", recipe.runtime.name);
                    for artifact in &recipe.artifacts {
                        if let Some(url) = &artifact.source_url {
                            println!("    download: {url}");
                        }
                        println!(
                            "    artifact: {} ({} MB)",
                            artifact.path,
                            artifact.size_bytes / (1024 * 1024)
                        );
                        if artifact.sha256 != brainiak_models::FIXTURE_SHA256_PUBLIC {
                            println!("    sha256: {}", artifact.sha256);
                        } else {
                            println!("    sha256: record at download time (see setup hint)");
                        }
                    }
                    if let Some(hint) = &recipe.setup_hint {
                        println!("    setup: {hint}");
                    }
                }
            }
        }
    }

    Ok(())
}
