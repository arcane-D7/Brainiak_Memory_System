use anyhow::{Result, anyhow};
// S84-004: brainiak_agents runner moved to process dispatch (commands/agent.rs
// uses its own local imports); the harness `run` path keeps models via
// load_default_model_client until the S85-003 driver ABI lands.
#[cfg(feature = "full")]
use brainiak_api::{AppState, serve};
#[cfg(feature = "memory")]
use brainiak_app_service::AppService;
use brainiak_auth::{SessionStore, hash_password, verify_password};
use brainiak_core::{AppConfig, RuntimeMode, StorageMode, Workspace};
#[cfg(feature = "full")]
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
#[cfg(feature = "memory")]
use brainiak_git::current_branch;
#[cfg(feature = "memory")]
use brainiak_indexer::index_manager::IndexManager;
#[cfg(feature = "mcp")]
use brainiak_mcp::handle_tool;
#[cfg(feature = "full")]
use brainiak_models::{ChatMessage, ChatRequest, create_client, validate_provider_config};
#[cfg(feature = "full")]
use brainiak_policy::WorkspacePolicy;
use brainiak_storage::Storage;
#[cfg(feature = "full")]
use brainiak_storage::{provider_config_to_stored, stored_to_provider_config};
#[cfg(feature = "full")]
use brainiak_subagents::{
    InstallScope, ModelStrategy, generate_profile, generate_profile_global, install_profile,
    known_profiles, provider_models, save_profile, supported_providers,
};
use chrono::Utc;
use clap::{Parser, Subcommand};
use dirs::home_dir;
use rand::RngCore;
#[cfg(feature = "full")]
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(feature = "full")]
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
#[command(
    name = "brainiak",
    disable_version_flag = true,
    allow_external_subcommands = true,
    after_help = "Reduced feature compositions intentionally omit unavailable command families; the default full composition preserves the complete CLI."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
    /// External subcommand passthrough (S81-005: brainiak-* executables).
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
    external: Vec<String>,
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
    #[cfg(feature = "memory")]
    Index {
        #[command(subcommand)]
        command: IndexCommands,
    },
    #[cfg(feature = "mcp")]
    Mcp {
        #[command(subcommand)]
        command: McpCommands,
    },
    #[cfg(feature = "mcp")]
    Context {
        #[command(subcommand)]
        command: ContextCommands,
    },
    Security {
        #[command(subcommand)]
        command: SecurityCommands,
    },
    #[cfg(feature = "full")]
    Subagent {
        #[command(subcommand)]
        command: SubagentCommands,
    },
    #[cfg(feature = "full")]
    Backup {
        #[command(subcommand)]
        command: BackupCommands,
    },
    #[cfg(feature = "full")]
    Model {
        #[command(subcommand)]
        command: ModelCommands,
    },
    #[cfg(feature = "full")]
    Agent {
        #[command(subcommand)]
        command: AgentCommands,
    },
    /// Manage workspace memory (episodes, facts, events)
    #[cfg(feature = "memory")]
    Memory {
        #[command(subcommand)]
        command: MemoryCommands,
    },
    /// Workspace knowledge graph operations
    #[cfg(feature = "memory")]
    Graph {
        #[command(subcommand)]
        command: GraphCommands,
    },
    /// Workspace policy management
    #[cfg(feature = "full")]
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
    #[cfg(feature = "full")]
    Profiles {
        #[command(subcommand)]
        command: ProfileCommands,
    },
    /// Chat conversation import and management
    #[cfg(feature = "full")]
    Conversations {
        #[command(subcommand)]
        command: ConversationCommands,
    },
    /// Extracted workflow skills from conversation and event patterns
    #[cfg(feature = "full")]
    Skills {
        #[command(subcommand)]
        command: SkillCommands,
    },
    /// Hybrid BM25 search across workspace memory
    #[cfg(feature = "memory")]
    Search {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Start the REST API server
    #[cfg(feature = "full")]
    Api {
        #[arg(long, default_value = "127.0.0.1:7747")]
        addr: String,
        /// Auth mode: "local" (default) or "online"
        #[arg(long, default_value = "local")]
        mode: String,
    },
    /// Start the Local AI Gateway (OpenAI-compatible proxy)
    #[cfg(feature = "gateway")]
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
    #[cfg(feature = "full")]
    /// Print the API Bearer key (same key the server expects)
    ApiKey,
    /// Multi-device sync via user-owned cloud database
    #[cfg(feature = "full")]
    Sync {
        #[command(subcommand)]
        command: SyncCommands,
    },
    /// Run installation and connectivity health checks
    Doctor,
    /// End-to-end smoke test: storage, memory, MCP tools
    #[cfg(feature = "full")]
    SmokeTest,
    /// Pre-release validation: doctor + smoke-test + storage consistency checks
    #[cfg(feature = "full")]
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
    /// Inspect an existing (possibly orphaned) Brainiak database
    #[cfg(feature = "full")]
    Db {
        #[command(subcommand)]
        command: DbCommands,
    },
    /// Run a task through the Brainiak harness loop (headless)
    #[cfg(feature = "full")]
    Run {
        /// The task to execute
        #[arg(long)]
        task: String,
        /// Emit JSON events on stdout
        #[arg(long, default_value_t = false)]
        json: bool,
        /// Max loop steps
        #[arg(long, default_value_t = 25)]
        max_steps: u32,
        /// Model provider id to use (default: first configured)
        #[arg(long)]
        provider: Option<String>,
    },
    /// Manage harness sessions (list, report, resume metadata)
    #[cfg(feature = "full")]
    Sessions {
        #[command(subcommand)]
        command: SessionsCommands,
    },
    /// Manage WASM tool plugins (list, enable, disable, reload)
    #[cfg(feature = "full")]
    Plugins {
        #[command(subcommand)]
        command: PluginsCommands,
    },
    /// Manage external prompt packs (list, reset)
    #[cfg(feature = "full")]
    Prompts {
        #[command(subcommand)]
        command: PromptsCommands,
    },
    /// Manage installable modules (S82): package all builtin module manifests
    #[cfg(feature = "full")]
    Modules {
        #[command(subcommand)]
        command: ModulesCommands,
    },
    /// Manage OS auto-start for the API and MCP servers
    #[cfg(feature = "full")]
    Service {
        #[command(subcommand)]
        command: ServiceCommands,
    },
}

