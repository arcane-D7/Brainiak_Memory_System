//! `model` command group — S90-003 host-api dispatch.
//!
//! All subcommands forward to the local REST API (`brainiak-api`) instead of
//! linking `brainiak-models` in-process. The CLI becomes a pure HTTP consumer;
//! provider config validation, catalog lookup, chat and health checks are
//! served by the host.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

/// Resolve the local API base URL and bearer token for host-api dispatch.
/// Mirrors the server-side default in `main.rs` (127.0.0.1:7747) and honours
/// `BRAINIAK_API_URL` / `BRAINIAK_API_KEY` overrides.
fn host_api_client(storage: &Storage, base: &std::path::Path) -> Result<(String, reqwest::Client)> {
    let bind = std::env::var("BRAINIAK_API_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:7747".to_string())
        .trim_end_matches('/')
        .to_string();
    let api_key = brainiak_api::load_or_create_api_key(storage, base)?;
    let mut headers = reqwest::header::HeaderMap::new();
    if let Ok(value) = reqwest::header::HeaderValue::from_str(&format!("Bearer {api_key}")) {
        headers.insert(reqwest::header::AUTHORIZATION, value);
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .default_headers(headers)
        .build()?;
    Ok((bind, client))
}

pub(crate) fn run(storage: &Storage, base: &std::path::Path, command: ModelCommands) -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let (api_base, http) = host_api_client(storage, base)?;

    // Migrate a legacy providers.json to SQLite on first access. This stays
    // client-side because it's a one-shot filesystem migration that predates
    // the host-api boundary; after migration the host owns the data.
    let providers_path = base.join("providers.json");
    if providers_path.exists() {
        eprintln!("warning: migrating ~/.brainiak/providers.json → SQLite storage");
        if let Ok(raw) = fs::read_to_string(&providers_path)
            && let Ok(legacy_providers) = serde_json::from_str::<Vec<serde_json::Value>>(&raw)
        {
            for lp in &legacy_providers {
                let url = format!("{}/api/v1/providers", api_base);
                let _ = rt.block_on(http.post(&url).json(lp).send());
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
            let secret_ref = api_key_env.map(|v| {
                if v.starts_with("env:") || v.starts_with("keychain:") {
                    v
                } else {
                    format!("env:{v}")
                }
            });
            let payload = serde_json::json!({
                "id": id,
                "kind": kind,
                "base_url": base_url,
                "chat_path": "",
                "embed_path": "",
                "models_path": null,
                "api_key_secret_ref": secret_ref,
                "default_model": default_model,
                "certificate_pins": [],
                "verify_tls": true,
                "supports_tool_calls": true,
                "supports_streaming": false,
                "supports_json_mode": false,
                "extra_headers": [],
                "created_at": chrono::Utc::now().to_rfc3339(),
            });
            let url = format!("{}/api/v1/providers", api_base);
            let resp = rt.block_on(http.post(&url).json(&payload).send())?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = rt.block_on(resp.text()).unwrap_or_default();
                anyhow::bail!("provider add failed ({}): {}", status, body);
            }
            println!("provider_added:{id}");
        }
        ModelCommands::List => {
            let url = format!("{}/api/v1/providers", api_base);
            let resp = rt.block_on(http.get(&url).send())?;
            let providers: Vec<serde_json::Value> = rt.block_on(resp.json())?;
            if providers.is_empty() {
                println!("no_providers");
                println!("Add a provider with:");
                println!(
                    "  brainiak model add --id my_provider --kind openai_compatible --base-url <url> [--api-key-env OPENAI_API_KEY]"
                );
                println!("Then list available models: brainiak model models --id my_provider");
            } else {
                for p in &providers {
                    let id = p["id"].as_str().unwrap_or("?");
                    let kind = p["kind"].as_str().unwrap_or("?");
                    let base_url = p["base_url"].as_str().unwrap_or("?");
                    let default_model = p["default_model"].as_str().unwrap_or("(none)");
                    println!(
                        "{} ({}) -> {}  [default: {}]",
                        id, kind, base_url, default_model
                    );
                }
            }
        }
        ModelCommands::Remove { id } => {
            let url = format!("{}/api/v1/providers/{}", api_base, id);
            let resp = rt.block_on(http.delete(&url).send())?;
            if resp.status().is_success() {
                println!("provider_removed:{id}");
            } else {
                println!("provider_not_found:{id}\nRun: brainiak model list");
            }
        }
        ModelCommands::Test { id } => {
            let url = format!("{}/api/v1/providers/{}/test", api_base, id);
            let resp = rt.block_on(http.post(&url).send())?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = rt.block_on(resp.text()).unwrap_or_default();
                anyhow::bail!("provider '{}' test failed ({}): {}", id, status, body);
            }
            let body: serde_json::Value = rt.block_on(resp.json())?;
            let ok = body["ok"].as_bool().unwrap_or(false);
            let message = body["message"].as_str().unwrap_or("");
            println!("health:{} message:{}", ok, message);
        }
        ModelCommands::Models { id } => {
            let url = format!("{}/api/v1/providers/{}/models", api_base, id);
            let resp = rt.block_on(http.get(&url).send())?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = rt.block_on(resp.text()).unwrap_or_default();
                anyhow::bail!("provider '{}' models failed ({}): {}", id, status, body);
            }
            let body: serde_json::Value = rt.block_on(resp.json())?;
            let models = body["models"].as_array().cloned().unwrap_or_default();
            for m in models {
                let mid = m["id"].as_str().unwrap_or("?");
                let name = m["display_name"].as_str().unwrap_or(mid);
                println!("{} — {}", mid, name);
            }
        }
        ModelCommands::Chat {
            provider,
            model,
            prompt,
            max_tokens,
            stream,
        } => {
            let resolved_model = match model {
                Some(m) => m,
                None => {
                    let url = format!("{}/api/v1/providers/{}", api_base, provider);
                    let resp = rt.block_on(http.get(&url).send())?;
                    let prov: serde_json::Value = rt.block_on(resp.json())?;
                    prov["default_model"]
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_default()
                }
            };
            let payload = serde_json::json!({
                "model": resolved_model,
                "messages": [{ "role": "user", "content": prompt }],
                "max_tokens": max_tokens,
                "stream": stream,
            });
            let url = format!("{}/api/v1/providers/{}/chat", api_base, provider);
            let resp = rt.block_on(http.post(&url).json(&payload).send())?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = rt.block_on(resp.text()).unwrap_or_default();
                anyhow::bail!("chat failed ({}): {}", status, body);
            }
            let body: serde_json::Value = rt.block_on(resp.json())?;
            if let Some(content) = body["content"].as_str() {
                println!("{}", content);
            } else if let Some(tool_calls) = body["tool_calls"].as_array() {
                if !tool_calls.is_empty() {
                    println!("{}", serde_json::to_string_pretty(tool_calls)?);
                }
            } else if let Some(raw) = body.get("raw") {
                println!("{}", raw);
            }
        }
        ModelCommands::Catalog { filter, json } => {
            let url = format!("{}/api/v1/models/catalog", api_base);
            let resp = rt.block_on(http.get(&url).send())?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = rt.block_on(resp.text()).unwrap_or_default();
                anyhow::bail!("catalog fetch failed ({}): {}", status, body);
            }
            let catalog: serde_json::Value = rt.block_on(resp.json())?;
            let revision = catalog["catalog_revision"]
                .as_str()
                .unwrap_or("unknown")
                .to_string();
            let entries = catalog["entries"].as_array().cloned().unwrap_or_default();
            let needle = filter.as_deref().unwrap_or("").to_lowercase();
            let filtered: Vec<_> = entries
                .into_iter()
                .filter(|entry| {
                    if needle.is_empty() {
                        return true;
                    }
                    let descriptor = &entry["descriptor"];
                    let id_match = descriptor["id"]
                        .as_str()
                        .map(|s| s.to_lowercase().contains(&needle))
                        .unwrap_or(false);
                    let cap_match = descriptor["capabilities"]
                        .as_array()
                        .map(|caps| {
                            caps.iter().any(|c| {
                                c.as_str()
                                    .map(|s| s.to_lowercase().contains(&needle))
                                    .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false);
                    let recipe_match = entry["recipes"]
                        .as_array()
                        .map(|rs| {
                            rs.iter().any(|r| {
                                r["id"]
                                    .as_str()
                                    .map(|s| s.contains(&needle))
                                    .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false);
                    id_match || cap_match || recipe_match
                })
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "catalog_revision": revision,
                        "entries": filtered,
                    }))?
                );
                return Ok(());
            }
            println!("Brainiak model catalog — revision {}", revision);
            for entry in filtered {
                let d = &entry["descriptor"];
                let id = d["id"].as_str().unwrap_or("?");
                let display = d["display_name"].as_str().unwrap_or(id);
                let publisher = d["publisher"].as_str().unwrap_or("?");
                println!();
                println!("{}  ({}, {})", id, display, publisher);
                if let Some(caps) = d["capabilities"].as_array() {
                    let rendered: Vec<String> = caps
                        .iter()
                        .filter_map(|c| c.as_str().map(|s| s.to_lowercase()))
                        .collect();
                    println!("  capabilities: {}", rendered.join(", "));
                }
                if let Some(recipes) = entry["recipes"].as_array() {
                    for recipe in recipes {
                        let rid = recipe["id"].as_str().unwrap_or("?");
                        let fmt = recipe["format"].as_str().unwrap_or("?");
                        let runtime = recipe["runtime"]["name"].as_str().unwrap_or("?");
                        println!("  recipe: {}  format: {:?}", rid, fmt);
                        println!("    runtime: {}", runtime);
                        if let Some(artifacts) = recipe["artifacts"].as_array() {
                            for artifact in artifacts {
                                if let Some(url) = artifact["source_url"].as_str() {
                                    println!("    download: {url}");
                                }
                                let path = artifact["path"].as_str().unwrap_or("?");
                                let size_bytes = artifact["size_bytes"].as_u64().unwrap_or(0);
                                println!(
                                    "    artifact: {} ({} MB)",
                                    path,
                                    size_bytes / (1024 * 1024)
                                );
                                if let Some(sha) = artifact["sha256"].as_str() {
                                    if sha
                                        == "0000000000000000000000000000000000000000000000000000000000000000"
                                    {
                                        println!(
                                            "    sha256: record at download time (see setup hint)"
                                        );
                                    } else {
                                        println!("    sha256: {}", sha);
                                    }
                                }
                            }
                        }
                        if let Some(hint) = recipe["setup_hint"].as_str() {
                            println!("    setup: {hint}");
                        }
                    }
                }
            }
        }
    }

    Ok(())
}
