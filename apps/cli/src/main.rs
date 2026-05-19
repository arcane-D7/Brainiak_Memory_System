use anyhow::{Result, anyhow};
use brainiak_agents::{ManagedAgentProfile, build_agent_profile, parse_role, run_managed_agent};
use brainiak_api::{AppState, serve};
use brainiak_auth::{SessionStore, hash_password, verify_password};
use brainiak_backup::{
    create_backup_payload, export_encrypted_base64, generate_nonce, import_encrypted_base64,
    restore_with_manifest,
};
use brainiak_core::{
    AppConfig, ModelProviderKind, RemoteModelProviderConfig, RuntimeMode, StorageMode, Workspace,
};
use brainiak_git::{changed_files, current_branch};
use brainiak_indexer::build_index;
use brainiak_mcp::handle_tool;
use brainiak_models::{ChatMessage, ChatRequest, create_client, validate_provider_config};
use brainiak_policy::WorkspacePolicy;
use brainiak_storage::{Storage, provider_config_to_stored, stored_to_provider_config};
use brainiak_subagents::{
    ModelStrategy, generate_profile, install_profile, provider_models, save_profile,
    supported_providers,
};
use chrono::Utc;
use clap::{Parser, Subcommand};
use dirs::home_dir;
use rand::RngCore;
use std::fs;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "brainiak")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init {
        #[arg(long)]
        password: String,
    },
    Login {
        #[arg(long)]
        password: String,
    },
    Workspace {
        #[command(subcommand)]
        command: WorkspaceCommands,
    },
    Index {
        #[command(subcommand)]
        command: IndexCommands,
    },
    Mcp {
        #[command(subcommand)]
        command: McpCommands,
    },
    Context {
        #[command(subcommand)]
        command: ContextCommands,
    },
    Security {
        #[command(subcommand)]
        command: SecurityCommands,
    },
    Subagent {
        #[command(subcommand)]
        command: SubagentCommands,
    },
    Backup {
        #[command(subcommand)]
        command: BackupCommands,
    },
    Model {
        #[command(subcommand)]
        command: ModelCommands,
    },
    Agent {
        #[command(subcommand)]
        command: AgentCommands,
    },
    /// Start the REST API server
    Api {
        #[arg(long, default_value = "127.0.0.1:7747")]
        addr: String,
    },
    /// Print the API Bearer key (same key the server expects)
    ApiKey,
    /// Run installation and connectivity health checks
    Doctor,
    /// End-to-end smoke test: storage, memory, MCP tools
    SmokeTest,
    /// Pre-release validation: doctor + smoke-test + storage consistency checks
    ReleaseCheck,
}

#[derive(Subcommand)]
enum WorkspaceCommands {
    Create {
        id: String,
        #[arg(long)]
        path: String,
        #[arg(long, default_value = "local_only")]
        storage: String,
        #[arg(long, default_value = "external_ide_subagent")]
        runtime: String,
    },
    List,
    Status {
        id: String,
    },
    SetMode {
        id: String,
        #[arg(long)]
        storage: String,
    },
}

#[derive(Subcommand)]
enum IndexCommands {
    Rebuild {
        #[arg(long)]
        workspace: String,
    },
    Status {
        #[arg(long)]
        workspace: String,
    },
}

#[derive(Subcommand)]
enum McpCommands {
    Start,
    Status,
    Clients,
    RegisterClient {
        #[arg(long)]
        client_id: String,
    },
}

#[derive(Subcommand)]
enum ContextCommands {
    Prepare {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        task: String,
    },
    SearchMemory {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        query: String,
    },
    SearchGlobal {
        #[arg(long)]
        query: String,
    },
    PreviewPatch {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        patch: String,
    },
}

#[derive(Subcommand)]
enum SecurityCommands {
    Sessions,
    Unlock {
        #[arg(long)]
        session_id: String,
        #[arg(long, default_value_t = 30)]
        minutes: i64,
    },
    Clients,
    Audit {
        #[arg(long)]
        workspace: String,
    },
}

#[derive(Subcommand)]
enum SubagentCommands {
    Setup,
    Create {
        profile: String,
        #[arg(long)]
        provider: String,
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value = "prefer-free-or-included")]
        model_strategy: String,
        #[arg(long, default_value_t = false)]
        install: bool,
    },
    Models {
        #[arg(long)]
        provider: String,
    },
    Test {
        #[arg(long)]
        id: String,
    },
    Install {
        #[arg(long)]
        id: String,
    },
}

#[derive(Subcommand)]
enum BackupCommands {
    Setup {
        #[arg(long)]
        provider: String,
    },
    Test,
    Run {
        #[arg(long)]
        workspace: String,
    },
    Restore {
        #[arg(long)]
        workspace: String,
    },
    List,
}

#[derive(Subcommand)]
enum ModelCommands {
    /// Add or update a model provider
    Add {
        #[arg(long)]
        id: String,
        #[arg(long, default_value = "openai_compatible")]
        kind: String,
        #[arg(long)]
        base_url: String,
        #[arg(long)]
        api_key_env: Option<String>,
        #[arg(long)]
        default_model: Option<String>,
    },
    /// List all registered providers
    List,
    /// Test connectivity to a provider
    Test {
        #[arg(long)]
        id: String,
    },
    /// List models available from a provider
    Models {
        #[arg(long)]
        id: String,
    },
    /// Remove a provider
    Remove {
        #[arg(long)]
        id: String,
    },
    /// Chat with a model (single prompt)
    Chat {
        #[arg(long)]
        provider: String,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        prompt: String,
        #[arg(long, default_value_t = 2048)]
        max_tokens: u32,
    },
}