#[cfg(feature = "full")]
#[derive(Subcommand)]
enum ModulesCommands {
    /// Write all builtin module manifests (tools, domains, utils, agents,
    /// drivers, views) into ~/.brainiak/modules|drivers|views. With
    /// --registry, instead fetches + sha256-verifies module artifacts from
    /// a registry URL (S83-007).
    Install {
        /// Overwrite existing manifests
        #[arg(long, default_value_t = false)]
        force: bool,
        /// Registry base URL — installs the named module from it
        #[arg(long)]
        registry: Option<String>,
        /// Module name to install (requires --registry)
        #[arg(long, requires = "registry")]
        module: Option<String>,
    },
    /// List installed module manifests by category
    List,
    /// Scaffold a new module crate (S86-004 developer SDK)
    New { name: String },
    /// Check the registry for module updates (S86-002)
    Update {
        /// Registry base URL (defaults to the official release registry)
        #[arg(long)]
        registry: Option<String>,
    },
}

#[cfg(feature = "full")]
#[derive(Subcommand)]
enum PluginsCommands {
    /// List discovered plugins and their consent state
    List,
    /// Enable a plugin (records consent, activates its tools)
    Enable { name: String },
    /// Disable a plugin (revokes consent, deactivates its tools)
    Disable { name: String },
    /// Re-scan the plugins directory
    Reload,
}

#[cfg(feature = "full")]
#[derive(Subcommand)]
enum PromptsCommands {
    /// List available prompts (overrides + builtins)
    List,
    /// Reset a prompt override (restores the compiled default)
    Reset { name: String },
}

#[cfg(feature = "full")]
#[derive(Subcommand)]
enum SessionsCommands {
    /// List recent harness sessions
    List {
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Show metrics for one session
    Report { session_id: String },
}

#[cfg(feature = "full")]
#[derive(Subcommand)]
enum DbCommands {
    /// Show non-sensitive metadata about the existing database
    Info,
    /// Adopt an existing database: verify an API key against it and wire the
    /// local installation to it (for reinstalls / new machines with a backup).
    Adopt {
        /// The existing API key to verify (or leave out to use the key already stored).
        #[arg(long)]
        api_key: Option<String>,
    },
}

#[cfg(feature = "full")]
#[derive(Subcommand)]
enum ServiceCommands {
    /// Register OS auto-start for API and/or MCP (Windows Run key, user scope)
    Install {
        /// Auto-start the REST API server on boot
        #[arg(long, default_value_t = false)]
        api: bool,
        /// Auto-start the MCP HTTP server on boot
        #[arg(long, default_value_t = false)]
        mcp: bool,
    },
    /// Remove OS auto-start registrations
    Uninstall,
    /// Show whether auto-start is currently registered
    Status,
}

#[cfg(feature = "gateway")]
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

#[cfg(feature = "memory")]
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

#[cfg(feature = "memory")]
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

#[cfg(feature = "memory")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "mcp")]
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

#[cfg(feature = "mcp")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
fn default_temperature() -> f64 {
    0.7
}

#[cfg(feature = "full")]
fn default_max_tokens() -> u32 {
    4096
}

#[cfg(feature = "full")]
fn profiles_path() -> PathBuf {
    if let Ok(p) = std::env::var("BRAINIAK_PROFILES_PATH") {
        return PathBuf::from(p);
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".brainiak").join("profiles.yaml")
}

#[cfg(feature = "full")]
fn active_profile_path() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".brainiak").join("active-profile")
}

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
fn read_active_profile() -> Option<String> {
    let path = active_profile_path();
    if !path.exists() {
        return None;
    }
    std::fs::read_to_string(&path)
        .ok()
        .map(|s| s.trim().to_string())
}

#[cfg(feature = "full")]
fn write_active_profile(name: &str) -> Result<(), String> {
    let path = active_profile_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create .brainiak dir: {}", e))?;
    }
    std::fs::write(&path, name).map_err(|e| format!("Failed to write active profile: {}", e))?;
    Ok(())
}

// S84-002: the device backup key management moved to the brainiak-backup
// module binary — the CLI no longer links brainiak_backup.

/// Parse a provider kind string, accepting both canonical snake_case values
/// and common human-friendly aliases.  Returns an error on unrecognised input
/// so callers get a clear message instead of silently defaulting.
#[cfg(feature = "full")]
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

mod commands;

/// Load the first configured model provider as the harness model client
/// (S76-006). Prefers a provider bound to the "picker" role, else the
/// first enabled provider.
#[cfg(feature = "full")]
fn load_default_model_client(
    storage: &Storage,
    provider_id: Option<&str>,
) -> Result<(std::sync::Arc<dyn brainiak_models::ModelClient>, String)> {
    let providers = storage.list_model_providers()?;
    let stored = match provider_id {
        Some(id) => providers
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| anyhow!("provider '{id}' not found — run: brainiak model list"))?,
        None => providers
            .into_iter()
            .find(|p| p.id != "test-ollama")
            .ok_or_else(|| anyhow!("no model provider configured"))?,
    };
    let provider_id = stored.id.clone();
    let default_model = stored.default_model.clone();
    let config =
        stored_to_provider_config(&stored).ok_or_else(|| anyhow!("provider config corrupted"))?;
    Ok((
        std::sync::Arc::from(brainiak_models::create_client(config)?),
        default_model.unwrap_or(provider_id),
    ))
}

fn truncate_str(s: &str, max: usize) -> &str {
    if s.len() <= max { s } else { &s[..max] }
}

/// Resolve a `brainiak-<name>` module binary (S84-002).
///
/// Looks in `~/.brainiak/bin/` first, then PATH. Returns None when absent —
/// callers print install guidance instead of panicking.
#[cfg(any(feature = "gateway", feature = "full"))]
pub(crate) fn resolve_module_binary(name: &str) -> Option<std::path::PathBuf> {
    let exe = format!("brainiak-{name}");
    let bin_dir = brainiak_home().map(|b| b.join("bin")).unwrap_or_default();
    let candidates = [
        bin_dir.join(&exe),
        bin_dir.join(format!("{exe}.exe")),
        std::path::PathBuf::from(&exe),
    ];
    candidates.iter().find(|p| p.exists()).cloned().or_else(|| {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths).find_map(|dir| {
                let full = dir.join(&exe);
                if full.exists() {
                    Some(full)
                } else {
                    let win = dir.join(format!("{exe}.exe"));
                    win.exists().then_some(win)
                }
            })
        })
    })
}

