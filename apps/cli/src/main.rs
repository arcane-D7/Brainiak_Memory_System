use anyhow::{Result, anyhow};
use brainiak_agents::{ManagedAgentProfile, build_agent_profile, parse_role, run_managed_agent};
use brainiak_api::{AppState, serve};
use brainiak_app_service::AppService;
use brainiak_auth::{SessionStore, hash_password, verify_password};
use brainiak_backup::{
    create_backup_payload, export_encrypted_base64, generate_nonce, import_encrypted_base64,
    restore_with_manifest,
};
use brainiak_core::{
    AppConfig, ModelProviderKind, RemoteModelProviderConfig, RuntimeMode, StorageMode, Workspace,
};
use brainiak_git::current_branch;
use brainiak_graph::{
    build_workspace_graph, export_graph_json, find_god_nodes, generate_agent_report,
};
use brainiak_indexer::index_manager::IndexManager;
use brainiak_mcp::handle_tool;
use brainiak_memory::{
    add_fact_db, create_episode_db, load_graph_db, record_event_db, search_workspace_memory_unified,
};
use brainiak_models::{ChatMessage, ChatRequest, create_client, validate_provider_config};
use brainiak_policy::WorkspacePolicy;
use brainiak_search::{Doc, bm25_rank};
use brainiak_storage::{
    Storage, StoredGraphEdge, StoredGraphNode, provider_config_to_stored, stored_to_provider_config,
};
use brainiak_subagents::{
    InstallScope, ModelStrategy, generate_profile, generate_profile_global, install_profile,
    known_profiles, provider_models, save_profile, supported_providers,
};
use chrono::Utc;
use clap::{Parser, Subcommand};
use dirs::home_dir;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Detects if a user is trying to create a workspace that looks like a project.
/// Returns a warning message when:
/// - The ID matches a directory that contains typical project files (Cargo.toml,
///   package.json, etc.)
/// - The path is a single directory inside a common parent (e.g. Documents/Projects/)
fn detect_project_workspace_confusion(_id: &str, paths: &[String]) -> Option<String> {
    for p in paths {
        let path = Path::new(p);
        // Check if this looks like a project directory
        let has_project_files = path.join("Cargo.toml").exists()
            || path.join("package.json").exists()
            || path.join("go.mod").exists()
            || path.join("pom.xml").exists()
            || path.join("build.gradle").exists()
            || path.join("setup.py").exists()
            || path.join("pyproject.toml").exists()
            || path.join("Makefile").exists();

        if has_project_files {
            let parent = path.parent().and_then(|p| p.file_name())?;
            let parent_str = parent.to_string_lossy();
            // If the parent looks like a container (Projects, Repos, Code, etc.)
            // and the ID matches the project directory name
            let looks_like_container = parent_str.eq_ignore_ascii_case("projects")
                || parent_str.eq_ignore_ascii_case("repos")
                || parent_str.eq_ignore_ascii_case("code")
                || parent_str.eq_ignore_ascii_case("workspace")
                || parent_str.eq_ignore_ascii_case("workspaces");

            if looks_like_container {
                return Some(format!(
                    "⚠️  WARNING: This looks like a PROJECT, not a workspace.\n\
                     The path '{}' contains project files.\n\
                     SUGGESTION: Use 'brainiak project add --workspace {} --id <project-id>' instead.\n\
                     Workspaces should contain MULTIPLE projects (e.g. --path 'C:/Users/{}/Documents/Projects').",
                    p,
                    parent_str,
                    std::env::var("USERNAME").unwrap_or_else(|_| "<user>".into())
                ));
            }
        }
    }
    None
}