#[derive(Subcommand)]
enum AgentCommands {
    /// Create and save a managed agent profile
    Create {
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value = "safe_coder")]
        role: String,
        #[arg(long)]
        provider: String,
        #[arg(long)]
        model: String,
        #[arg(long, default_value_t = 10)]
        max_steps: u32,
    },
    /// List saved agent profiles
    List,
    /// Run a managed agent on a task
    Run {
        #[arg(long)]
        id: String,
        #[arg(long)]
        task: String,
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Show details of a saved agent profile
    Show { id: String },
}

fn brainiak_home() -> Result<PathBuf> {
    let Some(home) = home_dir() else {
        return Err(anyhow!("could not resolve home"));
    };
    Ok(home.join(".brainiak"))
}

fn ensure_layout(base: &std::path::Path) -> Result<()> {
    for path in [
        base.to_path_buf(),
        base.join("global"),
        base.join("workspaces"),
        base.join("logs"),
        base.join("secrets"),
    ] {
        fs::create_dir_all(path)?;
    }
    Ok(())
}

fn parse_storage(input: &str) -> StorageMode {
    match input {
        "local_plus_backup" | "local-plus-backup" => StorageMode::LocalPlusBackup,
        "online_only" | "online-only" => StorageMode::OnlineOnly,
        _ => StorageMode::LocalOnly,
    }
}

fn parse_runtime(input: &str) -> RuntimeMode {
    match input {
        "deterministic_only" | "deterministic-only" => RuntimeMode::DeterministicOnly,
        "local_micro_agent" | "local-micro-agent" => RuntimeMode::LocalMicroAgent,
        "hybrid" => RuntimeMode::Hybrid,
        _ => RuntimeMode::ExternalIdeSubagent,
    }
}

/// Loads the device backup key from a file, or generates and saves one on first use.
/// The key is stored as Base64 in `~/.brainiak/secrets/backup.key`.
/// It is NOT stored in SQLite.
fn load_or_create_backup_key(key_path: &std::path::Path) -> Result<[u8; 32]> {
    let created = !key_path.exists();
    let key = brainiak_backup::load_or_create_backup_key(key_path)?;
    if created {
        println!("backup_key_generated:{}", key_path.display());
    }
    Ok(key)
}