/// Forward argv to a module binary, inheriting stdio and returning its exit
/// code as an error when non-zero (S84-002 process dispatch).
#[cfg(any(feature = "gateway", feature = "full"))]
pub(crate) fn dispatch_to_module(module: &str, args: &[String]) -> Result<()> {
    let Some(path) = resolve_module_binary(module) else {
        anyhow::bail!(
            "module '{module}' not installed — install with: cargo install --path crates/brainiak-modules-bin\n\
             (or place brainiak-{module} in ~/.brainiak/bin / PATH)"
        );
    };
    let status = std::process::Command::new(&path).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(anyhow!(
            "{module} exited with code {}",
            status.code().unwrap_or(1)
        ))
    }
}

/// Dispatch a tool through the registered WASM plugin modules (S84-003).
///
/// Builds a ToolRequest from CLI args and executes it via the plugin's
/// wasm module. Consent + policy gates apply exactly like the harness loop.
#[cfg(any(feature = "memory", feature = "full"))]
pub(crate) fn dispatch_plugin_tool(
    storage: &Storage,
    base: &std::path::Path,
    workspace: &str,
    tool: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value> {
    let dir = brainiak_plugins::discovery::default_plugins_dir();
    let (plugins, _) = brainiak_plugins::discover_plugins(&dir);
    let get_config = |k: &str| storage.get_config(k).ok().flatten();
    // Find the plugin providing this tool.
    let plugin = plugins.iter().find(|p| {
        brainiak_plugins::is_plugin_enabled(&get_config, &p.manifest.name)
            && p.manifest.tools.iter().any(|t| t.name == tool)
    });
    let Some(plugin) = plugin else {
        anyhow::bail!(
            "tool '{tool}' not available as a plugin — install its module: brainiak modules install"
        );
    };
    // S87-004: parse the raw manifest for storage/net scope declarations
    // (discovery doesn't retain the raw JSON; derive it from the wasm path).
    let manifest_json: serde_json::Value = plugin
        .wasm_path
        .parent()
        .map(|dir| dir.join("manifest.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(serde_json::json!({}));
    let request = serde_json::json!({
        "workspace_id": workspace,
        "request_id": format!("cli-{}", uuid::Uuid::new_v4()),
        "granted": plugin.manifest.permissions.iter().map(|p| {
            serde_json::to_value(p).unwrap_or_default()
        }).collect::<Vec<_>>(),
        // S87-004: storage/net scoping from the module manifest — the host
        // fills the sandbox contract; without these the bridge denies.
        "storage_tables": manifest_json
            .get("storage")
            .and_then(|s| s.get("tables"))
            .cloned()
            .unwrap_or(serde_json::json!([])),
        "net_hosts": manifest_json
            .get("net")
            .and_then(|s| s.get("hosts"))
            .cloned()
            .unwrap_or(serde_json::json!([])),
        "root": base.to_string_lossy(),
        "args": args,
    });
    // S87-004: inject the StorageHandle so allowlisted SELECTs hit real data.
    let storage_handle =
        brainiak_plugins::StorageHandle::from_path(base.join("auth.db").to_str().unwrap_or(""))?;
    let out = brainiak_plugins::WasmRuntime::new()
        .call_tool_with_storage(plugin, tool, &request.to_string(), Some(storage_handle))
        .map_err(|e| anyhow!("plugin tool '{tool}' failed: {e}"))?;
    let parsed: serde_json::Value =
        serde_json::from_str(&out).map_err(|e| anyhow!("invalid plugin response: {e}"))?;
    Ok(parsed)
}

#[cfg(feature = "mcp")]
fn dispatch_context_tool(
    base: &std::path::Path,
    workspace: &str,
    tool: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value> {
    let request = brainiak_core::ToolRequest {
        workspace_id: workspace.to_string(),
        project_id: None,
        tool: tool.to_string(),
        args,
        request_id: format!("cli-{}", uuid::Uuid::new_v4()),
    };
    let index = brainiak_indexer::IndexOutput::default();
    let response = tokio::runtime::Runtime::new()?
        .block_on(handle_tool(&request, std::sync::Arc::new(index)))?;
    let _ = base;
    Ok(response.data)
}

/// Execute an external `brainiak-*` subcommand (S81-005).
///
/// Looks up `brainiak-<name>` in `~/.brainiak/bin/` first, then PATH.
/// Forwards stdio and the exit code.
fn run_external_subcommand(args: &[String]) -> Result<()> {
    let (name, rest) = args
        .split_first()
        .ok_or_else(|| anyhow!("empty external command"))?;
    let exe = format!("brainiak-{name}");
    let bin_dir = brainiak_home().map(|b| b.join("bin")).unwrap_or_default();
    let candidates = [
        bin_dir.join(&exe),
        bin_dir.join(format!("{exe}.exe")),
        std::path::PathBuf::from(&exe),
    ];
    let resolved = candidates.iter().find(|p| p.exists()).cloned().or_else(|| {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths).find_map(|dir| {
                let full = dir.join(&exe);
                if full.exists() {
                    Some(full)
                } else {
                    let win = dir.join(format!("{exe}.exe"));
                    win.exists().then_some(win)
                }
            })
        })
    });
    let Some(path) = resolved else {
        anyhow::bail!(
            "unknown command '{name}' — no built-in matches and no '{exe}' found in ~/.brainiak/bin or PATH"
        );
    };
    let status = std::process::Command::new(&path).args(rest).status()?;
    std::process::exit(status.code().unwrap_or(1));
}

/// Registry HTTP fetch helpers (S83-007). Small surface over ureq so the
/// install path stays testable and dependency-light.
fn ureq_get(url: &str) -> Result<String, String> {
    ureq::get(url)
        .call()
        .map_err(|e| format!("{e}"))?
        .into_string()
        .map_err(|e| format!("{e}"))
}

fn ureq_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    ureq::get(url)
        .call()
        .map_err(|e| format!("{e}"))?
        .into_reader()
        .read_to_end(&mut buf)
        .map_err(|e| format!("{e}"))?;
    Ok(buf)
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
    // S81-005: external subcommand fallthrough — `brainiak foo ...` execs
    // `brainiak-foo` from ~/.brainiak/bin or PATH (git-style). ASR note:
    // external executables carry their own hash reputation.
    if !cli.external.is_empty() {
        return run_external_subcommand(&cli.external);
    }
    let base = brainiak_home()?;
    ensure_layout(&base)?;
    let db_path = base.join("auth.db");
    let storage = Storage::open(db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?)?;
    let storage_base = base.clone();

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

                // Scaffold the user config file (brainiak.json, VS Code-style
                // JSONC). Never overwrites an existing file.
                match brainiak_core::config::BrainiakConfig::scaffold(&base) {
                    Ok(true) => println!(
                        "config_file: created {} (edit to enable auto-start etc.)",
                        brainiak_core::config::BrainiakConfig::default_path(&base).display()
                    ),
                    Ok(false) => {} // already exists — leave untouched
                    Err(e) => eprintln!("warning: could not create brainiak.json: {e}"),
                }

                // Generate the API key NOW so it exists at installation time
                // (not lazily on first server start). Show it once so the user
                // can paste it into MCP clients immediately.
                #[cfg(feature = "full")]
                match brainiak_api::load_or_create_api_key(&storage, &base) {
                    Ok(key) => {
                        println!();
                        println!("  API key (auto-generated, required for REST/MCP access):");
                        println!("    {key}");
                        println!();
                        println!("  Retrieve it again later with: brainiak api-key");
                        println!(
                            "  Or override it with the BRAINIAK_API_KEY environment variable."
                        );
                    }
                    Err(e) => {
                        eprintln!("warning: could not pre-generate API key: {e}");
                        eprintln!("  It will be created on first `brainiak api` start.");
                    }
                }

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
        #[cfg(feature = "mcp")]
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
        #[cfg(feature = "mcp")]
        Commands::Context { command } => match command {
            // S84-003: context subcommands dispatch through the WASM modules.
            ContextCommands::Prepare { workspace, task } => {
                let out = dispatch_context_tool(
                    &base,
                    &workspace,
                    "prepare_context_pack",
                    serde_json::json!({"task": task}),
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                );
            }
            ContextCommands::SearchMemory { workspace, query } => {
                let out = dispatch_context_tool(
                    &base,
                    &workspace,
                    "search_workspace_memory",
                    serde_json::json!({"query": query}),
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                );
            }
            ContextCommands::SearchGlobal { query } => {
                let out = dispatch_context_tool(
                    &base,
                    "global",
                    "search_global_knowledge",
                    serde_json::json!({"query": query}),
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                );
            }
            ContextCommands::PreviewPatch { workspace, patch } => {
                let out = dispatch_context_tool(
                    &base,
                    &workspace,
                    "preview_patch",
                    serde_json::json!({"patch": patch}),
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                );
            }
        },
        #[cfg(feature = "full")]
        Commands::Backup { command } => commands::backup::run(&storage, &base, command)?,
        #[cfg(feature = "full")]
        Commands::Subagent { command } => commands::subagent::run(&storage, &base, command)?,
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
        #[cfg(feature = "full")]
        Commands::Model { command } => commands::model::run(&storage, &base, command)?,
        #[cfg(feature = "full")]
        Commands::Agent { command } => commands::agent::run(&storage, &base, command)?,
        #[cfg(feature = "memory")]
        Commands::Memory { command } => {
            // S84-003: memory subcommands dispatch through util-memory wasm.
            match command {
                MemoryCommands::List { workspace, limit } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "memory.search",
                        serde_json::json!({"limit": limit}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                MemoryCommands::Search {
                    workspace,
                    query,
                    limit: _,
                } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "memory.search",
                        serde_json::json!({"query": query}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                MemoryCommands::AddEvent {
                    workspace,
                    event_type,
                    payload,
                    payload_file,
                    sensitivity: _,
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
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "memory.add_event",
                        serde_json::json!({"event_type": event_type, "payload": val}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                MemoryCommands::AddEpisode {
                    workspace,
                    title,
                    summary,
                    themes: _,
                    sensitivity: _,
                } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "memory.add_event",
                        serde_json::json!({"event_type": "episode", "payload": {"title": title, "summary": summary}}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                MemoryCommands::AddFact {
                    workspace,
                    fact,
                    themes: _,
                    confidence: _,
                } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "memory.add_event",
                        serde_json::json!({"event_type": "fact", "payload": {"fact": fact}}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
            }
        }
        #[cfg(feature = "memory")]
        Commands::Graph { command } => {
            // S84-003: graph subcommands dispatch through core-graph/domain-graph wasm.
            match command {
                GraphCommands::Build { workspace } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "graph.build",
                        serde_json::json!({}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                GraphCommands::Show { workspace } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "graph_traverse",
                        serde_json::json!({"start": workspace, "max_depth": 3}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                GraphCommands::Export { workspace } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "export_graph",
                        serde_json::json!({}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
                GraphCommands::GodNodes { workspace, limit } => {
                    let out = dispatch_plugin_tool(
                        &storage,
                        &base,
                        &workspace,
                        "graph.god_nodes",
                        serde_json::json!({"limit": limit}),
                    )?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(out.get("output").unwrap_or(&out))?
                    );
                }
            }
        }
        #[cfg(feature = "full")]
        Commands::Policy { command } => commands::policy::run(&storage, &base, command)?,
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
        #[cfg(feature = "memory")]
        Commands::Search {
            workspace,
            query,
            limit: _,
        } => {
            // S84-003: search dispatches through core-search wasm (BM25 in-guest).
            let out = dispatch_plugin_tool(
                &storage,
                &base,
                &workspace,
                "search_workspace",
                serde_json::json!({"query": query}),
            )?;
            let results = out
                .pointer("/output/results")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if results.is_empty() {
                println!("no_results");
            } else {
                println!("{:<6}  {:.4}  id", "rank", "score");
                println!("{}", "-".repeat(80));
                for (i, r) in results.iter().enumerate() {
                    let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("?");
                    let score = r.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    println!("{:<6}  {:.4}  {}", i + 1, score, id);
                }
            }
        }
        #[cfg(feature = "full")]
        Commands::Api { addr, mode } => {
            // Opt-in crash reporting bootstrap (silent no-op when disabled).
            bootstrap_crash_reporting();

            // brainiak.json supplies defaults when the CLI flags are not set
            // explicitly (bind/mode stay overridable via flags and env).
            let cfg = brainiak_core::config::BrainiakConfig::load(&base)
                .map_err(|e| {
                    eprintln!("warning: {e} — using defaults");
                    e
                })
                .unwrap_or_default();
            let mode = if mode != "local" {
                mode
            } else {
                cfg.api.mode.clone()
            };
            let addr = if addr != "127.0.0.1:7747" {
                addr
            } else {
                cfg.api.bind.clone()
            };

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
        #[cfg(feature = "gateway")]
        Commands::Gateway { command } => commands::gateway::run(&storage, &base, command)?,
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
        #[cfg(feature = "full")]
        Commands::ApiKey => {
            // Read the encrypted key (migrates legacy plaintext on first run).
            let base_dir = brainiak_home()?;
            let key = brainiak_api::load_or_create_api_key(&storage, &base_dir)?;
            println!("{key}");
        }
        #[cfg(feature = "full")]
        Commands::Sync { command } => commands::sync::run(&storage, &base, command)?,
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

            // S81-006: host hash discipline — report the running exe SHA-256
            // so canonical-artifact mismatches (per-machine rebuilds) are visible.
            if let Ok(exe) = std::env::current_exe() {
                match std::fs::read(&exe) {
                    Ok(bytes) => {
                        use sha2::Digest;
                        let mut h = sha2::Sha256::new();
                        h.update(&bytes);
                        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
                        println!("[ok] host_hash: {hex}");
                    }
                    Err(e) => println!("[warn] host_hash: unreadable ({e})"),
                }
            }

            // S81-006: plugin inventory + S82-001 ABI version.
            #[cfg(feature = "full")]
            {
                println!(
                    "[ok] plugin ABI: host supports v{} (docs/plugin-abi.md)",
                    brainiak_plugins::HOST_ABI_VERSION
                );
                let dir = brainiak_plugins::discovery::default_plugins_dir();
                let (plugins, errors) = brainiak_plugins::discover_plugins(&dir);
                println!(
                    "[ok] plugins: {} enabled/discovered, {} skipped",
                    plugins.len(),
                    errors.len()
                );
                for p in &plugins {
                    println!(
                        "      - {} v{} (abi {}, kind {})",
                        p.manifest.name,
                        p.manifest.version,
                        p.manifest.abi_version,
                        serde_json::to_string(&p.manifest.kind).unwrap_or_default()
                    );
                }
            }

            if ok {
                println!("doctor: all checks passed");
            } else {
                println!("doctor: some checks failed — see warnings above");
            }
        }
        #[cfg(feature = "full")]
        Commands::Db { command } => match command {
            DbCommands::Info => {
                // Non-sensitive metadata: helps a user with an orphaned DB
                // (new machine, reinstall) confirm this is their Brainiak
                // database before adopting it. Never prints keys or content.
                let config_v = storage.get_config("config")?;
                let created = match &config_v {
                    Some(raw) => toml::from_str::<AppConfig>(raw)
                        .ok()
                        .map(|_| "present".to_string())
                        .unwrap_or_else(|| "unknown-format".to_string()),
                    None => "missing (fresh db)".to_string(),
                };
                let ws_count = storage.list_workspaces().map(|v| v.len()).unwrap_or(0);
                let prov_count = storage.list_model_providers().map(|v| v.len()).unwrap_or(0);
                let has_global_key = storage.get_config("api_key_enc").is_ok();
                let device_id = storage
                    .get_config("config")?
                    .and_then(|raw| toml::from_str::<AppConfig>(&raw).ok())
                    .map(|cfg| cfg.device_id.chars().take(8).collect::<String>())
                    .unwrap_or_else(|| "n/a".to_string());
                let db_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);

                println!("database: {}", db_path.display());
                println!("size_bytes: {db_size}");
                println!("initialized: {created}");
                println!("device_id_prefix: {device_id}");
                println!("workspaces: {ws_count}");
                println!("model_providers: {prov_count}");
                println!("api_key_stored: {has_global_key}");
                println!();
                println!("If this is your database, sync this installation with:");
                println!("  brainiak db adopt --api-key <your-key>");
                println!("(the key is the one printed by `brainiak api-key` on the");
                println!(" original installation, or your BRAINIAK_API_KEY override)");
            }
            DbCommands::Adopt { api_key } => {
                // Verify the provided key against the DB. A mismatch means the
                // user is pointing at someone else's (or a stale) database.
                let stored = brainiak_api::load_or_create_api_key(&storage, &base)?;
                let provided = match api_key {
                    Some(k) if !k.trim().is_empty() => k.trim().to_string(),
                    _ => stored.clone(),
                };
                if provided != stored {
                    anyhow::bail!(
                        "API key does not match this database.\n\
                         Run `brainiak db info` to confirm this is the right database,\n\
                         then use the key from `brainiak api-key` on the original install\n\
                         (or your BRAINIAK_API_KEY override)."
                    );
                }
                // Key matches: mark adoption and ensure the config file exists.
                storage.put_config("db_adopted_at", &Utc::now().to_rfc3339())?;
                match brainiak_core::config::BrainiakConfig::load(&base) {
                    Ok(_) => println!("config_file: already present"),
                    Err(_) => println!("config_file: parse error — check brainiak.json"),
                }
                brainiak_core::config::BrainiakConfig::scaffold(&base)?;
                let ws_count = storage.list_workspaces().map(|v| v.len()).unwrap_or(0);
                println!("adopt_ok: database verified and linked to this installation");
                println!("workspaces_available: {ws_count}");
                println!("next: brainiak api   (start the server; use the same key in clients)");
            }
        },
        #[cfg(feature = "full")]
        Commands::Run {
            task,
            json,
            max_steps,
            provider: model_provider,
        } => {
            // Audit F9 fix-up: the printer task must spawn inside the tokio
            // runtime — build everything inside `block_on`.
            let rt = tokio::runtime::Runtime::new()?;
            let result = rt.block_on(async move {
                let (tx, mut rx) =
                    tokio::sync::mpsc::channel::<brainiak_harness::HarnessEvent>(128);
                let printer = tokio::spawn(async move {
                    while let Some(event) = rx.recv().await {
                        if json {
                            println!("{}", serde_json::to_string(&event).unwrap_or_default());
                        } else {
                            eprintln!("[{}]", event.name());
                            match &event {
                                brainiak_harness::HarnessEvent::StreamDelta { text } => {
                                    print!("{text}");
                                }
                                brainiak_harness::HarnessEvent::TaskFinished {
                                    status,
                                    summary,
                                } => {
                                    println!("\n== {status:?}: {summary}");
                                }
                                _ => {}
                            }
                        }
                    }
                });

                // Audit F9: index the real CWD so the harness reaches actual
                // workspace content (an empty IndexOutput made every read/search
                // tool useless). Failure falls back to an empty index — the run
                // still works for non-indexed tools (terminal, files, memory).
                let index = match tokio::task::spawn_blocking(|| {
                    let cwd = std::env::current_dir()?;
                    brainiak_indexer::build_index(&[cwd.to_string_lossy().to_string()])
                })
                .await
                {
                    Ok(Ok(idx)) => std::sync::Arc::new(idx),
                    Ok(Err(e)) => {
                        eprintln!("run: workspace indexing failed ({e}) — using empty index");
                        std::sync::Arc::new(brainiak_indexer::IndexOutput::default())
                    }
                    Err(e) => {
                        eprintln!("run: indexing task failed ({e}) — using empty index");
                        std::sync::Arc::new(brainiak_indexer::IndexOutput::default())
                    }
                };
                let provider = std::sync::Arc::new(
                    brainiak_mcp::harness_provider::McpToolProvider::canonical(
                        index,
                        // db_path must be the auth.db FILE (tools open it
                        // directly) — audit-fix: was passing the directory.
                        storage_base.join("auth.db").to_string_lossy().to_string(),
                    ),
                );
                // Model client from the selected (or first non-test)
                // configured provider.
                let (model_client, model_id) =
                    match load_default_model_client(&storage, model_provider.as_deref()) {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("run: {e}");
                            eprintln!("run: configure one with `brainiak model add` first");
                            return Ok(None);
                        }
                    };
                eprintln!("run: model={model_id}");
                let config = brainiak_harness::HarnessConfig {
                    max_steps,
                    model: Some(model_id),
                    ..Default::default()
                };
                let r =
                    brainiak_harness::Harness::run_task(&task, provider, model_client, config, tx)
                        .await;
                let _ = printer.await;
                r.map(Some)
            });
            let Some((status, output)) = result? else {
                return Ok(());
            };
            if json {
                println!(
                    "{{\"final_status\":\"{:?}\",\"summary\":{}}}",
                    status,
                    serde_json::to_string(&output.summary).unwrap_or_default()
                );
            }
        }
        #[cfg(feature = "full")]
        Commands::Plugins { command } => match command {
            PluginsCommands::List => {
                let dir = brainiak_plugins::discovery::default_plugins_dir();
                let (plugins, errors) = brainiak_plugins::discover_plugins(&dir);
                if plugins.is_empty() && errors.is_empty() {
                    println!(
                        "no plugins — install .wasm + manifest.json into {}",
                        dir.display()
                    );
                }
                for p in &plugins {
                    let enabled = brainiak_plugins::is_plugin_enabled(
                        &|k| storage.get_config(k).ok().flatten(),
                        &p.manifest.name,
                    );
                    println!(
                        "{} v{}  [{}]  tools: {}  perms: {:?}",
                        p.manifest.name,
                        p.manifest.version,
                        if enabled { "enabled" } else { "disabled" },
                        p.manifest
                            .tools
                            .iter()
                            .map(|t| t.name.clone())
                            .collect::<Vec<_>>()
                            .join(", "),
                        p.manifest.permissions,
                    );
                }
                for e in &errors {
                    eprintln!("plugin skipped: {} — {}", e.path.display(), e.message);
                }
            }
            PluginsCommands::Enable { name } => {
                let dir = brainiak_plugins::discovery::default_plugins_dir();
                let (plugins, _) = brainiak_plugins::discover_plugins(&dir);
                let plugin = plugins
                    .iter()
                    .find(|p| p.manifest.name == name)
                    .ok_or_else(|| anyhow!("plugin '{name}' not found in {}", dir.display()))?;
                println!(
                    "plugin '{}' requests permissions: {:?}",
                    name, plugin.manifest.permissions
                );
                println!(
                    "consent recorded — tools now active: {}",
                    plugin
                        .manifest
                        .tools
                        .iter()
                        .map(|t| t.name.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                brainiak_plugins::set_plugin_enabled(
                    &|k, v| storage.put_config(k, v).map_err(|e| anyhow::anyhow!("{e}")),
                    &name,
                    true,
                )?;
                println!("plugin_enabled:{name}");
            }
            PluginsCommands::Disable { name } => {
                brainiak_plugins::set_plugin_enabled(
                    &|k, v| storage.put_config(k, v).map_err(|e| anyhow::anyhow!("{e}")),
                    &name,
                    false,
                )?;
                println!("plugin_disabled:{name}");
            }
            PluginsCommands::Reload => {
                let dir = brainiak_plugins::discovery::default_plugins_dir();
                brainiak_plugins::discovery::ensure_plugins_dir(&dir)?;
                let (plugins, errors) = brainiak_plugins::discover_plugins(&dir);
                println!(
                    "plugins_reloaded: {} ok, {} skipped",
                    plugins.len(),
                    errors.len()
                );
            }
        },
        #[cfg(feature = "full")]
        Commands::Modules { command } => match command {
            ModulesCommands::Install {
                force,
                registry,
                module,
            } => {
                if let (Some(reg), Some(name)) = (registry, module) {
                    // S83-007: registry install — fetch + sha256-verify.
                    let (manifest_url, wasm_url) =
                        brainiak_plugins::registry::registry_urls(&reg, &name);
                    let dir = brainiak_plugins::registry::install_module(
                        &base,
                        &name,
                        |n| {
                            let _ = n;
                            ureq_get(&manifest_url)
                        },
                        |n| {
                            let _ = n;
                            ureq_get_bytes(&wasm_url)
                        },
                    )
                    .map_err(|e| anyhow!("registry install failed: {e}"))?;
                    println!("module_installed: {name} -> {}", dir.display());
                    return Ok(());
                }
                let tools = brainiak_plugins::package_builtin_modules(&base)?;
                let (domains, prompts) = brainiak_plugins::package_domain_modules(&base)?;
                let utils = brainiak_plugins::package_utility_modules(&base)?;
                let (agents, skills) = brainiak_plugins::package_agent_modules(&base)?;
                let drivers = brainiak_plugins::package_drivers(&base)?;
                let (views, schemas) = brainiak_plugins::package_views(&base)?;
                let _ = force; // manifests are deterministic; force reserved for future content dirs
                println!(
                    "modules_installed: tools={tools} domains={domains} utils={utils} agents={agents} drivers={drivers} views={views} prompt_packs={prompts} skill_packs={skills} view_schemas={schemas}"
                );
            }
            ModulesCommands::List => {
                for (category, rel) in [
                    ("tool", "modules/tools"),
                    ("domain", "modules/domains"),
                    ("utility", "modules/utils"),
                    ("agent", "modules/agents"),
                    ("driver", "drivers"),
                    ("view", "views"),
                ] {
                    let dir = base.join(rel);
                    if !dir.exists() {
                        continue;
                    }
                    let entries = fs::read_dir(&dir)?
                        .filter_map(|e| e.ok())
                        .filter(|e| {
                            e.path().is_dir()
                                || e.path().extension().map(|x| x == "json").unwrap_or(false)
                        })
                        .count();
                    println!("{category}: {entries}");
                }
            }
            ModulesCommands::New { name } => {
                // S86-004: scaffold a pdk module crate.
                let valid = name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if !valid || name.is_empty() {
                    anyhow::bail!("module name must be alphanumeric/dash/underscore");
                }
                let dir = std::env::current_dir()?.join(&name);
                if dir.exists() {
                    anyhow::bail!("directory '{}' already exists", dir.display());
                }
                let cargo_name = format!("brainiak-mod-{}", name.replace('-', "_"));
                fs::create_dir_all(dir.join("src"))?;
                fs::write(
                    dir.join("Cargo.toml"),
                    format!(
                        "[package]\nname = \"{cargo_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\nbrainiak-pdk = {{ git = \"https://github.com/Freitas-MA/Brainiak_Memory_System\" }}\nextism-pdk = \"1.4\"\nserde_json = \"1\"\n\n[workspace]\n"
                    ),
                )?;
                fs::write(
                    dir.join("src").join("lib.rs"),
                    "//! <module description>\n\nuse brainiak_pdk::ToolContext;\n\n#[unsafe(no_mangle)]\npub extern \"C\" fn tool_my_tool() -> i32 {\n    let req = extism_pdk::input::<serde_json::Value>().unwrap_or_default();\n    let _ctx = ToolContext::from_request(&req);\n    let args = req.get(\"args\").cloned().unwrap_or_default();\n    let out = brainiak_pdk::ToolOutput::success(serde_json::json!({ \"args\": args }));\n    extism_pdk::output(&out).map(|_| 0).unwrap_or(1)\n}\n",
                )?;
                fs::write(
                    dir.join("manifest.json"),
                    serde_json::to_vec_pretty(&serde_json::json!({
                        "name": name,
                        "version": "0.1.0",
                        "description": "<module description>",
                        "execution": "wasm",
                        "tools": [{"name": "my_tool", "description": "<tool description>", "parameters": {"type": "object"}}],
                        "permissions": [],
                    }))?,
                )?;
                println!(
                    "module_scaffolded:{}\n  next: cd {name} && rustup target add wasm32-wasip1 && cargo build --target wasm32-wasip1",
                    dir.display()
                );
                println!("  guide: docs/module-dev-guide.md");
            }
            ModulesCommands::Update { registry } => {
                // S86-002/S89-002: compare installed modules against registry
                // indexes. Default registry set: official (private,
                // token-injected) + community (public). Env overrides:
                // BRAINIAK_OFFICIAL_REGISTRY, BRAINIAK_COMMUNITY_REGISTRY.
                // S105-002: official registry lives in the private org
                // arcane-D7/brainiak-official-plugins; CI injects a
                // token-bearing URL via BRAINIAK_OFFICIAL_REGISTRY when
                // the deploy key is not available (e.g. public runners).
                let official = std::env::var("BRAINIAK_OFFICIAL_REGISTRY").unwrap_or_else(|_| {
                    "https://raw.githubusercontent.com/arcane-D7/brainiak-official-plugins/main/registry-out"
                        .to_string()
                });
                let community = std::env::var("BRAINIAK_COMMUNITY_REGISTRY").unwrap_or_else(|_| {
                    "https://github.com/Freitas-MA/Brainiak_Memory_System/releases/latest/download"
                        .to_string()
                });
                let registries: Vec<String> = match registry {
                    Some(r) => vec![r],
                    None => vec![official, community],
                };
                // Merge indexes from both registries (official first wins).
                let mut index = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for reg in &registries {
                    let (manifest_url, _) =
                        brainiak_plugins::registry::registry_urls(reg, "_index");
                    let index_url = manifest_url.replace("_index/manifest.json", "index.json");
                    let Ok(raw) = ureq_get(&index_url) else {
                        eprintln!("warning: registry unreachable: {reg}");
                        continue;
                    };
                    let Ok(entries) = brainiak_plugins::update_channel::parse_index(&raw) else {
                        continue;
                    };
                    for e in entries {
                        if seen.insert(e.name.clone()) {
                            index.push(e);
                        }
                    }
                }
                let mut installed: Vec<(String, String)> = Vec::new();
                for cat in ["modules/tools", "modules/domains", "modules/utils"] {
                    let dir = base.join(cat);
                    if !dir.exists() {
                        continue;
                    }
                    for entry in fs::read_dir(&dir)?.filter_map(|e| e.ok()) {
                        let m = entry.path().join("manifest.json");
                        if let Ok(raw) = fs::read_to_string(&m)
                            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
                            && let (Some(n), Some(ver)) = (
                                v.get("name").and_then(|x| x.as_str()),
                                v.get("version").and_then(|x| x.as_str()),
                            )
                        {
                            installed.push((n.to_string(), ver.to_string()));
                        }
                    }
                }
                let (plan, _) =
                    brainiak_plugins::update_channel::check_updates(&index, &installed, 1);
                if plan.is_empty() {
                    println!("modules_up_to_date ({} checked)", installed.len());
                } else {
                    for (entry, major) in &plan {
                        println!(
                            "update_available:{} -> {}{}",
                            entry.name,
                            entry.version,
                            if *major {
                                " [MAJOR — re-consent required]"
                            } else {
                                ""
                            }
                        );
                    }
                }
            }
        },
        #[cfg(feature = "full")]
        Commands::Prompts { command } => match command {
            PromptsCommands::List => {
                let dir = brainiak_plugins::prompts::default_prompts_dir();
                for name in brainiak_plugins::prompts::list_prompts(&dir) {
                    let overridden = dir.join(format!("{name}.md")).exists();
                    println!(
                        "{}  [{}]",
                        name,
                        if overridden { "override" } else { "builtin" }
                    );
                }
            }
            PromptsCommands::Reset { name } => {
                let dir = brainiak_plugins::prompts::default_prompts_dir();
                if brainiak_plugins::prompts::reset_prompt(&dir, &name)? {
                    println!("prompt_reset:{name} (compiled default restored)");
                } else {
                    println!("prompt_not_overridden:{name}");
                }
            }
        },
        #[cfg(feature = "full")]
        Commands::Sessions { command } => match command {
            SessionsCommands::List { limit } => {
                let conn_path = base.join("auth.db");
                let conn = rusqlite::Connection::open(&conn_path)?;
                let sessions = brainiak_harness::memory_store::list_sessions(&conn, limit)?;
                if sessions.is_empty() {
                    println!("no harness sessions yet — run: brainiak run --task \"...\"");
                }
                for s in sessions {
                    println!(
                        "{}  [{}]  {}  (updated {})",
                        &s.session_id[..8.min(s.session_id.len())],
                        s.status,
                        truncate_str(&s.task, 60),
                        s.updated_at
                    );
                }
            }
            SessionsCommands::Report { session_id } => {
                let conn_path = base.join("auth.db");
                let conn = rusqlite::Connection::open(&conn_path)?;
                let session = brainiak_harness::memory_store::get_session(&conn, &session_id)?
                    .ok_or_else(|| anyhow!("session '{session_id}' not found"))?;
                let events_json =
                    brainiak_harness::memory_store::list_session_events(&conn, &session_id)?;
                let events: Vec<brainiak_harness::HarnessEvent> = events_json
                    .iter()
                    .filter_map(|j| serde_json::from_str(j).ok())
                    .collect();
                let metrics =
                    brainiak_harness::metrics::compute_session_metrics(&session_id, &events);
                println!("session:       {}", session.session_id);
                println!("task:          {}", session.task);
                println!("status:        {}", session.status);
                println!("prompt tokens: {}", metrics.total_prompt_tokens);
                println!("output tokens: {}", metrics.total_completion_tokens);
                println!("cache hit:     {:.1}%", metrics.cache_hit_rate * 100.0);
                println!(
                    "tool calls:    {} (errors: {}, rate {:.1}%)",
                    metrics.tool_calls,
                    metrics.tool_errors,
                    metrics.tool_error_rate * 100.0
                );
                println!(
                    "effort mix:    simple={} medium={} complex={} max={}",
                    metrics.effort_mix.simple,
                    metrics.effort_mix.medium,
                    metrics.effort_mix.complex,
                    metrics.effort_mix.max
                );
                println!("est. cost:     ${:.4}", metrics.estimated_cost_usd);
            }
        },
        #[cfg(feature = "full")]
        Commands::Service { command } => match command {
            ServiceCommands::Install { api, mcp } => {
                if !api && !mcp {
                    anyhow::bail!("nothing to install: pass --api and/or --mcp");
                }
                let exe = std::env::current_exe()?;
                let run_key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
                if api {
                    let status = std::process::Command::new("reg")
                        .args([
                            "add",
                            run_key,
                            "/v",
                            "BrainiakApi",
                            "/t",
                            "REG_SZ",
                            "/d",
                            &format!("\"{}\" api --config-from-json", exe.display()),
                            "/f",
                        ])
                        .status()?;
                    if !status.success() {
                        anyhow::bail!("failed to register BrainiakApi autostart");
                    }
                    println!("service_registered: api (Windows Run key, user scope)");
                }
                if mcp {
                    let status = std::process::Command::new("reg")
                        .args([
                            "add",
                            run_key,
                            "/v",
                            "BrainiakMcp",
                            "/t",
                            "REG_SZ",
                            "/d",
                            &format!(
                                "\"{}\" mcp start --transport http --config-from-json",
                                exe.display()
                            ),
                            "/f",
                        ])
                        .status()?;
                    if !status.success() {
                        anyhow::bail!("failed to register BrainiakMcp autostart");
                    }
                    println!("service_registered: mcp (Windows Run key, user scope)");
                }
                println!("note: autostart entries launch on user login. The servers read");
                println!("  brainiak.json (bind, mode, port) so config stays in one file.");
            }
            ServiceCommands::Uninstall => {
                let run_key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
                for name in ["BrainiakApi", "BrainiakMcp"] {
                    let status = std::process::Command::new("reg")
                        .args(["delete", run_key, "/v", name, "/f"])
                        .output()?;
                    if status.status.success() {
                        println!("service_removed: {name}");
                    }
                }
            }
            ServiceCommands::Status => {
                let run_key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
                let output = std::process::Command::new("reg")
                    .args(["query", run_key])
                    .output()?;
                let text = String::from_utf8_lossy(&output.stdout);
                let api_on = text.contains("BrainiakApi");
                let mcp_on = text.contains("BrainiakMcp");
                println!(
                    "autostart_api: {}",
                    if api_on { "registered" } else { "off" }
                );
                println!(
                    "autostart_mcp: {}",
                    if mcp_on { "registered" } else { "off" }
                );
                println!("config_file: {}", base.join("brainiak.json").display());
            }
        },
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
                    // Reassure the user: the update replaced only the binary.
                    // Database, API key, workspaces and memories are untouched
                    // and the same key keeps working after the restart.
                    if let Ok(wss) = storage.list_workspaces() {
                        println!(
                            "update: database intact ({} workspace(s), same API key)",
                            wss.len()
                        );
                    }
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
        #[cfg(feature = "full")]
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
        #[cfg(feature = "full")]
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
        #[cfg(feature = "memory")]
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
        #[cfg(feature = "full")]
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
        #[cfg(feature = "full")]
        Commands::Conversations { command } => {
            commands::conversations::run(&storage, &base, command)?
        }
        #[cfg(feature = "full")]
        Commands::Skills { command } => commands::skills::run(&storage, &base, command)?,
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