#[derive(Parser)]
#[command(name = "brainiak", disable_version_flag = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init {
        /// Optional master password — can also be configured later in the dashboard
        #[arg(long)]
        password: Option<String>,
        /// Write .vscode/mcp.json in the current directory so VS Code / Cursor
        /// auto-discover the Brainiak MCP server. Uses the absolute path of
        /// the running binary unless --global-linked is also set.
        #[arg(long)]
        create_mcp: bool,
        /// Combined with --create-mcp: write "command": "brainiak" (PATH-relative)
        /// instead of an absolute path — mirrors what this repo ships in .vscode/mcp.json.
        #[arg(long, requires = "create_mcp")]
        global_linked: bool,
    },
    Login {
        /// Master password (required only if one was configured at init or via the dashboard)
        #[arg(long)]
        password: Option<String>,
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
    /// Manage workspace memory (episodes, facts, events)
    Memory {
        #[command(subcommand)]
        command: MemoryCommands,
    },
    /// Workspace knowledge graph operations
    Graph {
        #[command(subcommand)]
        command: GraphCommands,
    },
    /// Workspace policy management
    Policy {
        #[command(subcommand)]
        command: PolicyCommands,
    },
    /// Audit trail management
    Audit {
        #[command(subcommand)]
        command: AuditCommands,
    },
    /// Multi-project workspace management
    Project {
        #[command(subcommand)]
        command: ProjectCommands,
    },
    /// Manage named model profiles (provider + model + settings)
    Profiles {
        #[command(subcommand)]
        command: ProfileCommands,
    },
    /// Chat conversation import and management
    Conversations {
        #[command(subcommand)]
        command: ConversationCommands,
    },
    /// Extracted workflow skills from conversation and event patterns
    Skills {
        #[command(subcommand)]
        command: SkillCommands,
    },
    /// Hybrid BM25 search across workspace memory
    Search {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Start the REST API server
    Api {
        #[arg(long, default_value = "127.0.0.1:7747")]
        addr: String,
        /// Auth mode: "local" (default) or "online"
        #[arg(long, default_value = "local")]
        mode: String,
    },
    /// Start the Local AI Gateway (OpenAI-compatible proxy)
    Gateway {
        #[command(subcommand)]
        command: GatewayCommands,
    },
    /// Serve the built-in web dashboard (also starts the REST API)
    Dashboard {
        /// Port for the combined dashboard + API server
        // The Brainiak REST API default port is 7747. Align CLI flag with that.
        #[arg(long, default_value_t = 7747)]
        port: u16,
    },
    /// Print the API Bearer key (same key the server expects)
    ApiKey,
    /// Multi-device sync via user-owned cloud database
    Sync {
        #[command(subcommand)]
        command: SyncCommands,
    },
    /// Run installation and connectivity health checks
    Doctor,
    /// End-to-end smoke test: storage, memory, MCP tools
    SmokeTest,
    /// Pre-release validation: doctor + smoke-test + storage consistency checks
    ReleaseCheck,
    /// Crash-reporting opt-in: show status, enable or disable
    Telemetry {
        /// Enable (true) or disable (false) crash reporting. Omit to show status only.
        #[arg(long)]
        enabled: Option<bool>,
    },
    /// Check for a newer Brainiak release on the download site (and optionally install)
    Update {
        /// Download and install the new version (default: check only)
        #[arg(long, default_value_t = false)]
        install: bool,
        /// Include pre-release versions when checking
        #[arg(long, default_value_t = false)]
        prerelease: bool,
    },
}

#[derive(Subcommand)]
enum GatewayCommands {
    /// Start the gateway server
    Serve {
        /// Bind address (default: 127.0.0.1:7748)
        #[arg(long, default_value = "127.0.0.1:7748")]
        addr: String,
        /// Path to brainiak.providers.yaml
        #[arg(long)]
        config: Option<String>,
        /// Path to brainiak.profiles.yaml
        #[arg(long)]
        profiles: Option<String>,
        /// Path to brainiak.policies.yaml
        #[arg(long)]
        policies: Option<String>,
    },
    /// Show gateway status and configuration
    Status,
}

#[derive(Subcommand)]
enum WorkspaceCommands {
    Create {
        id: String,
        /// One or more root paths (repeat --path for multiple)
        #[arg(long, required = true)]
        path: Vec<String>,
        #[arg(long, default_value = "local_only")]
        storage: String,
        #[arg(long, default_value = "external_ide_subagent")]
        runtime: String,
    },
    /// Add additional root paths to an existing workspace
    AddPath {
        id: String,
        #[arg(long, required = true)]
        path: Vec<String>,
    },
    /// Delete a workspace and all its local data
    Delete {
        id: String,
        /// Skip confirmation prompt
        #[arg(long)]
        force: bool,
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
        /// Scope to a single project
        #[arg(long)]
        project: Option<String>,
        /// Force a full re-index ignoring the incremental cache
        #[arg(long)]
        full: bool,
    },
    Status {
        #[arg(long)]
        workspace: String,
        /// Scope to a single project
        #[arg(long)]
        project: Option<String>,
    },
}

#[derive(Subcommand)]
enum MemoryCommands {
    /// List episodes and facts for a workspace
    List {
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Search episodes by keyword
    Search {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Record a raw event
    AddEvent {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        event_type: String,
        #[arg(long, default_value = "")]
        payload: String,
        /// Path to a JSON file containing the payload (alternative to --payload)
        #[arg(long, conflicts_with = "payload")]
        payload_file: Option<String>,
        #[arg(long, default_value = "low")]
        sensitivity: String,
    },
    /// Create an episode (summary of related events)
    AddEpisode {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        summary: String,
        #[arg(long, value_delimiter = ',')]
        themes: Vec<String>,
        #[arg(long, default_value = "low")]
        sensitivity: String,
    },
    /// Add a semantic fact
    AddFact {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        fact: String,
        #[arg(long, value_delimiter = ',')]
        themes: Vec<String>,
        #[arg(long, default_value_t = 1.0)]
        confidence: f64,
    },
}

#[derive(Subcommand)]
enum GraphCommands {
    /// Build workspace knowledge graph from current index
    Build {
        #[arg(long)]
        workspace: String,
    },
    /// Show a text summary of the workspace graph
    Show {
        #[arg(long)]
        workspace: String,
    },
    /// Export full graph as JSON
    Export {
        #[arg(long)]
        workspace: String,
    },
    /// Show the most connected (god) nodes
    GodNodes {
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}

#[derive(Subcommand)]
enum PolicyCommands {
    /// Show current policy for a workspace
    Show {
        #[arg(long)]
        workspace: String,
    },
    /// Set a policy preset (personal | team | company-strict)
    Set {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        preset: String,
    },
    /// Allow an MCP tool
    AllowTool {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        tool: String,
    },
    /// Deny an MCP tool
    DenyTool {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        tool: String,
    },
    /// Approve a model provider for this workspace
    AllowProvider {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        provider: String,
    },
    /// Suggest policy improvements based on audit history
    Suggest {
        #[arg(long)]
        workspace: String,
    },
}

#[derive(Subcommand)]
enum AuditCommands {
    /// List audit events for a workspace
    List {
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Export all audit events for a workspace as JSON
    Export {
        #[arg(long)]
        workspace: String,
    },
}

#[derive(Subcommand)]
enum ProjectCommands {
    /// Add a project to a workspace
    Add {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        id: String,
        #[arg(long)]
        path: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        role: Option<String>,
        #[arg(long)]
        repo_url: Option<String>,
        #[arg(long)]
        package_manager: Option<String>,
        #[arg(long)]
        framework: Option<String>,
    },
    /// List all projects in a workspace
    List {
        #[arg(long)]
        workspace: String,
    },
    /// Show project details
    Show {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        id: String,
    },
    /// Remove a project from a workspace
    Remove {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        id: String,
    },
    /// Update project metadata
    Update {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        role: Option<String>,
        #[arg(long)]
        repo_url: Option<String>,
        #[arg(long)]
        package_manager: Option<String>,
    },
    /// Manage project relations
    Relation {
        #[command(subcommand)]
        command: ProjectRelationCommands,
    },
}

#[derive(Subcommand)]
enum ProjectRelationCommands {
    /// Declare a relationship between two projects
    Add {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        #[arg(long)]
        r#type: String,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// List project relationships in a workspace
    List {
        #[arg(long)]
        workspace: String,
    },
    /// Show explanation of project relationships
    Explain {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        project: String,
    },
}

#[derive(Subcommand)]
enum ProfileCommands {
    /// List all saved profiles
    List,
    /// Show details of a specific profile
    Show { name: String },
    /// Set the active profile
    Use { name: String },
    /// Create a new profile
    Create {
        name: String,
        #[arg(long)]
        provider: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        temperature: Option<f64>,
        #[arg(long)]
        max_tokens: Option<u32>,
    },
    /// Delete a profile
    Delete { name: String },
}

#[derive(Subcommand)]
enum ConversationCommands {
    /// Detect and list available chat sources on this machine
    Detect,
    /// Import chat transcripts from a JSONL file
    Import {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        path: String,
        #[arg(long)]
        project: Option<String>,
    },
    /// Import all detected sources
    ImportAll {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        project: Option<String>,
    },
    /// List imported conversations
    List {
        #[arg(long)]
        workspace: String,
    },
    /// Search conversation messages
    Search {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: u32,
    },
    /// Manually mark a compaction point in a conversation
    MarkCompaction {
        #[arg(long)]
        conversation: String,
        #[arg(long)]
        message_index: u32,
        #[arg(long)]
        label: String,
    },
}

#[derive(Subcommand)]
enum SkillCommands {
    /// Create a new workflow skill candidate
    Create {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        description: String,
        #[arg(long)]
        instructions: String,
        #[arg(long, default_value = "")]
        trigger_conditions: String,
        #[arg(long, default_value = "")]
        recommended_tools: String,
        #[arg(long, default_value_t = 0.5)]
        confidence: f32,
    },
    /// List workflow skills for a workspace
    List {
        /// Optional workspace filter. If omitted, lists skills for all workspaces.
        #[arg(long)]
        workspace: Option<String>,
        /// Filter by status: candidate, approved, installed, rejected
        #[arg(long)]
        status: Option<String>,
    },
    /// Approve a workflow skill (promote from candidate to approved)
    Approve {
        #[arg(long)]
        id: String,
    },
    /// Reject a workflow skill
    Reject {
        #[arg(long)]
        id: String,
    },
}

#[derive(Subcommand)]
enum SyncCommands {
    /// Configure multi-device sync for a workspace
    Setup {
        #[arg(long)]
        workspace: String,
        /// Provider: supabase | turso | neon | mongo_atlas
        #[arg(long)]
        provider: String,
        #[arg(long)]
        url: String,
        /// API key / token (use env:VAR_NAME or keychain:NAME)
        #[arg(long)]
        api_key: String,
        #[arg(long, default_value = "postgres")]
        database: String,
        #[arg(long, default_value = "last_write_wins")]
        conflict_strategy: String,
    },
    /// Push local workspace memory to remote database
    Push {
        #[arg(long)]
        workspace: String,
    },
    /// Pull remote data and merge into local workspace
    Pull {
        #[arg(long)]
        workspace: String,
        /// Only pull records newer than this RFC3339 timestamp
        #[arg(long)]
        since: Option<String>,
    },
    /// Check reachability and last-sync timestamps
    Status {
        #[arg(long)]
        workspace: String,
    },
    /// Print the schema SQL/template for a provider (copy and run in your DB)
    Schema {
        /// Provider: supabase | turso | neon | mongo_atlas
        #[arg(long)]
        provider: String,
    },
}

#[derive(Subcommand)]
enum McpCommands {
    /// Start the MCP server (stdio or HTTP)
    Start {
        /// Transport: "stdio" (default) or "http"
        #[arg(long, default_value = "stdio")]
        transport: String,
        /// Port for HTTP transport (ignored for stdio)
        #[arg(long, default_value_t = 7007)]
        port: u16,
        /// Bearer API key for HTTP transport (use env:VAR_NAME for security)
        #[arg(long)]
        api_key: Option<String>,
        /// Auth mode: "local" (127.0.0.1, default) or "online" (0.0.0.0, requires token)
        #[arg(long, default_value = "local")]
        mode: String,
    },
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
        /// Install to user home directory (global) instead of workspace root
        #[arg(long, default_value_t = false)]
        global: bool,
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
        /// Stream the response token-by-token (SSE)
        #[arg(long, default_value_t = false)]
        stream: bool,
    },
    /// Show the Brainiak model catalog (embedding/reranker recipes + setup hints)
    Catalog {
        /// Filter by model id or capability (e.g. "qwen", "embedding", "reranker")
        #[arg(long)]
        filter: Option<String>,
        /// Output raw JSON
        #[arg(long, default_value_t = false)]
        json: bool,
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
    List {
        /// Optional: filter by workspace id
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Run a managed agent on a task
    Run {
        #[arg(long)]
        id: String,
        #[arg(long)]
        task: String,
        #[arg(long)]
        workspace: Option<String>,
        /// Override the agent's max_steps for this run
        #[arg(long)]
        max_steps: Option<u32>,
    },
    /// Show details of a saved agent profile
    Show { id: String },
    /// List previous agent run results for a workspace
    RunHistory {
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

fn brainiak_home() -> Result<PathBuf> {
    let Some(home) = home_dir() else {
        return Err(anyhow!("could not resolve home"));
    };
    Ok(home.join(".brainiak"))
}

/// Bootstrap opt-in crash reporting from persisted settings + env.
/// Called by long-running services (api, gateway) before serving traffic.
fn bootstrap_crash_reporting() {
    let db = brainiak_home()
        .ok()
        .map(|base| base.join("auth.db"))
        .unwrap_or_default();
    let enabled = Storage::open(db.to_str().unwrap_or(""))
        .ok()
        .and_then(|s| s.get_telemetry_enabled().ok())
        .unwrap_or(false);
    brainiak_telemetry::crash::set_crash_reporting_enabled(enabled);
    // Endpoint is never hardcoded; the operator sets it via env or config.
    if let Ok(url) = std::env::var("BRAINIAK_CRASH_ENDPOINT") {
        brainiak_telemetry::crash::set_crash_reporting_endpoint(&url);
    }
    if enabled {
        brainiak_telemetry::crash::install_panic_hook();
    }
}

/// Compare two semver-ish strings ("0.3.1" vs "0.3.0"). Returns true when
/// `latest` is strictly newer than `current`. Non-numeric suffixes are ignored.
fn is_version_newer(latest: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
            })
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let l = parse(latest);
    let c = parse(current);
    for i in 0..l.len().max(c.len()) {
        let li = l.get(i).copied().unwrap_or(0);
        let ci = c.get(i).copied().unwrap_or(0);
        if li != ci {
            return li > ci;
        }
    }
    false
}

fn format_bytes(n: usize) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", n as f64 / 1024.0)
    }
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

// ── Profile management ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub provider: String,
    pub model: String,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
}

fn default_temperature() -> f64 {
    0.7
}

fn default_max_tokens() -> u32 {
    4096
}

fn profiles_path() -> PathBuf {
    if let Ok(p) = std::env::var("BRAINIAK_PROFILES_PATH") {
        return PathBuf::from(p);
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".brainiak").join("profiles.yaml")
}

fn active_profile_path() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".brainiak").join("active-profile")
}

fn load_profiles() -> Result<Vec<Profile>, String> {
    let path = profiles_path();
    if !path.exists() {
        return Ok(vec![]);
    }
    let content =
        std::fs::read_to_string(&path).map_err(|e| format!("Failed to read profiles: {}", e))?;
    #[derive(Deserialize)]
    struct ProfilesFile {
        profiles: Vec<Profile>,
    }
    let file: ProfilesFile = serde_yaml::from_str(&content)
        .map_err(|e| format!("Failed to parse profiles YAML: {}", e))?;
    Ok(file.profiles)
}

fn save_profiles(profiles: &[Profile]) -> Result<(), String> {
    let path = profiles_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create profiles dir: {}", e))?;
    }
    #[derive(Serialize)]
    struct ProfilesFile<'a> {
        profiles: &'a [Profile],
    }
    let content = serde_yaml::to_string(&ProfilesFile { profiles })
        .map_err(|e| format!("Failed to serialize profiles: {}", e))?;
    std::fs::write(&path, content).map_err(|e| format!("Failed to write profiles: {}", e))?;
    Ok(())
}

fn read_active_profile() -> Option<String> {
    let path = active_profile_path();
    if !path.exists() {
        return None;
    }
    std::fs::read_to_string(&path)
        .ok()
        .map(|s| s.trim().to_string())
}

fn write_active_profile(name: &str) -> Result<(), String> {
    let path = active_profile_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create .brainiak dir: {}", e))?;
    }
    std::fs::write(&path, name).map_err(|e| format!("Failed to write active profile: {}", e))?;
    Ok(())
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
    // Handle -v / --version before clap (no subcommand required)
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args
            .first()
            .map(|s| s == "-v" || s == "--version")
            .unwrap_or(false)
        {
            const RELEASE: &str = env!("BRAINIAK_RELEASE");
            const BUILD: &str = env!("BRAINIAK_BUILD");
            const BUILT_AT: &str = env!("BRAINIAK_BUILT_AT");
            let dev = args
                .get(1)
                .map(|s| s == "--dev" || s == "-d")
                .unwrap_or(false);
            if dev {
                println!("brainiak {RELEASE}+dev.{BUILD}  (built {BUILT_AT})");
            } else {
                println!("brainiak {RELEASE}");
            }
            return Ok(());
        }
    }
    let cli = Cli::parse();
    let base = brainiak_home()?;
    ensure_layout(&base)?;
    let db_path = base.join("auth.db");
    let storage = Storage::open(db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?)?;

    match cli.command {
        Commands::Init {
            password,
            create_mcp,
            global_linked,
        } => {
            // ── Check if already initialized ─────────────────────────────────────
            let already_init = storage.get_config("config").ok().flatten().is_some();
            if already_init && !create_mcp {
                println!(
                    "already_initialized: Brainiak is already set up at {}",
                    base.display()
                );
                println!("  Use `brainiak api` or `brainiak dashboard` to start the server.");
                println!("  Use `brainiak init --create-mcp` to write .vscode/mcp.json here.");
                println!(
                    "  Use `brainiak init --create-mcp --global-linked` to write a PATH-relative mcp.json."
                );
                return Ok(());
            }

            // ── First-time initialization ─────────────────────────────────────────
            if !already_init {
                let cfg = AppConfig::default();
                storage.put_config("config", &toml::to_string(&cfg)?)?;

                // Password is optional — can be set later via the dashboard.
                if let Some(ref pwd) = password {
                    let hash = hash_password(pwd)?;
                    let mut recovery_bytes = [0u8; 32];
                    rand::rng().fill_bytes(&mut recovery_bytes);
                    let recovery_key: String =
                        recovery_bytes.iter().map(|b| format!("{b:02x}")).collect();
                    storage.upsert_user(&hash, &recovery_key)?;
                    println!("recovery_key:{recovery_key}");
                    println!(
                        "IMPORTANT: store this recovery key safely — it cannot be recovered later."
                    );
                } else {
                    println!(
                        "no_password_set: you can configure a master password later via the dashboard"
                    );
                }
                println!("Brainiak initialized at {}", base.display());

                // ── Opt-in crash reporting prompt ─────────────────────────────
                // Default is disabled. The user decides interactively (skipped
                // when stdin is not a TTY, e.g. scripted installs).
                if !storage.get_telemetry_enabled().unwrap_or(false)
                    && std::io::IsTerminal::is_terminal(&std::io::stdin())
                {
                    println!();
                    println!("Help improve Brainiak (optional):");
                    println!("  Send anonymous crash reports (panics + gateway errors) with");
                    println!("  OS version, CPU model, RAM and Brainiak version. Never memory");
                    println!("  content, workspace files, or API keys. Disabled by default.");
                    print!("  Enable crash reporting? [y/N] ");
                    use std::io::Write;
                    std::io::stdout().flush().ok();
                    let mut answer = String::new();
                    if std::io::stdin().read_line(&mut answer).is_ok()
                        && matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
                    {
                        storage.set_telemetry_enabled(true)?;
                        brainiak_telemetry::crash::set_crash_reporting_enabled(true);
                        println!("telemetry: enabled — thank you for improving Brainiak!");
                    } else {
                        println!(
                            "telemetry: disabled (change later with `brainiak telemetry --enabled true`)"
                        );
                    }
                }
            }

            // ── Optional: write .vscode/mcp.json in CWD ──────────────────────────
            if create_mcp {
                let command_value: serde_json::Value = if global_linked {
                    // PATH-relative — mirrors what this repo ships; works for anyone
                    // who has `brainiak` on their PATH after `cargo install`.
                    serde_json::json!("brainiak")
                } else {
                    // Absolute path of the running binary — guaranteed to work even
                    // when brainiak is not on the system PATH.
                    let exe_path = std::env::current_exe()
                        .unwrap_or_else(|_| std::path::PathBuf::from("brainiak"));
                    serde_json::json!(exe_path.to_string_lossy())
                };

                let brainiak_entry = serde_json::json!({
                    "type": "stdio",
                    "command": command_value,
                    "args": ["mcp", "start"]
                });

                let vscode_dir = std::env::current_dir()?.join(".vscode");
                fs::create_dir_all(&vscode_dir)?;
                let mcp_cfg_path = vscode_dir.join("mcp.json");

                let needs_write = if mcp_cfg_path.exists() {
                    let existing = fs::read_to_string(&mcp_cfg_path).unwrap_or_default();
                    let mut obj: serde_json::Value = serde_json::from_str(&existing)
                        .unwrap_or_else(|_| serde_json::json!({"servers": {}}));
                    if obj["servers"]
                        .as_object()
                        .map(|s| !s.contains_key("brainiak"))
                        .unwrap_or(true)
                    {
                        obj["servers"]["brainiak"] = brainiak_entry.clone();
                        fs::write(&mcp_cfg_path, serde_json::to_vec_pretty(&obj)?)?;
                        println!("mcp_config_updated:{}", mcp_cfg_path.display());
                    } else {
                        println!("mcp_config_ok:{}", mcp_cfg_path.display());
                    }
                    false
                } else {
                    true
                };
                if needs_write {
                    let mcp_json = serde_json::json!({ "servers": { "brainiak": brainiak_entry } });
                    fs::write(&mcp_cfg_path, serde_json::to_vec_pretty(&mcp_json)?)?;
                    println!("mcp_config_written:{}", mcp_cfg_path.display());
                }

                // Remove legacy "mcp" key from settings.json if present.
                let ws_settings_path = std::env::current_dir()?
                    .join(".vscode")
                    .join("settings.json");
                if ws_settings_path.exists() {
                    let raw = fs::read_to_string(&ws_settings_path).unwrap_or_default();
                    if raw.contains("\"mcp\"")
                        && let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&raw)
                        && v.as_object_mut()
                            .map(|o| o.remove("mcp").is_some())
                            .unwrap_or(false)
                    {
                        fs::write(&ws_settings_path, serde_json::to_vec_pretty(&v)?)?;
                        println!(
                            "mcp_legacy_removed_from_settings:{}",
                            ws_settings_path.display()
                        );
                    }
                }
            }
        }
        Commands::Login { password } => {
            match storage.get_user_hash()? {
                None => {
                    // No password has been configured — treat as open access.
                    println!("login_ok");
                }
                Some(hash) => {
                    let pwd = password.ok_or_else(|| {
                        anyhow!("a password was configured: supply it with --password <pwd>")
                    })?;
                    let ok = verify_password(&pwd, &hash)?;
                    println!("{}", if ok { "login_ok" } else { "login_failed" });
                }
            }
        }
        Commands::Workspace { command } => match command {
            WorkspaceCommands::Create {
                id,
                path,
                storage: storage_mode,
                runtime,
            } => {
                // Safety check: warn if user is creating a workspace from a project directory
                if let Some(warning) = detect_project_workspace_confusion(&id, &path) {
                    eprintln!("{warning}");
                    eprintln!("If you are sure this is a workspace, run with --force to bypass.");
                    // For now we still allow creation but loudly warn.
                    // In a stricter mode this could return Err.
                }
                let workspace = Workspace {
                    id: id.clone(),
                    name: id.clone(),
                    roots: path,
                    storage_mode: parse_storage(&storage_mode),
                    runtime_mode: parse_runtime(&runtime),
                    created_at: Utc::now(),
                };
                storage.create_workspace(&workspace)?;
                let ws_dir = base.join("workspaces").join(&id);
                fs::create_dir_all(ws_dir)?;
                println!("workspace_created:{id}");
            }
            WorkspaceCommands::AddPath { id, path } => {
                let all = storage.list_workspaces()?;
                let mut ws = all
                    .into_iter()
                    .find(|w| w.id == id)
                    .ok_or_else(|| anyhow!("workspace '{}' not found", id))?;
                let added: Vec<_> = path
                    .iter()
                    .filter(|p| !ws.roots.contains(p))
                    .cloned()
                    .collect();
                ws.roots.extend(added.iter().cloned());
                storage.create_workspace(&ws)?;
                println!("workspace_updated:{id} roots:{}", ws.roots.join(","));
            }
            WorkspaceCommands::Delete { id, force } => {
                let all = storage.list_workspaces()?;
                if !all.iter().any(|w| w.id == id) {
                    return Err(anyhow!("workspace '{}' not found", id));
                }
                if !force {
                    println!(
                        "This will permanently delete workspace '{id}' and all its local data."
                    );
                    println!("Re-run with --force to confirm.");
                    return Ok(());
                }
                storage.delete_workspace(&id)?;
                let ws_dir = base.join("workspaces").join(&id);
                if ws_dir.exists() {
                    fs::remove_dir_all(&ws_dir)?;
                }
                println!("workspace_deleted:{id}");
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
                }
                storage.set_workspace_mode(&id, mode)?;
                println!("workspace_mode_updated:{id}");
            }
        },
        Commands::Mcp { command } => {
            let clients_path = base.join("mcp_clients.json");
            match command {
                McpCommands::Start {
                    transport,
                    port,
                    api_key,
                    mode,
                } => {
                    storage.put_config("mcp_status", "running")?;
                    let base_str = base.to_str().ok_or_else(|| anyhow!("invalid base dir"))?;
                    match transport.as_str() {
                        "http" => {
                            // Resolve api_key from env:VAR if needed.
                            // SEC: a missing env var must abort — silently falling back
                            // to the literal "env:VARNAME" string used it as the bearer key.
                            let resolved_key = api_key
                                .as_deref()
                                .map(|k| {
                                    if let Some(var) = k.strip_prefix("env:") {
                                        std::env::var(var).map_err(|_| {
                                            anyhow!(
                                                "environment variable '{var}' (from '{k}') is not set"
                                            )
                                        })
                                    } else {
                                        Ok(k.to_string())
                                    }
                                })
                                .transpose()?;
                            let auth_mode = brainiak_core::AuthMode::resolve(
                                Some(mode.as_str()),
                                std::env::var("BRAINIAK_MODE").ok().as_deref(),
                            );
                            // In Online mode, BRAINIAK_MCP_TOKEN is mandatory.
                            if auth_mode == brainiak_core::AuthMode::Online
                                && resolved_key.is_none()
                                && std::env::var("BRAINIAK_MCP_TOKEN").is_err()
                            {
                                return Err(anyhow!(
                                    "AuthMode::Online requires an API key.\n\
                                     Set --api-key or the BRAINIAK_MCP_TOKEN environment variable."
                                ));
                            }
                            let base_owned = base_str.to_string();
                            let rt = tokio::runtime::Runtime::new()?;
                            rt.block_on(brainiak_mcp::serve_http(
                                port,
                                resolved_key,
                                base_owned,
                                auth_mode,
                            ))?;
                        }
                        _ => {
                            // Default: stdio (LSP-style Content-Length framed JSON-RPC 2.0)
                            // Ensure BRAINIAK_MCP_TOKEN is set for the internal HTTP backend
                            if std::env::var("BRAINIAK_MCP_TOKEN").is_err() {
                                let default_token = uuid::Uuid::new_v4().to_string();
                                // SAFETY: This runs at startup before any threads that read
                                // BRAINIAK_MCP_TOKEN are spawned.
                                unsafe {
                                    std::env::set_var("BRAINIAK_MCP_TOKEN", &default_token);
                                }
                            }
                            brainiak_mcp::serve_stdio(base_str)?;
                        }
                    }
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
                    project_id: None,
                    tool: "prepare_context_pack".to_string(),
                    args: serde_json::json!({"task": task, "memory_path": memory_path}),
                    request_id: "cli".to_string(),
                };
                let response = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&request, Arc::new(index)))?;
                println!("{}", serde_json::to_string_pretty(&response.data)?);
            }
            ContextCommands::SearchMemory { workspace, query } => {
                let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                let raw = fs::read_to_string(idx_path)?;
                let value: serde_json::Value = serde_json::from_str(&raw)?;
                let index = serde_json::from_value(value["index"].clone())?;
                let memory_path = base.join("workspaces").join(&workspace).join("memory.json");
                let request = brainiak_core::ToolRequest {
                    workspace_id: workspace,
                    project_id: None,
                    tool: "search_workspace_memory".to_string(),
                    args: serde_json::json!({"query": query, "memory_path": memory_path}),
                    request_id: "cli".to_string(),
                };
                let response = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&request, Arc::new(index)))?;
                println!("{}", serde_json::to_string_pretty(&response.data)?);
            }
            ContextCommands::SearchGlobal { query } => {
                let index = brainiak_indexer::IndexOutput::default();
                let global_memory = base.join("global").join("memory.json");
                let request = brainiak_core::ToolRequest {
                    workspace_id: "global".to_string(),
                    project_id: None,
                    tool: "search_global_knowledge".to_string(),
                    args: serde_json::json!({"query": query, "global_memory_path": global_memory.to_string_lossy()}),
                    request_id: "cli".to_string(),
                };
                let response = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&request, Arc::new(index)))?;
                println!("{}", serde_json::to_string_pretty(&response.data)?);
            }
            ContextCommands::PreviewPatch { workspace, patch } => {
                let index = brainiak_indexer::IndexOutput::default();
                let request = brainiak_core::ToolRequest {
                    workspace_id: workspace,
                    project_id: None,
                    tool: "preview_patch".to_string(),
                    args: serde_json::json!({"patch": patch}),
                    request_id: "cli".to_string(),
                };
                let response = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&request, Arc::new(index)))?;
                println!("{}", serde_json::to_string_pretty(&response.data)?);
            }
        },
        Commands::Backup { command } => {
            let backup_dir = base.join("backups");
            fs::create_dir_all(&backup_dir)?;
            let db_path_str = db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?;
            // Key file lives outside SQLite — one 32-byte random key per device.
            let key_path = base.join("secrets").join("backup.key");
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
                    let provider = storage
                        .get_config("backup_provider")?
                        .unwrap_or_else(|| "none".to_string());
                    if provider == "none" {
                        println!("backup_test:not_configured");
                        println!("Run: brainiak backup setup --provider <name>");
                        return Ok(());
                    }
                    // Verify the backup key exists and that encrypt/decrypt round-trips cleanly.
                    let key = load_or_create_backup_key(&key_path)?;
                    let nonce = generate_nonce();
                    let probe = b"brainiak-backup-probe";
                    let (manifest, encrypted) =
                        create_backup_payload("__probe__", probe, &key, &nonce)?;
                    let restored = restore_with_manifest(&manifest, &encrypted, &key)?;
                    if restored.as_slice() == probe.as_slice() {
                        println!("backup_test:ok provider:{provider} encryption:ok");
                    } else {
                        println!("backup_test:failed reason:encryption_roundtrip_mismatch");
                    }
                }
                BackupCommands::Run { workspace } => {
                    // Load or create the device backup key.
                    let key = load_or_create_backup_key(&key_path)?;
                    let nonce = generate_nonce();
                    // Serialize the full memory graph FROM SQLite (episodes + facts + events).
                    let memory_graph = brainiak_memory::load_graph_db(db_path_str, &workspace)?;
                    let payload = serde_json::to_vec(&memory_graph)?;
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
                    let ep_count = memory_graph.episodes.len();
                    let fact_count = memory_graph.facts.len();
                    let ev_count = memory_graph.raw_events.len();
                    println!(
                        "backup_created:{} episodes:{ep_count} facts:{fact_count} events:{ev_count}",
                        manifest.id
                    );
                }
                BackupCommands::Restore { workspace } => {
                    let key = load_or_create_backup_key(&key_path)?;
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
                    let raw = restore_with_manifest(&manifest, &encrypted, &key)?;
                    // --- Re-insert into SQLite ---
                    let graph: brainiak_memory::MemoryGraph =
                        serde_json::from_slice(&raw).unwrap_or_default();
                    let mut ep_count = 0usize;
                    let mut fact_count = 0usize;
                    let mut ev_count = 0usize;
                    for ep in &graph.episodes {
                        if brainiak_memory::create_episode_db(
                            db_path_str,
                            &workspace,
                            &ep.title,
                            &ep.summary,
                            ep.themes.clone(),
                            &ep.sensitivity,
                        )
                        .is_ok()
                        {
                            ep_count += 1;
                        }
                    }
                    for fact in &graph.facts {
                        if brainiak_memory::add_fact_db(
                            db_path_str,
                            &workspace,
                            None,
                            &fact.fact,
                            fact.themes.clone(),
                            &fact.category,
                            fact.language.as_deref(),
                            fact.tags.clone(),
                            fact.confidence as f64,
                            &fact.sensitivity,
                            None,
                            None,
                        )
                        .is_ok()
                        {
                            fact_count += 1;
                        }
                    }
                    for ev in &graph.raw_events {
                        if brainiak_memory::record_event_db(
                            db_path_str,
                            &workspace,
                            None,
                            &ev.event_type,
                            &ev.source,
                            ev.payload.clone(),
                            &ev.sensitivity,
                        )
                        .is_ok()
                        {
                            ev_count += 1;
                        }
                    }
                    // Also write the flat-file fallback for legacy paths.
                    let target = base.join("workspaces").join(&workspace).join("memory.json");
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let _ = fs::write(target, &raw);
                    println!(
                        "backup_restored episodes:{ep_count} facts:{fact_count} events:{ev_count}"
                    );
                }
                BackupCommands::List => {
                    let mut entries: Vec<_> = fs::read_dir(&backup_dir)?
                        .filter_map(|e| e.ok())
                        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                        .collect();
                    entries.sort_by_key(|e| e.file_name());
                    if entries.is_empty() {
                        println!("no_backups");
                        return Ok(());
                    }
                    println!(
                        "{:<36}  {:<20}  {:>8}  workspace",
                        "id", "created_at", "size"
                    );
                    println!("{}", "-".repeat(80));
                    for entry in entries {
                        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                        let raw = fs::read_to_string(entry.path()).unwrap_or_default();
                        let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                        let bid = v
                            .pointer("/manifest/id")
                            .and_then(|x| x.as_str())
                            .unwrap_or("?");
                        let ws = v
                            .pointer("/manifest/workspace_id")
                            .and_then(|x| x.as_str())
                            .unwrap_or("?");
                        let ts = v
                            .pointer("/manifest/created_at")
                            .and_then(|x| x.as_str())
                            .unwrap_or("?");
                        println!(
                            "{:<36}  {:<20}  {:>6}KB  {}",
                            bid,
                            &ts[..ts.len().min(19)],
                            size / 1024,
                            ws
                        );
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
                    println!("known_profiles:{}", known_profiles().join(","));
                    println!();
                    println!(
                        "Usage: brainiak subagent create <profile> --provider <provider> --workspace <ws> [--install] [--global]"
                    );
                }
                SubagentCommands::Create {
                    profile,
                    provider,
                    workspace,
                    model_strategy,
                    install,
                    global,
                } => {
                    let strategy = match model_strategy.as_str() {
                        "prefer-low-cost" => ModelStrategy::PreferLowCost,
                        "prefer-balanced" => ModelStrategy::PreferBalanced,
                        "prefer-best" => ModelStrategy::PreferBest,
                        "manual" => ModelStrategy::Manual,
                        _ => ModelStrategy::PreferFreeOrIncluded,
                    };
                    let generated = if global {
                        generate_profile_global(&profile, &provider, &workspace, strategy)
                    } else {
                        generate_profile(&profile, &provider, &workspace, strategy)
                    };
                    let out = dir.join(format!("{}.json", generated.id));
                    save_profile(
                        out.to_str()
                            .ok_or_else(|| anyhow!("invalid profile path"))?,
                        &generated,
                    )?;
                    if install {
                        let install_base: std::path::PathBuf = if global {
                            dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."))
                        } else {
                            let ws_roots = storage.list_workspaces()?;
                            let ws_root = ws_roots
                                .iter()
                                .find(|w| w.id == workspace)
                                .and_then(|w| w.roots.first().cloned())
                                .unwrap_or_else(|| ".".to_string());
                            std::path::PathBuf::from(ws_root)
                        };
                        let installed = install_profile(&generated, &install_base, false)?;
                        println!(
                            "subagent_installed:{} scope:{} files:{}",
                            generated.id,
                            if global { "global" } else { "project" },
                            installed.join(",")
                        );
                    } else {
                        println!(
                            "subagent_created:{} scope:{}",
                            generated.id,
                            if matches!(generated.scope, InstallScope::Global) {
                                "global"
                            } else {
                                "project"
                            }
                        );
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
                    if !path.exists() {
                        println!("subagent_test:missing id:{id}");
                        println!("Run: brainiak subagent list  (to see known profile IDs)");
                        return Ok(());
                    }
                    let raw = fs::read(&path)?;
                    match serde_json::from_slice::<brainiak_subagents::SubagentProfile>(&raw) {
                        Err(e) => println!("subagent_test:invalid_json error:{e}"),
                        Ok(profile) => {
                            println!("[ok] file: {}", path.display());
                            println!("[ok] id: {}", profile.id);
                            println!("[ok] profile: {}", profile.profile);
                            println!("[ok] provider: {}", profile.provider);
                            println!("[ok] workspace: {}", profile.workspace);
                            println!("[ok] permissions: {}", profile.permissions.join(", "));
                            println!("[ok] tools_allowed: {}", profile.tools_allowed.join(", "));
                            if !profile.tools_denied.is_empty() {
                                println!("[ok] tools_denied: {}", profile.tools_denied.join(", "));
                            }
                            println!("[ok] generated_files: {}", profile.generated_files.len());
                            for gf in &profile.generated_files {
                                println!("       - {}", gf.path);
                            }
                            println!("subagent_test:ok");
                        }
                    }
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
            let _session = sessions.create();
            let clients_path = base.join("mcp_clients.json");
            match command {
                SecurityCommands::Sessions => {
                    // SessionStore is in-process only; show global policy and MCP client registrations.
                    let clients_raw =
                        fs::read_to_string(&clients_path).unwrap_or_else(|_| "[]".to_string());
                    let clients: Vec<String> =
                        serde_json::from_str(&clients_raw).unwrap_or_default();
                    println!("registered_mcp_clients: {}", clients.len());
                    for c in &clients {
                        println!("  - {c}");
                    }
                    println!();
                    println!("security_policy:");
                    println!("  level 0-1: allow");
                    println!("  level 2:   ask");
                    println!("  level 3:   allowlist required");
                    println!("  level 4:   ask / deny");
                    println!("  level 5:   deny");
                    println!();
                    println!("note: sessions are in-process only — no persistent session store.");
                    println!(
                        "      Use 'brainiak audit list --workspace <id>' to review activity."
                    );
                }
                SecurityCommands::Unlock {
                    session_id,
                    minutes,
                } => match sessions.unlock_sensitive(&session_id, minutes) {
                    Ok(_) => println!(
                        "sensitive_unlocked:ok session:{session_id} duration_minutes:{minutes}"
                    ),
                    Err(e) => println!("sensitive_unlock:failed session:{session_id} reason:{e}"),
                },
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
                        println!(
                            "Then list available models: brainiak model models --id my_provider"
                        );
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
                    stream,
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
                        let handle =
                            rt2.spawn(async move { client.stream_chat(request, tx).await });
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
                        "Brainiak model catalog — revision {}",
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
                                    println!(
                                        "    sha256: record at download time (see setup hint)"
                                    );
                                }
                            }
                            if let Some(hint) = &recipe.setup_hint {
                                println!("    setup: {hint}");
                            }
                        }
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
                AgentCommands::List { workspace } => {
                    let agents = load_agents(&agents_dir);
                    let filtered: Vec<_> = if let Some(ref ws) = workspace {
                        agents
                            .into_iter()
                            .filter(|a| a.workspace_id == *ws)
                            .collect()
                    } else {
                        agents
                    };
                    for a in &filtered {
                        println!(
                            "{} ({}) ws={} provider={} model={}",
                            a.id, a.role, a.workspace_id, a.model_provider_id, a.model_id
                        );
                    }
                    if filtered.is_empty() {
                        if workspace.is_some() {
                            println!("no_agents_for_workspace");
                        } else {
                            println!("no_agents");
                            println!(
                                "Create one with: brainiak agent create --workspace <ws> --role <role> --provider <provider> --model <model>"
                            );
                        }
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
                    max_steps,
                } => {
                    let agents = load_agents(&agents_dir);
                    let mut profile = agents
                        .into_iter()
                        .find(|a| a.id == id || a.id.starts_with(&id))
                        .ok_or_else(|| anyhow!("agent '{}' not found", id))?;

                    // Apply CLI override for max_steps
                    if let Some(ms) = max_steps {
                        profile.max_steps = ms;
                    }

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
                    let client: std::sync::Arc<dyn brainiak_models::ModelClient> =
                        std::sync::Arc::from(brainiak_models::create_client(prov_config)?);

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
                    let started_at = chrono::Utc::now().to_rfc3339();
                    let result = rt.block_on(run_managed_agent(
                        &profile,
                        &task,
                        &index,
                        &policy,
                        client,
                        &workspace_root,
                    ))?;
                    let finished_at = chrono::Utc::now().to_rfc3339();
                    // Persist run history to SQLite.
                    let run_id = format!("run_{}", uuid::Uuid::new_v4());
                    let stored_run = brainiak_storage::StoredAgentRun {
                        id: run_id,
                        agent_id: result.agent_id.clone(),
                        workspace_id: result.workspace_id.clone(),
                        task: result.task.clone(),
                        steps_json: serde_json::to_string(&result.steps)
                            .unwrap_or_else(|_| "[]".to_string()),
                        final_response: result.final_response.clone(),
                        success: result.success,
                        error: result.error.clone(),
                        started_at,
                        finished_at,
                    };
                    let _ = storage.save_agent_run(&stored_run);
                    println!("{}", serde_json::to_string_pretty(&result)?);
                }
                AgentCommands::RunHistory { workspace, limit } => {
                    let runs = storage.list_agent_runs(&workspace, limit)?;
                    if runs.is_empty() {
                        println!("no_runs");
                    } else {
                        println!(
                            "{:<36}  {:<36}  {:<7}  {:<19}  task",
                            "run_id", "agent_id", "success", "finished_at"
                        );
                        println!("{}", "-".repeat(100));
                        for r in &runs {
                            let ts = &r.finished_at[..r.finished_at.len().min(19)];
                            let task_preview = if r.task.len() > 40 {
                                format!("{}…", &r.task[..39])
                            } else {
                                r.task.clone()
                            };
                            println!(
                                "{:<36}  {:<36}  {:<7}  {:<19}  {}",
                                r.id, r.agent_id, r.success, ts, task_preview
                            );
                        }
                    }
                }
            }
        }
        Commands::Memory { command } => {
            let db_path_str = db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?;
            match command {
                MemoryCommands::List { workspace, limit } => {
                    let results =
                        search_workspace_memory_unified(db_path_str, &workspace, "", limit)?;
                    if results.is_empty() {
                        println!("no_episodes");
                    } else {
                        for ep in &results {
                            println!("ep:{} title:{} summary:{}", ep.id, ep.title, ep.summary);
                        }
                    }
                }
                MemoryCommands::Search {
                    workspace,
                    query,
                    limit,
                } => {
                    let results =
                        search_workspace_memory_unified(db_path_str, &workspace, &query, limit)?;
                    if results.is_empty() {
                        println!("no_results");
                    } else {
                        for (i, ep) in results.iter().enumerate() {
                            println!(
                                "[{}] ep:{} title:{} summary:{}",
                                i + 1,
                                ep.id,
                                ep.title,
                                ep.summary
                            );
                        }
                    }
                }
                MemoryCommands::AddEvent {
                    workspace,
                    event_type,
                    payload,
                    payload_file,
                    sensitivity,
                } => {
                    let payload_str = if let Some(path) = payload_file {
                        std::fs::read_to_string(&path)
                            .map_err(|e| anyhow!("failed to read payload file '{}': {}", path, e))?
                    } else if payload.is_empty() {
                        return Err(anyhow!("--payload or --payload-file is required"));
                    } else {
                        payload
                    };
                    let val: serde_json::Value = serde_json::from_str(&payload_str)
                        .unwrap_or_else(|_| serde_json::json!({"raw": payload_str}));
                    let id = record_event_db(
                        db_path_str,
                        &workspace,
                        None,
                        &event_type,
                        "cli",
                        val,
                        &sensitivity,
                    )?;
                    println!("event_created:{id}");
                }
                MemoryCommands::AddEpisode {
                    workspace,
                    title,
                    summary,
                    themes,
                    sensitivity,
                } => {
                    let id = create_episode_db(
                        db_path_str,
                        &workspace,
                        &title,
                        &summary,
                        themes,
                        &sensitivity,
                    )?;
                    println!("episode_created:{id}");
                }
                MemoryCommands::AddFact {
                    workspace,
                    fact,
                    themes,
                    confidence,
                } => {
                    let id = add_fact_db(
                        db_path_str,
                        &workspace,
                        None,
                        &fact,
                        themes,
                        "general",
                        None,
                        vec![],
                        confidence,
                        "low",
                        None,
                        None,
                    )?;
                    println!("fact_created:{id}");
                }
            }
        }
        Commands::Graph { command } => {
            let db_path_str = db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?;
            match command {
                GraphCommands::Build { workspace } => {
                    let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                    let raw = fs::read_to_string(&idx_path).unwrap_or_else(|_| "{}".to_string());
                    let v: serde_json::Value = serde_json::from_str(&raw)?;
                    let index: brainiak_indexer::IndexOutput =
                        serde_json::from_value(v["index"].clone()).unwrap_or_default();
                    let memory = load_graph_db(db_path_str, &workspace)?;
                    let graph = build_workspace_graph(&workspace, &index, &memory);
                    println!(
                        "graph_built workspace:{workspace} nodes:{} edges:{}",
                        graph.nodes.len(),
                        graph.edges.len()
                    );
                    // Persist graph to SQLite so the REST API can serve it.
                    let storage = Storage::open(db_path_str)?;
                    let mut persisted_nodes = 0usize;
                    let mut persisted_edges = 0usize;
                    for node in &graph.nodes {
                        let stored = StoredGraphNode {
                            id: node.id.clone(),
                            workspace_id: node.workspace_id.clone(),
                            kind: format!("{:?}", node.kind).to_lowercase(),
                            label: node.label.clone(),
                            path: node.path.clone(),
                            evidence_level: format!("{:?}", node.evidence_level).to_lowercase(),
                            metadata_json: node.metadata.to_string(),
                            updated_at: chrono::Utc::now().to_rfc3339(),
                        };
                        if storage.upsert_graph_node(&stored).is_ok() {
                            persisted_nodes += 1;
                        }
                    }
                    for edge in &graph.edges {
                        let stored = StoredGraphEdge {
                            id: edge.id.clone(),
                            workspace_id: edge.workspace_id.clone(),
                            source_id: edge.source_id.clone(),
                            target_id: edge.target_id.clone(),
                            kind: format!("{:?}", edge.kind).to_lowercase(),
                            weight: edge.weight,
                            metadata_json: edge.metadata.to_string(),
                            created_at: chrono::Utc::now().to_rfc3339(),
                        };
                        if storage.upsert_graph_edge(&stored).is_ok() {
                            persisted_edges += 1;
                        }
                    }
                    println!("graph_persisted nodes:{persisted_nodes} edges:{persisted_edges}");
                }
                GraphCommands::Show { workspace } => {
                    let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                    let raw = fs::read_to_string(&idx_path).unwrap_or_else(|_| "{}".to_string());
                    let v: serde_json::Value = serde_json::from_str(&raw)?;
                    let index: brainiak_indexer::IndexOutput =
                        serde_json::from_value(v["index"].clone()).unwrap_or_default();
                    let memory = load_graph_db(db_path_str, &workspace)?;
                    let graph = build_workspace_graph(&workspace, &index, &memory);
                    let report = generate_agent_report(&graph);
                    println!("{report}");
                }
                GraphCommands::Export { workspace } => {
                    let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                    let raw = fs::read_to_string(&idx_path).unwrap_or_else(|_| "{}".to_string());
                    let v: serde_json::Value = serde_json::from_str(&raw)?;
                    let index: brainiak_indexer::IndexOutput =
                        serde_json::from_value(v["index"].clone()).unwrap_or_default();
                    let memory = load_graph_db(db_path_str, &workspace)?;
                    let graph = build_workspace_graph(&workspace, &index, &memory);
                    let json = export_graph_json(&graph);
                    println!("{}", serde_json::to_string_pretty(&json)?);
                }
                GraphCommands::GodNodes { workspace, limit } => {
                    let idx_path = base.join("workspaces").join(&workspace).join("index.json");
                    let raw = fs::read_to_string(&idx_path).unwrap_or_else(|_| "{}".to_string());
                    let v: serde_json::Value = serde_json::from_str(&raw)?;
                    let index: brainiak_indexer::IndexOutput =
                        serde_json::from_value(v["index"].clone()).unwrap_or_default();
                    let memory = load_graph_db(db_path_str, &workspace)?;
                    let graph = build_workspace_graph(&workspace, &index, &memory);
                    let nodes = find_god_nodes(&graph, limit);
                    if nodes.is_empty() {
                        println!("no_god_nodes");
                    } else {
                        // Compute edge counts manually from graph edges
                        let mut counts: std::collections::HashMap<&str, usize> =
                            std::collections::HashMap::new();
                        for e in &graph.edges {
                            *counts.entry(e.source_id.as_str()).or_insert(0) += 1;
                            *counts.entry(e.target_id.as_str()).or_insert(0) += 1;
                        }
                        println!("{:<36}  {:>6}  label", "id", "edges");
                        println!("{}", "-".repeat(60));
                        for n in nodes {
                            let ec = counts.get(n.id.as_str()).copied().unwrap_or(0);
                            println!("{:<36}  {:>6}  {}", n.id, ec, n.label);
                        }
                    }
                }
            }
        }
        Commands::Policy { command } => {
            match command {
                PolicyCommands::Show { workspace } => {
                    let json = storage.load_workspace_policy(&workspace)?;
                    match json {
                        None => println!("no_policy_set — using defaults"),
                        Some(j) => {
                            let v: serde_json::Value = serde_json::from_str(&j)?;
                            println!("{}", serde_json::to_string_pretty(&v)?);
                        }
                    }
                }
                PolicyCommands::Set { workspace, preset } => {
                    let preset_enum = match preset.to_lowercase().as_str() {
                        "personal" => brainiak_policy::PolicyPreset::Personal,
                        "team" => brainiak_policy::PolicyPreset::Team,
                        "company-strict" => brainiak_policy::PolicyPreset::CompanyStrict,
                        other => {
                            return Err(anyhow!(
                                "unknown preset '{}' — valid: personal, team, company-strict",
                                other
                            ));
                        }
                    };
                    let policy = WorkspacePolicy {
                        workspace_id: workspace.clone(),
                        preset: preset_enum,
                        ..Default::default()
                    };
                    let json = serde_json::to_string(&policy)?;
                    storage.save_workspace_policy(&workspace, &json)?;
                    println!("policy_set:{workspace} preset:{preset}");
                }
                PolicyCommands::AllowTool { workspace, tool } => {
                    let raw = storage
                        .load_workspace_policy(&workspace)?
                        .unwrap_or_else(|| {
                            serde_json::to_string(&WorkspacePolicy {
                                workspace_id: workspace.clone(),
                                ..Default::default()
                            })
                            .unwrap()
                        });
                    let mut policy: WorkspacePolicy = serde_json::from_str(&raw)?;
                    if !policy.tool_allowlist.contains(&tool) {
                        policy.tool_allowlist.push(tool.clone());
                    }
                    policy.tool_denylist.retain(|t| t != &tool);
                    storage.save_workspace_policy(&workspace, &serde_json::to_string(&policy)?)?;
                    println!("tool_allowed:{tool}");
                }
                PolicyCommands::DenyTool { workspace, tool } => {
                    let raw = storage
                        .load_workspace_policy(&workspace)?
                        .unwrap_or_else(|| {
                            serde_json::to_string(&WorkspacePolicy {
                                workspace_id: workspace.clone(),
                                ..Default::default()
                            })
                            .unwrap()
                        });
                    let mut policy: WorkspacePolicy = serde_json::from_str(&raw)?;
                    if !policy.tool_denylist.contains(&tool) {
                        policy.tool_denylist.push(tool.clone());
                    }
                    policy.tool_allowlist.retain(|t| t != &tool);
                    storage.save_workspace_policy(&workspace, &serde_json::to_string(&policy)?)?;
                    println!("tool_denied:{tool}");
                }
                PolicyCommands::AllowProvider {
                    workspace,
                    provider,
                } => {
                    let raw = storage
                        .load_workspace_policy(&workspace)?
                        .unwrap_or_else(|| {
                            serde_json::to_string(&WorkspacePolicy {
                                workspace_id: workspace.clone(),
                                ..Default::default()
                            })
                            .unwrap()
                        });
                    let mut policy: WorkspacePolicy = serde_json::from_str(&raw)?;
                    if !policy.approved_model_providers.contains(&provider) {
                        policy.approved_model_providers.push(provider.clone());
                    }
                    storage.save_workspace_policy(&workspace, &serde_json::to_string(&policy)?)?;
                    println!("provider_approved:{provider}");
                }
                PolicyCommands::Suggest { workspace } => {
                    use brainiak_policy::{AuditEventSummary, suggest_policy_updates};

                    // Load policy (or default).
                    let raw = storage
                        .load_workspace_policy(&workspace)?
                        .unwrap_or_else(|| {
                            serde_json::to_string(&WorkspacePolicy {
                                workspace_id: workspace.clone(),
                                ..Default::default()
                            })
                            .unwrap()
                        });
                    let policy: WorkspacePolicy = serde_json::from_str(&raw)?;

                    // Load recent audit events and aggregate into summaries.
                    let events = storage.list_audit_events(&workspace, 500)?;
                    let mut agg: std::collections::HashMap<(String, String, String), usize> =
                        std::collections::HashMap::new();
                    for ev in &events {
                        let key = (
                            ev.event_type.clone(),
                            ev.detail.clone(),
                            ev.decision.clone(),
                        );
                        *agg.entry(key).or_default() += 1;
                    }
                    let summaries: Vec<AuditEventSummary> = agg
                        .into_iter()
                        .map(
                            |((event_type, detail, decision), count)| AuditEventSummary {
                                event_type,
                                detail,
                                decision,
                                count,
                            },
                        )
                        .collect();

                    let suggestions = suggest_policy_updates(&summaries, &policy);
                    if suggestions.is_empty() {
                        println!("no_suggestions: policy looks good for workspace '{workspace}'");
                    } else {
                        println!("Policy suggestions for workspace '{workspace}':\n");
                        for (i, s) in suggestions.iter().enumerate() {
                            println!("  [{}] {} — {}", i + 1, s.kind.to_uppercase(), s.target);
                            println!("      Reason: {}", s.reason);
                            println!(
                                "      Confidence: {:.0}%  |  Current state: {}",
                                s.confidence * 100.0,
                                s.current_state
                            );
                            println!();
                        }
                    }
                }
            }
        }
        Commands::Audit { command } => match command {
            AuditCommands::List { workspace, limit } => {
                let events = storage.list_audit_events(&workspace, limit)?;
                if events.is_empty() {
                    println!("no_audit_events");
                } else {
                    println!(
                        "{:<36}  {:<20}  {:<16}  {:<16}  detail",
                        "id", "created_at", "event_type", "actor"
                    );
                    println!("{}", "-".repeat(100));
                    for ev in &events {
                        let ts = &ev.created_at;
                        let ts_short = &ts[..ts.len().min(19)];
                        println!(
                            "{:<36}  {:<20}  {:<16}  {:<16}  {}",
                            ev.id, ts_short, ev.event_type, ev.actor, ev.detail
                        );
                    }
                }
            }
            AuditCommands::Export { workspace } => {
                let events = storage.list_audit_events(&workspace, usize::MAX)?;
                let json = serde_json::to_string_pretty(&events)?;
                let out = base
                    .join("workspaces")
                    .join(&workspace)
                    .join("audit_export.json");
                fs::write(&out, &json)?;
                println!("audit_exported:{} events:{}", out.display(), events.len());
            }
        },
        Commands::Search {
            workspace,
            query,
            limit,
        } => {
            let idx_path = base.join("workspaces").join(&workspace).join("index.json");
            if !idx_path.exists() {
                println!("index_missing — run: brainiak index rebuild --workspace {workspace}");
                return Ok(());
            }
            let raw = fs::read_to_string(&idx_path)?;
            let v: serde_json::Value = serde_json::from_str(&raw)?;
            let index: brainiak_indexer::IndexOutput =
                serde_json::from_value(v["index"].clone()).unwrap_or_default();

            // Build docs from file infos + symbol names
            let mut docs: Vec<Doc> = index
                .file_infos
                .iter()
                .map(|f| Doc {
                    id: f.path.clone(),
                    text: format!("{} {}", f.path, f.language),
                })
                .collect();
            // Also add plain-path entries for files not in file_infos
            for path in &index.files {
                if !index.file_infos.iter().any(|fi| &fi.path == path) {
                    docs.push(Doc {
                        id: path.clone(),
                        text: path.clone(),
                    });
                }
            }
            for sym in &index.symbols {
                docs.push(Doc {
                    id: format!("symbol:{}", sym.name),
                    text: format!("{} {}", sym.name, sym.kind),
                });
            }

            let ranked = bm25_rank(&query, &docs);
            let top: Vec<_> = ranked.into_iter().take(limit).collect();
            if top.is_empty() {
                println!("no_results");
            } else {
                println!("{:<6}  {:.4}  id", "rank", "score");
                println!("{}", "-".repeat(80));
                for (i, (id, score)) in top.iter().enumerate() {
                    println!("{:<6}  {:.4}  {}", i + 1, score, id);
                }
            }
        }
        Commands::Api { addr, mode } => {
            // Opt-in crash reporting bootstrap (silent no-op when disabled).
            bootstrap_crash_reporting();

            let auth_mode = brainiak_core::AuthMode::resolve(
                Some(&mode),
                std::env::var("BRAINIAK_MODE").ok().as_deref(),
            );
            // If user passed a literal addr, use it; otherwise derive from mode.
            let effective_addr = if addr == "127.0.0.1:7747" {
                auth_mode.api_bind_addr(7747)
            } else {
                addr.clone()
            };
            let state = std::sync::Arc::new(AppState::new(base)?);
            println!("brainiak_api_listening:{effective_addr} mode:{mode}");
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(serve(state, &effective_addr))?;
        }
        Commands::Gateway { command } => {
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
                                    "brainiak-gateway: WARNING — failed to load policies from {policies_path}: {e}"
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
                    let home =
                        home_dir().ok_or_else(|| anyhow!("could not determine home directory"))?;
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
        }
        Commands::Dashboard { port } => {
            // ── Launch the Tauri desktop app ──────────────────────────────────
            // `brainiak dashboard` delegates to the native brainiak-desktop
            // binary. The desktop app embeds its own API server + WebView
            // dashboard, and the tray icon keeps it alive in the background.

            const DESKTOP_EXE: &str = "brainiak-desktop";

            // If it's already running, don't launch a second instance.
            // brainiak-desktop has its own single-instance guard that shows
            // the existing window when a duplicate starts.
            let mut cmd = std::process::Command::new(DESKTOP_EXE);
            cmd.arg("--port").arg(port.to_string());

            match cmd.spawn() {
                Ok(_child) => {
                    println!("brainiak: launched {DESKTOP_EXE} on port {port}");
                    // Don't wait — let brainiak-desktop run independently.
                }
                Err(e) => {
                    eprintln!(
                        "brainiak: could not start {DESKTOP_EXE} ({e}).\n\
                         Install it with: cargo install --path apps/desktop/src-tauri --bin brainiak-desktop --force\n\
                         Or run the web dashboard instead: brainiak api --addr 127.0.0.1:{port}"
                    );
                }
            }
        }
        Commands::ApiKey => {
            // Read the encrypted key (migrates legacy plaintext on first run).
            let base_dir = brainiak_home()?;
            let key = brainiak_api::load_or_create_api_key(&storage, &base_dir)?;
            println!("{key}");
        }
        Commands::Sync { command } => {
            use brainiak_sync::{SyncConfig, create_sync_provider, schema_template};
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
                                    eprintln!("warn: episode {id} already exists — skipped")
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
                                Ok(false) => eprintln!("warn: fact {id} already exists — skipped"),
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
                                Ok(false) => eprintln!("warn: event {id} already exists — skipped"),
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
        Commands::Telemetry { enabled } => match enabled {
            Some(value) => {
                storage.set_telemetry_enabled(value)?;
                brainiak_telemetry::crash::set_crash_reporting_enabled(value);
                if value {
                    println!("telemetry: enabled — thank you for improving Brainiak!");
                    println!("  Crash reports (panic + gateway 5xx errors) include OS version,");
                    println!(
                        "  CPU model, RAM and Brainiak version. Never memory content or keys."
                    );
                    if std::env::var("BRAINIAK_CRASH_ENDPOINT")
                        .unwrap_or_default()
                        .trim()
                        .is_empty()
                    {
                        println!(
                            "  note: reports activate once the backend endpoint is configured by your build/distribution."
                        );
                    }
                } else {
                    println!("telemetry: disabled — no data leaves this machine.");
                }
            }
            None => {
                let current = storage.get_telemetry_enabled()?;
                println!(
                    "telemetry: {}",
                    if current { "enabled" } else { "disabled" }
                );
                println!("  what: crash reports (panics + gateway 5xx errors)");
                println!("  payload: OS version, CPU model, RAM, Brainiak version, error message");
                println!("  never: memory content, workspace files, API keys");
                println!("  toggle: brainiak telemetry --enabled true|false");
            }
        },
        Commands::Update {
            install,
            prerelease,
        } => {
            const UPDATE_MANIFEST_URL: &str =
                "https://brainiak-landing.vercel.app/downloads/latest.json";
            let current = env!("CARGO_PKG_VERSION");

            println!("current version: {current}");
            println!("checking: {UPDATE_MANIFEST_URL}");

            let rt = tokio::runtime::Runtime::new()?;
            let manifest: serde_json::Value = match rt.block_on(async {
                let client = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(15))
                    .build()
                    .ok()?;
                let text = client
                    .get(UPDATE_MANIFEST_URL)
                    .send()
                    .await
                    .ok()?
                    .text()
                    .await
                    .ok()?;
                serde_json::from_str(&text).ok()
            }) {
                Some(m) => m,
                None => {
                    println!(
                        "update: could not fetch update manifest (offline or site unreachable)"
                    );
                    return Ok(());
                }
            };

            let latest = manifest["version"].as_str().unwrap_or_default();
            let channel = manifest["channel"].as_str().unwrap_or("stable");
            if latest.is_empty() {
                println!("update: manifest missing 'version' field");
                return Ok(());
            }
            if channel != "stable" && !prerelease {
                println!("update: latest channel is '{channel}' — use --prerelease to include");
                return Ok(());
            }

            let newer = is_version_newer(latest, current);
            if !newer {
                println!("update: you are up to date ({current})");
                return Ok(());
            }

            let exe_url = manifest["cli_exe_url"].as_str().unwrap_or_default();
            let exe_sha = manifest["cli_exe_sha256"].as_str().unwrap_or_default();
            println!("latest version:  {latest}");
            if let Some(notes) = manifest["release_notes"].as_str() {
                println!("notes: {notes}");
            }
            if !install {
                println!("update: run `brainiak update --install` to download and install");
                return Ok(());
            }
            if exe_url.is_empty() || exe_sha.len() != 64 {
                println!("update: manifest missing valid cli_exe_url/cli_exe_sha256");
                return Ok(());
            }

            // Download to temp, verify hash, replace the running binary.
            let tmp_dir = std::env::temp_dir().join("brainiak-update");
            fs::create_dir_all(&tmp_dir)?;
            let tmp_exe = tmp_dir.join("brainiak.new.exe");
            println!("downloading {exe_url} ...");
            let bytes: Vec<u8> = rt.block_on(async {
                let client = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(300))
                    .build()?;
                let resp = client.get(exe_url).send().await?;
                let status = resp.status();
                if !status.is_success() {
                    anyhow::bail!("download failed with HTTP {status}");
                }
                Ok(resp.bytes().await?.to_vec())
            })?;
            let mut hasher = sha2::Sha256::new();
            hasher.update(&bytes);
            let hash_hex = format!("{:x}", hasher.finalize());
            if !hash_hex.eq_ignore_ascii_case(exe_sha) {
                fs::remove_file(&tmp_exe).ok();
                anyhow::bail!(
                    "SHA-256 mismatch: expected {exe_sha}, got {hash_hex} — aborting update"
                );
            }
            fs::write(&tmp_exe, &bytes)?;
            println!("integrity verified ({})", format_bytes(bytes.len()));

            // Windows: cannot replace a running exe — rename current out, move new in.
            let current_exe = std::env::current_exe()?;
            let backup = current_exe.with_extension("exe.bak");
            fs::rename(&current_exe, &backup)?;
            match fs::rename(&tmp_exe, &current_exe) {
                Ok(()) => {
                    fs::remove_file(&backup).ok();
                    println!("update: installed {latest} -> {}", current_exe.display());
                    println!(
                        "update: restart any running brainiak services to use the new version"
                    );
                }
                Err(e) => {
                    // Roll back
                    fs::rename(&backup, &current_exe).ok();
                    anyhow::bail!("could not replace binary ({e}); previous version restored");
                }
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
                    certificate_pins: vec![],
                    verify_tls: true,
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
                    project_id: None,
                    tool: "record_memory_event".to_string(),
                    args: serde_json::json!({
                        "content": "smoke test ping",
                        "event_type": "smoke_test",
                        "sensitivity": "internal",
                        "db_path": base.join("auth.db").to_string_lossy().into_owned()
                    }),
                    request_id: "smoke".to_string(),
                };
                let _ = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&req, Arc::new(index)))?;
            });

            // 5. Search workspace memory via MCP tool
            check!("search workspace memory", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    project_id: None,
                    tool: "search_workspace_memory".to_string(),
                    args: serde_json::json!({
                        "query": "smoke",
                        "db_path": base.join("auth.db").to_string_lossy().into_owned()
                    }),
                    request_id: "smoke".to_string(),
                };
                let resp = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&req, Arc::new(index)))?;
                let out = resp
                    .data
                    .as_object()
                    .ok_or_else(|| anyhow!("search output not an object"))?;
                let empty_vec = vec![];
                let episodes = out
                    .get("episodes")
                    .and_then(|v| v.as_array())
                    .unwrap_or(&empty_vec);
                anyhow::ensure!(
                    !episodes.is_empty(),
                    "search_workspace_memory returned 0 episodes after recording — memory retrieval bug"
                );
                println!("       episodes_found={}", episodes.len());
            });

            // 6. MCP prepare_context_pack
            check!("mcp prepare_context_pack", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    project_id: None,
                    tool: "prepare_context_pack".to_string(),
                    args: serde_json::json!({"task": "smoke test"}),
                    request_id: "smoke".to_string(),
                };
                let _ = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&req, Arc::new(index)))?;
            });

            // 7. MCP get_workspace_orientation
            check!("mcp get_workspace_orientation", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    project_id: None,
                    tool: "get_workspace_orientation".to_string(),
                    args: serde_json::json!({}),
                    request_id: "smoke".to_string(),
                };
                let _ = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&req, Arc::new(index)))?;
            });

            // 8. Context pack shape validation
            check!("context pack shape validation", {
                let index = brainiak_indexer::IndexOutput::default();
                let req = brainiak_core::ToolRequest {
                    workspace_id: "smoke_test_ws".to_string(),
                    project_id: None,
                    tool: "prepare_context_pack".to_string(),
                    args: serde_json::json!({"task": "smoke test shape check"}),
                    request_id: "smoke-shape".to_string(),
                };
                let resp = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(handle_tool(&req, Arc::new(index)))?;
                let obj = resp
                    .data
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
            IndexCommands::Rebuild {
                workspace,
                full,
                project: _,
            } => {
                let all = storage.list_workspaces()?;
                let ws = all
                    .into_iter()
                    .find(|w| w.id == workspace)
                    .ok_or_else(|| anyhow!("workspace not found"))?;
                let roots = ws.roots.clone();
                let persistence_path = base
                    .join("workspaces")
                    .join(&workspace)
                    .join("index.manager.bin");
                let manager = IndexManager::open(&workspace, roots, Some(persistence_path), None)?;
                let job = tokio::runtime::Runtime::new()?.block_on(
                    AppService::rebuild_manager_index_with_embedding_role(
                        &storage, &workspace, &manager, None, false, full,
                    ),
                )?;
                let snapshot = manager.snapshot();
                let index = &snapshot.index;
                let out_path = base
                    .join("workspaces")
                    .join(&workspace)
                    .join("index.manager.bin");
                println!(
                    "index_rebuilt:{} files:{} symbols:{} tests:{} mode:{} revision:{}",
                    out_path.display(),
                    job.files_indexed,
                    job.symbols_found,
                    index.tests.len(),
                    if full { "full" } else { "incremental" },
                    manager.status().revision
                );
            }
            IndexCommands::Status {
                workspace,
                project: _,
            } => {
                let out_path = base
                    .join("workspaces")
                    .join(&workspace)
                    .join("index.manager.bin");
                if !out_path.exists() {
                    println!("index_missing — run: brainiak index rebuild --workspace {workspace}");
                    return Ok(());
                }
                let ws = storage
                    .list_workspaces()?
                    .into_iter()
                    .find(|candidate| candidate.id == workspace)
                    .ok_or_else(|| anyhow!("workspace not found"))?;
                let roots = ws.roots.clone();
                let manager = IndexManager::open(&workspace, roots, Some(out_path.clone()), None)?;
                let snapshot = manager.snapshot();
                let branch = ws
                    .roots
                    .first()
                    .and_then(|root| current_branch(root).ok())
                    .unwrap_or_else(|| "unknown".to_string());
                let files = snapshot.index.files.len();
                let symbols = snapshot.index.symbols.len();
                let tests = snapshot.index.tests.len();
                let size = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
                println!("workspace:  {workspace}");
                println!("branch:     {branch}");
                println!("files:      {files}");
                println!("symbols:    {symbols}");
                println!("tests:      {tests}");
                println!("index_size: {}KB", size / 1024);
            }
        },
        Commands::Project { command } => {
            let db_path = base.join("auth.db");
            let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())?;

            match command {
                ProjectCommands::Add {
                    workspace: ws,
                    id,
                    path,
                    name,
                    role,
                    repo_url,
                    package_manager,
                    framework,
                } => {
                    let label = name.clone().unwrap_or_else(|| id.clone());
                    let role_val: brainiak_core::ProjectRole =
                        match role.unwrap_or_default().as_str() {
                            "frontend" => brainiak_core::ProjectRole::Frontend,
                            "backend" => brainiak_core::ProjectRole::Backend,
                            "mobile" => brainiak_core::ProjectRole::Mobile,
                            "shared_library" => brainiak_core::ProjectRole::SharedLibrary,
                            "design_system" => brainiak_core::ProjectRole::DesignSystem,
                            "database" => brainiak_core::ProjectRole::Database,
                            "infra" => brainiak_core::ProjectRole::Infra,
                            "docs" => brainiak_core::ProjectRole::Docs,
                            "e2e_tests" => brainiak_core::ProjectRole::E2eTests,
                            _ => brainiak_core::ProjectRole::Unknown,
                        };
                    let frameworks =
                        framework.map(|f| serde_json::to_string(&vec![f]).unwrap_or_default());
                    let now = Utc::now();
                    let project = brainiak_core::Project {
                        id,
                        workspace_id: ws.clone(),
                        name: label.clone(),
                        root_path: path,
                        relative_label: label,
                        repo_url,
                        git_remote: None,
                        git_branch: None,
                        git_commit: None,
                        role: role_val,
                        language_stack_json: None,
                        frameworks_json: frameworks,
                        package_manager,
                        created_at: now,
                        updated_at: now,
                    };
                    storage.create_project(&project)?;
                    println!("project_created: id={} workspace={ws}", project.id);
                }
                ProjectCommands::List { workspace: ws } => {
                    let projects = storage.list_projects(&ws)?;
                    if projects.is_empty() {
                        println!("No projects in workspace '{ws}'.");
                    } else {
                        for p in &projects {
                            let role_str = format!("{:?}", p.role);
                            println!(
                                "{:<20} {:<20} {}  role={role_str}",
                                p.id, p.name, p.root_path
                            );
                        }
                    }
                }
                ProjectCommands::Show { workspace: _ws, id } => {
                    if let Some(p) = storage.get_project(&id)? {
                        println!("{:#?}", p);
                    } else {
                        println!("Project '{id}' not found.");
                    }
                }
                ProjectCommands::Remove { workspace: _ws, id } => {
                    storage.delete_project(&id)?;
                    println!("project_deleted: id={id}");
                }
                ProjectCommands::Update {
                    workspace: _ws,
                    id,
                    name,
                    role,
                    repo_url,
                    package_manager,
                } => {
                    if let Some(mut p) = storage.get_project(&id)? {
                        if let Some(n) = name {
                            p.name = n.clone();
                            p.relative_label = n;
                        }
                        if let Some(r) = role {
                            p.role = match r.as_str() {
                                "frontend" => brainiak_core::ProjectRole::Frontend,
                                "backend" => brainiak_core::ProjectRole::Backend,
                                "mobile" => brainiak_core::ProjectRole::Mobile,
                                "shared_library" => brainiak_core::ProjectRole::SharedLibrary,
                                "design_system" => brainiak_core::ProjectRole::DesignSystem,
                                "database" => brainiak_core::ProjectRole::Database,
                                "infra" => brainiak_core::ProjectRole::Infra,
                                "docs" => brainiak_core::ProjectRole::Docs,
                                "e2e_tests" => brainiak_core::ProjectRole::E2eTests,
                                _ => brainiak_core::ProjectRole::Unknown,
                            };
                        }
                        if let Some(u) = repo_url {
                            p.repo_url = Some(u);
                        }
                        if let Some(pm) = package_manager {
                            p.package_manager = Some(pm);
                        }
                        p.updated_at = Utc::now();
                        storage.create_project(&p)?;
                        println!("project_updated: id={}", p.id);
                    } else {
                        println!("Project '{id}' not found.");
                    }
                }
                ProjectCommands::Relation { command } => match command {
                    ProjectRelationCommands::Add {
                        workspace: ws,
                        from,
                        to,
                        r#type,
                        reason,
                    } => {
                        let rel = brainiak_core::ProjectRelation {
                            id: uuid::Uuid::new_v4().to_string(),
                            workspace_id: ws.clone(),
                            from_project_id: from,
                            to_project_id: to,
                            relation_type: r#type,
                            reason,
                            source: "user_declared".to_string(),
                            confidence: 1.0,
                            evidence_json: None,
                            created_at: Utc::now(),
                            updated_at: Utc::now(),
                        };
                        storage.save_project_relation(&rel)?;
                        println!("project_relation_created: id={}", rel.id);
                    }
                    ProjectRelationCommands::List { workspace: ws } => {
                        let rels = storage.list_project_relations(&ws)?;
                        if rels.is_empty() {
                            println!("No project relations in workspace '{ws}'.");
                        } else {
                            for r in &rels {
                                println!(
                                    "{}  {} → {}  type={}  confidence={:.2}  source={}",
                                    r.id,
                                    r.from_project_id,
                                    r.to_project_id,
                                    r.relation_type,
                                    r.confidence,
                                    r.source
                                );
                            }
                        }
                    }
                    ProjectRelationCommands::Explain {
                        workspace: ws,
                        project,
                    } => {
                        let rels = storage.list_project_relations(&ws)?;
                        let related: Vec<_> = rels
                            .iter()
                            .filter(|r| r.from_project_id == project || r.to_project_id == project)
                            .collect();
                        if related.is_empty() {
                            println!("No relations found for project '{project}'.");
                        } else {
                            for r in &related {
                                let dir = if r.from_project_id == project {
                                    "→"
                                } else {
                                    "←"
                                };
                                println!(
                                    "{dir} {}  type={}  reason={}  confidence={:.2}",
                                    if r.from_project_id == project {
                                        &r.to_project_id
                                    } else {
                                        &r.from_project_id
                                    },
                                    r.relation_type,
                                    r.reason,
                                    r.confidence
                                );
                            }
                        }
                    }
                },
            }
        }
        Commands::Profiles { command } => match command {
            ProfileCommands::List => {
                let profiles = load_profiles().map_err(|e| anyhow!("{}", e))?;
                if profiles.is_empty() {
                    println!("no_profiles");
                    println!(
                        "Create one with: brainiak profiles create <name> --provider <p> --model <m>"
                    );
                } else {
                    let active = read_active_profile();
                    println!(
                        "{:<24}  {:<16}  {:<20}  active",
                        "name", "provider", "model"
                    );
                    println!("{}", "-".repeat(70));
                    for p in &profiles {
                        let mark = if active.as_deref() == Some(&p.name) {
                            "← active"
                        } else {
                            ""
                        };
                        println!(
                            "{:<24}  {:<16}  {:<20}  {}",
                            p.name, p.provider, p.model, mark
                        );
                    }
                }
            }
            ProfileCommands::Show { name } => {
                let profiles = load_profiles().map_err(|e| anyhow!("{}", e))?;
                let profile = profiles.iter().find(|p| p.name == name).ok_or_else(|| {
                    anyhow!("profile '{}' not found.\nRun: brainiak profiles list", name)
                })?;
                println!("name:        {}", profile.name);
                println!("provider:    {}", profile.provider);
                println!("model:       {}", profile.model);
                println!("temperature: {}", profile.temperature);
                println!("max_tokens:  {}", profile.max_tokens);
                let active = read_active_profile();
                if active.as_deref() == Some(&profile.name) {
                    println!("status:      active");
                }
            }
            ProfileCommands::Use { name } => {
                let profiles = load_profiles().map_err(|e| anyhow!("{}", e))?;
                if !profiles.iter().any(|p| p.name == name) {
                    return Err(anyhow!(
                        "profile '{}' not found.\nRun: brainiak profiles list",
                        name
                    ));
                }
                write_active_profile(&name).map_err(|e| anyhow!("{}", e))?;
                println!("profile_active:{}", name);
            }
            ProfileCommands::Create {
                name,
                provider,
                model,
                temperature,
                max_tokens,
            } => {
                let mut profiles = load_profiles().map_err(|e| anyhow!("{}", e))?;
                if profiles.iter().any(|p| p.name == name) {
                    return Err(anyhow!("profile '{}' already exists", name));
                }
                let profile = Profile {
                    name: name.clone(),
                    provider,
                    model,
                    temperature: temperature.unwrap_or_else(default_temperature),
                    max_tokens: max_tokens.unwrap_or_else(default_max_tokens),
                };
                profiles.push(profile);
                save_profiles(&profiles).map_err(|e| anyhow!("{}", e))?;
                println!("profile_created:{}", name);
            }
            ProfileCommands::Delete { name } => {
                let mut profiles = load_profiles().map_err(|e| anyhow!("{}", e))?;
                let len_before = profiles.len();
                profiles.retain(|p| p.name != name);
                if profiles.len() == len_before {
                    return Err(anyhow!(
                        "profile '{}' not found.\nRun: brainiak profiles list",
                        name
                    ));
                }
                save_profiles(&profiles).map_err(|e| anyhow!("{}", e))?;
                // If the deleted profile was active, clear the active marker
                if read_active_profile().as_deref() == Some(&name) {
                    let _ = write_active_profile("");
                }
                println!("profile_deleted:{}", name);
            }
        },
        Commands::Conversations { command } => {
            let db_path = base.join("auth.db");
            let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())?;

            match command {
                ConversationCommands::Detect => {
                    let sources = brainiak_conversations::detect_sources();
                    if sources.is_empty() {
                        println!("No chat sources detected on this machine.");
                    } else {
                        for s in &sources {
                            println!("source={:?}  path={}  {}", s.source, s.path, s.description);
                        }
                        println!("total: {} sources", sources.len());
                    }
                }
                ConversationCommands::Import {
                    workspace,
                    path,
                    project,
                } => {
                    let source_path = std::path::Path::new(&path);
                    let result = brainiak_conversations::import_jsonl_transcript(
                        &storage,
                        &workspace,
                        project.as_deref(),
                        source_path,
                    )?;
                    println!(
                        "import_complete: run_id={} conv_id={:?} imported={} skipped={} markers={}",
                        result.run_id,
                        result.conversation_id,
                        result.messages_imported,
                        result.messages_skipped,
                        result.markers_detected
                    );
                }
                ConversationCommands::ImportAll { workspace, project } => {
                    let results = brainiak_conversations::import_all_sources(
                        &storage,
                        &workspace,
                        project.as_deref(),
                    )?;
                    for r in &results {
                        println!(
                            "conv_id={:?} imported={} skipped={} markers={}",
                            r.conversation_id,
                            r.messages_imported,
                            r.messages_skipped,
                            r.markers_detected
                        );
                    }
                    println!("total_sources_processed: {}", results.len());
                }
                ConversationCommands::List { workspace } => {
                    let convs = storage.list_conversations(&workspace)?;
                    if convs.is_empty() {
                        println!("No conversations imported for workspace '{workspace}'.");
                    } else {
                        for c in &convs {
                            println!(
                                "{:<36} title={:?} msgs={} source={:?} imported={}",
                                c.id,
                                c.title,
                                c.message_count,
                                c.source,
                                c.imported_at.format("%Y-%m-%d %H:%M")
                            );
                        }
                    }
                }
                ConversationCommands::Search {
                    workspace,
                    query,
                    limit,
                } => {
                    let msgs = storage.search_conversation_messages(&workspace, &query, limit)?;
                    if msgs.is_empty() {
                        println!(
                            "No conversation messages match '{}' in workspace '{workspace}'.",
                            query
                        );
                    } else {
                        for m in &msgs {
                            let preview: String = m.content.chars().take(200).collect();
                            println!(
                                "[{}/{}] {}: {}",
                                m.conversation_id.chars().take(8).collect::<String>(),
                                m.message_index,
                                m.role,
                                preview
                            );
                        }
                        println!("total_matches: {}", msgs.len());
                    }
                }
                ConversationCommands::MarkCompaction {
                    conversation,
                    message_index,
                    label,
                } => {
                    let marker = brainiak_core::CompactionMarker {
                        id: uuid::Uuid::new_v4().to_string(),
                        conversation_id: conversation.clone(),
                        message_index,
                        marker_type: "manual_checkpoint".to_string(),
                        label: Some(label),
                        summary: Some("Manually marked compaction point".to_string()),
                        detected_automatically: false,
                        created_at: Utc::now(),
                    };
                    storage.save_compaction_marker(&marker)?;
                    println!(
                        "compaction_marker_created: conv={conversation} index={message_index}"
                    );
                }
            }
        }
        Commands::Skills { command } => {
            let db_path = base.join("auth.db");
            let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())?;

            match command {
                SkillCommands::Create {
                    workspace,
                    name,
                    description,
                    instructions,
                    trigger_conditions,
                    recommended_tools,
                    confidence,
                } => {
                    let triggers: Vec<String> = if trigger_conditions.is_empty() {
                        vec![]
                    } else {
                        trigger_conditions
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .collect()
                    };
                    let tools: Vec<String> = if recommended_tools.is_empty() {
                        vec![]
                    } else {
                        recommended_tools
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .collect()
                    };
                    let now = Utc::now();
                    let skill = brainiak_core::WorkflowSkill {
                        id: uuid::Uuid::new_v4().to_string(),
                        workspace_id: workspace.clone(),
                        name,
                        description,
                        trigger_conditions: triggers,
                        recommended_tools: tools,
                        instructions,
                        source_conversations: vec![],
                        source_events: vec![],
                        confidence,
                        status: brainiak_core::SkillStatus::Candidate,
                        created_at: now,
                        updated_at: now,
                    };
                    storage.save_workflow_skill(&skill)?;
                    println!(
                        "skill_created: id={} name={} confidence={:.2}",
                        skill.id, skill.name, confidence
                    );
                }
                SkillCommands::List { workspace, status } => {
                    let skills = if let Some(ref ws) = workspace {
                        storage.list_workflow_skills(ws, status.as_deref())?
                    } else {
                        // List skills across all workspaces (no filter)
                        let mut all = Vec::new();
                        for ws_entry in storage.list_workspaces()? {
                            let mut ws_skills =
                                storage.list_workflow_skills(&ws_entry.id, status.as_deref())?;
                            all.append(&mut ws_skills);
                        }
                        all
                    };
                    if skills.is_empty() {
                        println!("No workflow skills found.");
                        println!("Skills are auto-extracted from rich conversations.");
                        println!(
                            "  1. Import conversations: brainiak conversations import-all --workspace <ws>"
                        );
                        println!("  2. Skills will appear as candidates; approve with:");
                        println!("     brainiak skills approve --id <skill_id>");
                    } else {
                        for s in &skills {
                            println!(
                                "{:<36} {:<30} ws={} status={:?} confidence={:.2} triggers={:?}",
                                s.id,
                                s.name,
                                s.workspace_id,
                                s.status,
                                s.confidence,
                                s.trigger_conditions
                            );
                        }
                    }
                }
                SkillCommands::Approve { id } => {
                    if let Some(skills) = find_skill(&storage, &id) {
                        let mut s = skills;
                        s.status = brainiak_core::SkillStatus::Approved;
                        s.updated_at = Utc::now();
                        storage.save_workflow_skill(&s)?;
                        println!("skill_approved: id={id} name={}", s.name);
                    } else {
                        println!("Skill '{id}' not found.");
                    }
                }
                SkillCommands::Reject { id } => {
                    if let Some(skills) = find_skill(&storage, &id) {
                        let mut s = skills;
                        s.status = brainiak_core::SkillStatus::Rejected;
                        s.updated_at = Utc::now();
                        storage.save_workflow_skill(&s)?;
                        println!("skill_rejected: id={id} name={}", s.name);
                    } else {
                        println!("Skill '{id}' not found.");
                    }
                }
            }
        }
    }

    Ok(())
}