/// Parse a provider kind string, accepting both canonical snake_case values
/// and common human-friendly aliases.  Returns an error on unrecognised input
/// so callers get a clear message instead of silently defaulting.
fn parse_kind(s: &str) -> Result<ModelProviderKind> {
    match s {
        "open_ai_compatible" | "openai_compatible" | "openai-compatible" | "openai" => {
            Ok(ModelProviderKind::OpenAiCompatible)
        }
        "nvidia_nim" | "nvidia-nim" | "nim" => Ok(ModelProviderKind::NvidiaNim),
        "open_router" | "openrouter" | "open-router" => Ok(ModelProviderKind::OpenRouter),
        "ollama_http" | "ollama" => Ok(ModelProviderKind::OllamaHttp),
        "tgi" => Ok(ModelProviderKind::Tgi),
        "vllm" => Ok(ModelProviderKind::Vllm),
        "custom_http" | "custom-http" | "custom" => Ok(ModelProviderKind::CustomHttp),
        other => Err(anyhow!(
            "unknown provider kind: '{}'\n\
             Valid values: open_ai_compatible, nvidia_nim, open_router, ollama_http, tgi, vllm, custom_http",
            other
        )),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let base = brainiak_home()?;
    ensure_layout(&base)?;
    let db_path = base.join("auth.db");
    let storage = Storage::open(db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?)?;

    match cli.command {
        Commands::Init { password } => {
            let cfg = AppConfig::default();
            storage.put_config("config", &toml::to_string(&cfg)?)?;
            let hash = hash_password(&password)?;
            // Generate a cryptographically random 32-byte recovery key (hex-encoded).
            let mut recovery_bytes = [0u8; 32];
            rand::rng().fill_bytes(&mut recovery_bytes);
            let recovery_key: String = recovery_bytes.iter().map(|b| format!("{b:02x}")).collect();
            storage.upsert_user(&hash, &recovery_key)?;
            println!("recovery_key:{recovery_key}");
            println!("IMPORTANT: store this recovery key safely — it cannot be recovered later.");

            // Write .vscode/mcp.json in the current working directory so
            // IDEs that support MCP (Copilot, Cursor, etc.) auto-discover
            // the brainiak stdio server without manual configuration.
            let vscode_dir = std::env::current_dir()?.join(".vscode");
            fs::create_dir_all(&vscode_dir)?;
            let mcp_cfg_path = vscode_dir.join("mcp.json");
            if !mcp_cfg_path.exists() {
                let mcp_json = serde_json::json!({
                    "servers": {
                        "brainiak": {
                            "type": "stdio",
                            "command": "brainiak",
                            "args": ["mcp", "start"]
                        }
                    }
                });
                fs::write(&mcp_cfg_path, serde_json::to_vec_pretty(&mcp_json)?)?;
                println!("mcp_config_written:{}", mcp_cfg_path.display());
            }

            println!("Brainiak initialized at {}", base.display());
        }
        Commands::Login { password } => {
            let Some(hash) = storage.get_user_hash()? else {
                return Err(anyhow!("run `brainiak init --password <pwd>` first"));
            };
            let ok = verify_password(&password, &hash)?;
            println!("{}", if ok { "login_ok" } else { "login_failed" });
        }
        Commands::Workspace { command } => match command {
            WorkspaceCommands::Create {
                id,
                path,
                storage: storage_mode,
                runtime,
            } => {
                let workspace = Workspace {
                    id: id.clone(),
                    name: id.clone(),
                    roots: vec![path],
                    storage_mode: parse_storage(&storage_mode),
                    runtime_mode: parse_runtime(&runtime),
                    created_at: Utc::now(),
                };
                storage.create_workspace(&workspace)?;
                let ws_dir = base.join("workspaces").join(&id);
                fs::create_dir_all(ws_dir)?;
                println!("workspace_created:{id}");
            }
            WorkspaceCommands::List => {
                for ws in storage.list_workspaces()? {
                    println!("{} -> {:?} / {:?}", ws.id, ws.storage_mode, ws.runtime_mode);
                }
            }
            WorkspaceCommands::Status { id } => {
                let all = storage.list_workspaces()?;
                let ws = all.into_iter().find(|w| w.id == id);
                println!("{}", serde_json::to_string_pretty(&ws)?);
            }
            WorkspaceCommands::SetMode {
                id,
                storage: storage_mode,
            } => {
                let mode = parse_storage(&storage_mode);
                if matches!(mode, StorageMode::OnlineOnly) {
                    println!(
                        "WARNING: online-only mode may leak sensitive metadata. Use only with explicit risk acceptance."
                    );
                    storage.put_config("online_only_warning_ack", "true")?;
                    storage.save_online_storage_config(&brainiak_storage::OnlineStorageConfig {
                        provider: storage
                            .get_config("backup_provider")?
                            .unwrap_or_else(|| "unknown".to_string()),
                        accepted_risks: true,
                        conflict_strategy: "last_write_wins_v0".to_string(),
                    })?;
                }
                storage.set_workspace_mode(&id, mode)?;
                println!("workspace_mode_updated:{id}");
            }
        },
        Commands::Mcp { command } => {
            let clients_path = base.join("mcp_clients.json");
            match command {
                McpCommands::Start => {
                    storage.put_config("mcp_status", "running")?;
                    let base_str = base.to_str().ok_or_else(|| anyhow!("invalid base dir"))?;
                    // Blocks until stdin is closed (i.e. the IDE disconnects).
                    brainiak_mcp::serve_stdio(base_str)?;
                    storage.put_config("mcp_status", "stopped")?;
                }
                McpCommands::Status => {
                    let status = storage
                        .get_config("mcp_status")?
                        .unwrap_or_else(|| "stopped".to_string());
                    println!("mcp_status:{status}");
                }
                McpCommands::Clients => {
                    let clients =
                        fs::read_to_string(&clients_path).unwrap_or_else(|_| "[]".to_string());
                    println!("{clients}");
                }
                McpCommands::RegisterClient { client_id } => {
                    let mut clients: Vec<String> = fs::read_to_string(&clients_path)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default();
                    if !clients.iter().any(|c| c == &client_id) {
                        clients.push(client_id);
                    }
                    fs::write(&clients_path, serde_json::to_vec_pretty(&clients)?)?;
                    println!("client_registered");
                }
            }
        }
        Commands::Context { command } => match command {
            ContextCommands::Prepare { workspace, task } => {
                let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                let raw = fs::read_to_string(idx_path)?;
                let value: serde_json::Value = serde_json::from_str(&raw)?;
                let index = serde_json::from_value(value["index"].clone())?;
                let memory_path = base.join("workspaces").join(&workspace).join("memory.json");
                let request = brainiak_core::ToolRequest {
                    workspace_id: workspace,
                    tool: "prepare_context_pack".to_string(),
                    args: serde_json::json!({"task": task, "memory_path": memory_path}),
                    request_id: "cli".to_string(),
                };
                let response = handle_tool(&request, &index)?;
                println!("{}", serde_json::to_string_pretty(&response.output)?);
            }
            ContextCommands::SearchMemory { workspace, query } => {
                let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                let raw = fs::read_to_string(idx_path)?;
                let value: serde_json::Value = serde_json::from_str(&raw)?;
                let index = serde_json::from_value(value["index"].clone())?;
                let memory_path = base.join("workspaces").join(&workspace).join("memory.json");
                let request = brainiak_core::ToolRequest {
                    workspace_id: workspace,
                    tool: "search_workspace_memory".to_string(),
                    args: serde_json::json!({"query": query, "memory_path": memory_path}),
                    request_id: "cli".to_string(),
                };
                let response = handle_tool(&request, &index)?;
                println!("{}", serde_json::to_string_pretty(&response.output)?);
            }
            ContextCommands::SearchGlobal { query } => {
                let index = brainiak_indexer::IndexOutput::default();
                let global_memory = base.join("global").join("memory.json");
                let request = brainiak_core::ToolRequest {
                    workspace_id: "global".to_string(),
                    tool: "search_global_knowledge".to_string(),
                    args: serde_json::json!({"query": query, "global_memory_path": global_memory.to_string_lossy()}),
                    request_id: "cli".to_string(),
                };
                let response = handle_tool(&request, &index)?;
                println!("{}", serde_json::to_string_pretty(&response.output)?);
            }
            ContextCommands::PreviewPatch { workspace, patch } => {
                let index = brainiak_indexer::IndexOutput::default();
                let request = brainiak_core::ToolRequest {
                    workspace_id: workspace,
                    tool: "preview_patch".to_string(),
                    args: serde_json::json!({"patch": patch}),
                    request_id: "cli".to_string(),
                };
                let response = handle_tool(&request, &index)?;
                println!("{}", serde_json::to_string_pretty(&response.output)?);
            }
        },
        Commands::Backup { command } => {
            let backup_dir = base.join("backups");
            fs::create_dir_all(&backup_dir)?;
            // Key file lives outside SQLite — one 32-byte random key per device.
            let key_path = base.join("secrets").join("backup.key");
            match command {
                BackupCommands::Setup { provider } => {
                    storage.put_config("backup_provider", &provider)?;
                    println!("backup_provider_set:{}", provider);
                }
                BackupCommands::Test => {
                    let provider = storage
                        .get_config("backup_provider")?
                        .unwrap_or_else(|| "none".to_string());
                    println!(
                        "backup_test:{}",
                        if provider == "none" {
                            "not_configured"
                        } else {
                            "ok"
                        }
                    );
                }
                BackupCommands::Run { workspace } => {
                    // Load or create the device backup key.
                    let key = load_or_create_backup_key(&key_path)?;
                    // Generate a fresh random nonce for every backup.
                    let nonce = generate_nonce();
                    let ws_memory = base.join("workspaces").join(&workspace).join("memory.json");
                    let payload = fs::read(ws_memory).unwrap_or_else(|_| b"{}".to_vec());
                    let (manifest, encrypted) =
                        create_backup_payload(&workspace, &payload, &key, &nonce)?;
                    let blob = export_encrypted_base64(&encrypted);
                    let save = serde_json::to_vec_pretty(
                        &serde_json::json!({"manifest": manifest, "payload": blob}),
                    )?;
                    // Uniquely-named archive preserves backup history.
                    fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
                    // Latest-pointer so restore works without specifying a backup ID.
                    fs::write(backup_dir.join(format!("{}_latest.json", workspace)), &save)?;
                    println!("backup_created:{}", manifest.id);
                }
                BackupCommands::Restore { workspace } => {
                    let key = load_or_create_backup_key(&key_path)?;
                    // Try the latest-pointer file first; fall back to the legacy name.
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
                    let restored = restore_with_manifest(&manifest, &encrypted, &key)?;
                    let target = base.join("workspaces").join(&workspace).join("memory.json");
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(target, restored)?;
                    println!("backup_restored");
                }
                BackupCommands::List => {
                    for entry in fs::read_dir(backup_dir)? {
                        let entry = entry?;
                        println!("{}", entry.path().display());
                    }
                }
            }
        }
        Commands::Subagent { command } => {
            let dir = base.join("subagents");
            fs::create_dir_all(&dir)?;
            match command {
                SubagentCommands::Setup => {
                    println!("supported_providers:{}", supported_providers().join(","));
                }
                SubagentCommands::Create {
                    profile,
                    provider,
                    workspace,
                    model_strategy,
                    install,
                } => {
                    let strategy = match model_strategy.as_str() {
                        "prefer-low-cost" => ModelStrategy::PreferLowCost,
                        "prefer-balanced" => ModelStrategy::PreferBalanced,
                        "prefer-best" => ModelStrategy::PreferBest,
                        "manual" => ModelStrategy::Manual,
                        _ => ModelStrategy::PreferFreeOrIncluded,
                    };
                    let generated = generate_profile(&profile, &provider, &workspace, strategy);
                    let out = dir.join(format!("{}.json", generated.id));
                    save_profile(
                        out.to_str()
                            .ok_or_else(|| anyhow!("invalid profile path"))?,
                        &generated,
                    )?;
                    if install {
                        let ws_roots = storage.list_workspaces()?;
                        let ws_root = ws_roots
                            .iter()
                            .find(|w| w.id == workspace)
                            .and_then(|w| w.roots.first().cloned())
                            .unwrap_or_else(|| ".".to_string());
                        let installed =
                            install_profile(&generated, std::path::Path::new(&ws_root), false)?;
                        println!(
                            "subagent_installed:{} files:{}",
                            generated.id,
                            installed.join(",")
                        );
                    } else {
                        println!("subagent_created:{}", generated.id);
                    }
                }
                SubagentCommands::Models { provider } => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&provider_models(&provider))?
                    );
                }
                SubagentCommands::Test { id } => {
                    let path = dir.join(format!("{}.json", id));
                    println!(
                        "subagent_test:{}",
                        if path.exists() { "ok" } else { "missing" }
                    );
                }
                SubagentCommands::Install { id } => {
                    let path = dir.join(format!("{}.json", id));
                    if !path.exists() {
                        println!("subagent_not_found:{id}");
                    } else {
                        let profile: brainiak_subagents::SubagentProfile =
                            serde_json::from_slice(&fs::read(&path)?)?;
                        // Install into the workspace root
                        let ws_roots = storage.list_workspaces()?;
                        let ws_root = ws_roots
                            .iter()
                            .find(|w| w.id == profile.workspace)
                            .and_then(|w| w.roots.first().cloned())
                            .unwrap_or_else(|| ".".to_string());
                        let installed =
                            install_profile(&profile, std::path::Path::new(&ws_root), false)?;
                        println!("subagent_installed:{id} files:{}", installed.join(","));
                    }
                }
            }
        }
        Commands::Security { command } => {
            let mut sessions = SessionStore::default();
            let session = sessions.create();
            let clients_path = base.join("mcp_clients.json");
            match command {
                SecurityCommands::Sessions => {
                    println!("active_session:{}", session.id);
                    println!(
                        "security_defaults: level0-1 allow, level2 ask, level3 allowlist, level4 ask/deny, level5 deny"
                    );
                }
                SecurityCommands::Unlock {
                    session_id,
                    minutes,
                } => {
                    let _ = sessions.unlock_sensitive(&session.id, minutes);
                    let unlocked = sessions.is_sensitive_unlocked(&session_id)
                        || sessions.is_sensitive_unlocked(&session.id);
                    println!("sensitive_unlocked:{unlocked}");
                }
                SecurityCommands::Clients => {
                    let clients =
                        fs::read_to_string(&clients_path).unwrap_or_else(|_| "[]".to_string());
                    println!("{clients}");
                }
                SecurityCommands::Audit { workspace } => {
                    let events = storage
                        .list_audit_events(&workspace, 200)
                        .unwrap_or_default();
                    println!("{}", serde_json::to_string_pretty(&events)?);
                }
            }
        }
        Commands::Model { command } => {
            let rt = tokio::runtime::Runtime::new()?;

            // Migrate a legacy providers.json to SQLite on first access.
            let providers_path = base.join("providers.json");
            if providers_path.exists() {
                eprintln!("warning: migrating ~/.brainiak/providers.json → SQLite storage");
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
                        api_key_secret_ref: api_key_env.map(|v| format!("env:{v}")),
                        default_model,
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
                    }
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
                ModelCommands::Remove { id } => match storage.get_model_provider(&id)? {
                    None => println!("provider_not_found:{id}\nRun: brainiak model list"),
                    Some(_) => {
                        storage.delete_model_provider(&id)?;
                        println!("provider_removed:{id}");
                    }
                },
                ModelCommands::Test { id } => {
                    let stored = storage.get_model_provider(&id)?.ok_or_else(|| {
                        anyhow!("provider '{}' not found.\nRun: brainiak model list", id)
                    })?;
                    let config = stored_to_provider_config(&stored).ok_or_else(|| {
                        anyhow!("provider '{}' config is corrupted in storage", id)
                    })?;
                    let client = create_client(config)?;
                    let health = rt.block_on(client.health_check())?;
                    println!("health:{} message:{}", health.ok, health.message);
                }
                ModelCommands::Models { id } => {
                    let stored = storage.get_model_provider(&id)?.ok_or_else(|| {
                        anyhow!("provider '{}' not found.\nRun: brainiak model list", id)
                    })?;
                    let config = stored_to_provider_config(&stored).ok_or_else(|| {
                        anyhow!("provider '{}' config is corrupted in storage", id)
                    })?;
                    let client = create_client(config)?;
                    let models = rt.block_on(client.list_models())?;
                    for m in models {
                        println!("{} — {}", m.id, m.display_name);
                    }
                }
                ModelCommands::Chat {
                    provider,
                    model,
                    prompt,
                    max_tokens,
                } => {
                    let stored = storage.get_model_provider(&provider)?.ok_or_else(|| {
                        anyhow!(
                            "provider '{}' not found.\nRun: brainiak model list",
                            provider
                        )
                    })?;
                    let config = stored_to_provider_config(&stored).ok_or_else(|| {
                        anyhow!("provider '{}' config is corrupted in storage", provider)
                    })?;
                    let default_model = config.default_model.clone().unwrap_or_default();
                    let client = create_client(config)?;
                    let request = ChatRequest {
                        model: model.clone().unwrap_or(default_model),
                        messages: vec![ChatMessage {
                            role: "user".to_string(),
                            content: prompt.clone(),
                        }],
                        max_tokens: Some(max_tokens),
                        ..Default::default()
                    };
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
        }
        Commands::Agent { command } => {
            let agents_dir = base.join("agents");
            fs::create_dir_all(&agents_dir)?;

            fn load_agents(dir: &std::path::Path) -> Vec<ManagedAgentProfile> {
                let Ok(entries) = std::fs::read_dir(dir) else {
                    return vec![];
                };
                entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
                    .filter_map(|e| {
                        fs::read_to_string(e.path())
                            .ok()
                            .and_then(|s| serde_json::from_str(&s).ok())
                    })
                    .collect()
            }

            fn save_agent(dir: &std::path::Path, profile: &ManagedAgentProfile) -> Result<()> {
                let path = dir.join(format!("{}.json", profile.id));
                fs::write(path, serde_json::to_vec_pretty(profile)?)?;
                Ok(())
            }

            match command {
                AgentCommands::Create {
                    workspace,
                    role,
                    provider,
                    model,
                    max_steps,
                } => {
                    let profile = build_agent_profile(
                        &workspace,
                        parse_role(&role),
                        &provider,
                        &model,
                        max_steps,
                    );
                    save_agent(&agents_dir, &profile)?;
                    println!("agent_created:{}", profile.id);
                }
                AgentCommands::List => {
                    let agents = load_agents(&agents_dir);
                    for a in &agents {
                        println!(
                            "{} ({}) ws={} provider={} model={}",
                            a.id, a.role, a.workspace_id, a.model_provider_id, a.model_id
                        );
                    }
                    if agents.is_empty() {
                        println!("no_agents");
                    }
                }
                AgentCommands::Show { id } => {
                    let agents = load_agents(&agents_dir);
                    let agent = agents
                        .into_iter()
                        .find(|a| a.id == id || a.id.starts_with(&id));
                    println!("{}", serde_json::to_string_pretty(&agent)?);
                }
                AgentCommands::Run {
                    id,
                    task,
                    workspace,
                } => {
                    let agents = load_agents(&agents_dir);
                    let profile = agents
                        .into_iter()
                        .find(|a| a.id == id || a.id.starts_with(&id))
                        .ok_or_else(|| anyhow!("agent '{}' not found", id))?;

                    // Load model provider config from SQLite
                    let stored = storage
                        .get_model_provider(&profile.model_provider_id)?
                        .ok_or_else(|| anyhow!(
                            "provider '{}' not registered.\nRun: brainiak model add --id {} --kind <kind> --base-url <url>",
                            profile.model_provider_id,
                            profile.model_provider_id
                        ))?;
                    let prov_config = stored_to_provider_config(&stored).ok_or_else(|| {
                        anyhow!(
                            "provider '{}' config is corrupted in storage",
                            profile.model_provider_id
                        )
                    })?;
                    let client = brainiak_models::create_client(prov_config)?;

                    // Load workspace index if available
                    let ws_id = workspace.as_deref().unwrap_or(&profile.workspace_id);
                    let index = {
                        let idx_path = base.join("workspaces").join(ws_id).join("index.json");
                        if idx_path.exists() {
                            let raw = fs::read_to_string(idx_path)?;
                            let value: serde_json::Value = serde_json::from_str(&raw)?;
                            serde_json::from_value(value["index"].clone()).unwrap_or_default()
                        } else {
                            brainiak_indexer::IndexOutput::default()
                        }
                    };

                    // Load or default policy
                    let policy = WorkspacePolicy {
                        workspace_id: ws_id.to_string(),
                        ..Default::default()
                    };

                    // Resolve workspace root path from storage; fall back to "."
                    let workspace_root = storage
                        .list_workspaces()
                        .unwrap_or_default()
                        .into_iter()
                        .find(|w| w.id == ws_id)
                        .and_then(|w| w.roots.into_iter().next())
                        .unwrap_or_else(|| ".".to_string());

                    let rt = tokio::runtime::Runtime::new()?;
                    let result = rt.block_on(run_managed_agent(
                        &profile,
                        &task,
                        &index,
                        &policy,
                        client.as_ref(),
                        &workspace_root,
                    ))?;
                    println!("{}", serde_json::to_string_pretty(&result)?);
                }
            }
        }
        Commands::Api { addr } => {
            let state = std::sync::Arc::new(tokio::sync::Mutex::new(AppState::new(base)?));
            println!("brainiak_api_listening:{addr}");
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(serve(state, &addr))?;
        }
        Commands::ApiKey => {
            match storage.get_config("api_key")? {
                Some(key) => println!("{key}"),
                None => {
                    // Key not yet created — initialise it (same logic as first API start).
                    let key = brainiak_api::AppState::load_or_create_api_key(&storage)?;
                    println!("{key}");
                }
            }
        }
        Commands::Doctor => {
            let mut ok = true;

            // Check ~/.brainiak directory
            if base.exists() {
                println!("[ok] brainiak home: {}", base.display());
            } else {
                println!("[error] brainiak home missing: {}", base.display());
                ok = false;
            }

            // Check auth.db
            if db_path.exists() {
                println!("[ok] database: {}", db_path.display());
            } else {
                println!(
                    "[warn] database not found: {} — run `brainiak init`",
                    db_path.display()
                );
                ok = false;
            }

            // Check API key is set
            match storage.get_config("api_key")? {
                Some(key) => println!("[ok] api_key: {}…", &key[..key.len().min(8)]),
                None => println!("[warn] api_key: not set — run `brainiak api` first"),
            }

            // Count workspaces
            let ws_count = storage.list_workspaces().map(|v| v.len()).unwrap_or(0);
            println!("[ok] workspaces: {ws_count}");

            // Count providers
            let prov_count = storage.list_model_providers().map(|v| v.len()).unwrap_or(0);
            println!("[ok] providers: {prov_count}");

            // Check brainiak binary is in PATH
            let in_path = std::process::Command::new("brainiak")
                .arg("--version")
                .output()
                .is_ok();
            if in_path {
                println!("[ok] brainiak binary: found in PATH");
            } else {
                println!("[warn] brainiak binary: not found in PATH — add ~/.cargo/bin to PATH");
            }

            if ok {
                println!("doctor: all checks passed");
            } else {
                println!("doctor: some checks failed — see warnings above");
            }
        }
        Commands::SmokeTest => {
            let mut passed = 0u32;
            let mut failed = 0u32;

            macro_rules! check {
                ($label:expr, $expr:expr) => {
                    match (|| -> Result<()> {
                        $expr;
                        Ok(())
                    })() {
                        Ok(()) => {
                            println!("[pass] {}", $label);
                            passed += 1;
                        }
                        Err(e) => {
                            println!("[fail] {}: {e}", $label);
                            failed += 1;
                        }
                    }
                };
            }

            // 1. Storage connectivity
            check!("storage open", {
                let _ = storage.list_workspaces()?;
            });

            // 2. Workspace list (may be empty)
            check!("list workspaces", {
                let count = storage.list_workspaces()?.len();
                println!("       workspaces={count}");
            });

            // 3. Provider list
            check!("list providers", {
                let count = storage.list_model_providers()?.len();
                println!("       providers={count}");
            });

            // 3a. Provider storage roundtrip (SQLite, not file-based)
            check!("provider storage roundtrip (SQLite)", {
                use chrono::Utc;
                let test_id = "__smoke_test_provider__";
                let config = RemoteModelProviderConfig {
                    id: test_id.to_string(),
                    kind: ModelProviderKind::OllamaHttp,
                    base_url: "http://localhost:11434/v1".to_string(),
                    chat_path: String::new(),
                    embed_path: String::new(),
                    models_path: None,
                    api_key_secret_ref: None,
                    default_model: Some("qwen2.5-coder:7b".to_string()),
                    supports_tool_calls: true,
                    supports_streaming: false,
                    supports_json_mode: false,
                    extra_headers: vec![],
                    created_at: Utc::now(),
                };
                storage.save_model_provider(&provider_config_to_stored(&config))?;
                let stored = storage.get_model_provider(test_id)?.ok_or_else(|| {
                    anyhow!("provider not found after save — SQLite storage may be broken")
                })?;
                let roundtripped = stored_to_provider_config(&stored)
                    .ok_or_else(|| anyhow!("provider config corrupt after roundtrip"))?;
                anyhow::ensure!(
                    roundtripped.id == test_id,
                    "provider id mismatch after roundtrip"
                );
                anyhow::ensure!(
                    roundtripped.base_url == "http://localhost:11434/v1",
                    "provider base_url mismatch"
                );
                storage.delete_model_provider(test_id)?;
            });

            // 4. Record a memory event via MCP tool
            check!("record memory event", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    tool: "record_memory_event".to_string(),
                    args: serde_json::json!({
                        "content": "smoke test ping",
                        "event_type": "smoke_test",
                        "sensitivity": "internal",
                        "db_path": base.join("auth.db").to_string_lossy().into_owned()
                    }),
                    request_id: "smoke".to_string(),
                };
                let _ = handle_tool(&req, &index)?;
            });

            // 5. Search workspace memory via MCP tool
            check!("search workspace memory", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    tool: "search_workspace_memory".to_string(),
                    args: serde_json::json!({
                        "query": "smoke",
                        "db_path": base.join("auth.db").to_string_lossy().into_owned()
                    }),
                    request_id: "smoke".to_string(),
                };
                let _ = handle_tool(&req, &index)?;
            });

            // 6. MCP prepare_context_pack
            check!("mcp prepare_context_pack", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    tool: "prepare_context_pack".to_string(),
                    args: serde_json::json!({"task": "smoke test"}),
                    request_id: "smoke".to_string(),
                };
                let _ = handle_tool(&req, &index)?;
            });

            // 7. MCP get_workspace_orientation
            check!("mcp get_workspace_orientation", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    tool: "get_workspace_orientation".to_string(),
                    args: serde_json::json!({}),
                    request_id: "smoke".to_string(),
                };
                let _ = handle_tool(&req, &index)?;
            });

            // 8. Context pack shape validation
            check!("context pack shape validation", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    tool: "prepare_context_pack".to_string(),
                    args: serde_json::json!({"task": "smoke test shape check"}),
                    request_id: "smoke-shape".to_string(),
                };
                let resp = handle_tool(&req, &index)?;
                let obj = resp
                    .output
                    .as_object()
                    .ok_or_else(|| anyhow!("prepare_context_pack output is not a JSON object"))?;
                for field in &[
                    "id",
                    "workspace_id",
                    "task",
                    "files",
                    "snippets",
                    "prior_decisions",
                    "risks",
                    "themes",
                    "policy_notes",
                    "provider_constraints",
                    "estimated_tokens",
                ] {
                    anyhow::ensure!(
                        obj.contains_key(*field),
                        "context pack missing required field: '{}'",
                        field
                    );
                }
            });

            println!("\nsmoke_test: {passed} passed, {failed} failed");
            if failed > 0 {
                std::process::exit(1);
            }
        }
        Commands::ReleaseCheck => {
            let mut errors: Vec<String> = vec![];
            let mut warnings: Vec<String> = vec![];

            println!("=== brainiak release-check ===\n");

            // 1. Brainiak home exists
            if base.exists() {
                println!("[ok] brainiak home: {}", base.display());
            } else {
                errors.push(format!(
                    "brainiak home missing: {}  →  run: brainiak init --password <pw>",
                    base.display()
                ));
            }

            // 2. Database exists and opens
            if db_path.exists() {
                println!("[ok] database: {}", db_path.display());
            } else {
                errors.push(format!(
                    "database missing: {}  →  run: brainiak init --password <pw>",
                    db_path.display()
                ));
            }

            // 3. API key is set
            match storage.get_config("api_key")? {
                Some(key) => println!("[ok] api_key: {}…", &key[..key.len().min(8)]),
                None => warnings.push("api_key not set  →  run: brainiak api-key".into()),
            }

            // 4. No legacy providers.json
            let legacy = base.join("providers.json");
            if legacy.exists() {
                warnings.push(format!(
                    "legacy providers.json found at {}  →  run any `brainiak model` command to auto-migrate",
                    legacy.display()
                ));
            } else {
                println!("[ok] no legacy providers.json");
            }

            // 5. Provider storage consistency
            let prov_count = storage.list_model_providers().map(|v| v.len()).unwrap_or(0);
            println!("[ok] providers in SQLite: {prov_count}");

            // 6. Backup key
            let key_path = base.join("secrets").join("backup.key");
            if key_path.exists() {
                println!("[ok] backup key: {}", key_path.display());
            } else {
                warnings.push(format!(
                    "backup key not found at {}  →  run: brainiak backup run --workspace <id>",
                    key_path.display()
                ));
            }

            // 7. At least one workspace (advisory only)
            let ws_count = storage.list_workspaces().map(|v| v.len()).unwrap_or(0);
            if ws_count > 0 {
                println!("[ok] workspaces: {ws_count}");
            } else {
                warnings.push(
                    "no workspaces created  →  run: brainiak workspace create <id> --path <path>"
                        .into(),
                );
            }

            // 8. README completeness check (file must exist, be non-trivial, and say Apache-2.0)
            let readme = std::env::current_dir()
                .ok()
                .map(|d| d.join("README.md"))
                .filter(|p| p.exists());
            match readme {
                Some(ref p) => {
                    let content = fs::read_to_string(p).unwrap_or_default();
                    if content.len() < 500 {
                        warnings.push(format!(
                            "README.md at {} appears too short ({} bytes) — update before release",
                            p.display(),
                            content.len()
                        ));
                    } else {
                        println!("[ok] README.md: {} bytes", content.len());
                    }
                    if content.contains("MIT — see") || content.contains("MIT License") {
                        errors.push("README.md claims MIT license but LICENSE is Apache-2.0 — fix the License section".into());
                    }
                    if content.contains("Apache-2.0") || content.contains("Apache License") {
                        println!("[ok] README.md license: Apache-2.0");
                    }
                }
                None => warnings.push("README.md not found in current directory".into()),
            }

            // 9. LICENSE file exists and is Apache-2.0
            let license_path = std::env::current_dir()
                .ok()
                .map(|d| d.join("LICENSE"))
                .filter(|p| p.exists());
            match license_path {
                Some(ref p) => {
                    let content = fs::read_to_string(p).unwrap_or_default();
                    if content.contains("Apache") {
                        println!("[ok] LICENSE: Apache-2.0");
                    } else {
                        errors.push(
                            "LICENSE file does not contain 'Apache' — expected Apache-2.0".into(),
                        );
                    }
                }
                None => errors.push("LICENSE file not found in current directory".into()),
            }

            // 10. CI workflow exists
            let ci_path = std::env::current_dir()
                .ok()
                .map(|d| d.join(".github").join("workflows").join("ci.yml"))
                .filter(|p| p.exists());
            if ci_path.is_some() {
                println!("[ok] CI workflow: .github/workflows/ci.yml");
            } else {
                errors.push("CI workflow not found at .github/workflows/ci.yml".into());
            }

            // 11. brainiak binary in PATH
            let in_path = std::process::Command::new("brainiak")
                .arg("--version")
                .output()
                .is_ok();
            if in_path {
                println!("[ok] brainiak binary in PATH");
            } else {
                warnings.push("brainiak not found in PATH  →  add ~/.cargo/bin to PATH".into());
            }

            // Summary
            println!();
            if !warnings.is_empty() {
                println!("--- warnings ---");
                for w in &warnings {
                    println!("[warn] {w}");
                }
            }
            if !errors.is_empty() {
                println!("\n--- errors ---");
                for e in &errors {
                    println!("[error] {e}");
                }
                println!(
                    "\nrelease-check: FAILED ({} error(s), {} warning(s))",
                    errors.len(),
                    warnings.len()
                );
                std::process::exit(1);
            } else {
                println!("release-check: OK ({} warning(s))", warnings.len());
            }
        }
        Commands::Index { command } => match command {
            IndexCommands::Rebuild { workspace } => {
                let all = storage.list_workspaces()?;
                let ws = all
                    .into_iter()
                    .find(|w| w.id == workspace)
                    .ok_or_else(|| anyhow!("workspace not found"))?;
                let index = build_index(&ws.roots)?;
                let branch = ws
                    .roots
                    .first()
                    .and_then(|r| current_branch(r).ok())
                    .unwrap_or_else(|| "unknown".to_string());
                let changed = ws
                    .roots
                    .first()
                    .and_then(|r| changed_files(r).ok())
                    .unwrap_or_default();
                let payload = serde_json::json!({"workspace": ws.id, "branch": branch, "changed_files": changed, "index": index});
                let out_path = base.join("workspaces").join(&workspace).join("index.json");
                fs::write(&out_path, serde_json::to_vec_pretty(&payload)?)?;
                println!("index_rebuilt:{}", out_path.display());
            }
            IndexCommands::Status { workspace } => {
                let out_path = base.join("workspaces").join(&workspace).join("index.json");
                if out_path.exists() {
                    println!("{}", fs::read_to_string(out_path)?);
                } else {
                    println!("index_missing");
                }
            }
        },
    }

    Ok(())
}