fn find_skill(
    storage: &brainiak_storage::Storage,
    id: &str,
) -> Option<brainiak_core::WorkflowSkill> {
    storage.get_workflow_skill(id).ok().flatten()
}

// ── Profile tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod profile_tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    static TEST_COUNTER: AtomicU32 = AtomicU32::new(0);
    /// Serializes env-dependent tests so set_var doesn't race across threads.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    /// Acquire the env lock, recovering from poison if a prior test panicked.
    fn env_guard() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn temp_profile_path() -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let mut p = std::env::temp_dir();
        p.push(format!("brainiak_profile_test_{n}.yaml"));
        p
    }

    #[test]
    fn test_profile_serialization() {
        let profile = Profile {
            name: "test".to_string(),
            provider: "openai".to_string(),
            model: "gpt-4o".to_string(),
            temperature: 0.7,
            max_tokens: 4096,
        };
        let yaml = serde_yaml::to_string(&profile).unwrap();
        assert!(yaml.contains("name: test"));
        let parsed: Profile = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(parsed.name, "test");
        assert_eq!(parsed.provider, "openai");
        assert_eq!(parsed.model, "gpt-4o");
        assert_eq!(parsed.temperature, 0.7);
        assert_eq!(parsed.max_tokens, 4096);
    }

    #[test]
    fn test_load_profiles_empty_when_missing() {
        let _guard = env_guard();
        // Use a path that is guaranteed not to exist
        let path =
            std::env::temp_dir().join(format!("brainiak_nonexistent_{}.yaml", std::process::id()));
        // Remove if somehow left over from a prior test run
        let _ = std::fs::remove_file(&path);
        // SAFETY: locked under ENV_LOCK, no concurrent env readers
        unsafe {
            std::env::set_var("BRAINIAK_PROFILES_PATH", &path);
        }
        let profiles = load_profiles().unwrap();
        assert!(profiles.is_empty());
    }

    #[test]
    fn test_save_and_load_profiles() {
        let _guard = env_guard();
        let path = temp_profile_path();
        // SAFETY: test-isolated, no concurrent env readers
        unsafe {
            std::env::set_var("BRAINIAK_PROFILES_PATH", &path);
        }

        let profiles = vec![
            Profile {
                name: "fast".to_string(),
                provider: "openai".to_string(),
                model: "gpt-4o-mini".to_string(),
                temperature: 0.7,
                max_tokens: 4096,
            },
            Profile {
                name: "quality".to_string(),
                provider: "anthropic".to_string(),
                model: "claude-sonnet-4-5".to_string(),
                temperature: 0.3,
                max_tokens: 8192,
            },
        ];

        save_profiles(&profiles).unwrap();

        let loaded = load_profiles().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "fast");
        assert_eq!(loaded[1].name, "quality");
        assert_eq!(loaded[1].max_tokens, 8192);

        // Cleanup
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_profile_defaults() {
        let profile = Profile {
            name: "defaults".to_string(),
            provider: "ollama".to_string(),
            model: "llama3.1".to_string(),
            temperature: default_temperature(),
            max_tokens: default_max_tokens(),
        };
        assert_eq!(profile.temperature, 0.7);
        assert_eq!(profile.max_tokens, 4096);
    }

    #[test]
    fn test_profile_roundtrip_with_serde_yaml() {
        let _guard = env_guard();
        let path = temp_profile_path();
        // SAFETY: locked under ENV_LOCK, no concurrent env readers
        unsafe {
            std::env::set_var("BRAINIAK_PROFILES_PATH", &path);
        }

        let profiles = vec![Profile {
            name: "roundtrip".to_string(),
            provider: "google".to_string(),
            model: "gemini-pro".to_string(),
            temperature: 0.5,
            max_tokens: 2048,
        }];

        save_profiles(&profiles).unwrap();

        // Read raw YAML and verify structure
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("profiles:"));
        assert!(raw.contains("roundtrip"));
        assert!(raw.contains("google"));

        let loaded = load_profiles().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].provider, "google");
        assert_eq!(loaded[0].temperature, 0.5);
        assert_eq!(loaded[0].max_tokens, 2048);

        let _ = std::fs::remove_file(&path);
    }
}
