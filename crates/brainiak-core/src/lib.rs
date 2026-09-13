use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;
use uuid::Uuid;

pub mod config;
pub mod crypto;
pub mod pii;
pub mod tls;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_mode_serde_roundtrip() {
        let modes = vec![
            StorageMode::LocalOnly,
            StorageMode::LocalPlusBackup,
            StorageMode::OnlineOnly,
        ];
        for mode in modes {
            let json = serde_json::to_string(&mode).unwrap();
            let parsed: StorageMode = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, mode);
        }
    }

    #[test]
    fn runtime_mode_serde_roundtrip() {
        let modes = vec![
            RuntimeMode::DeterministicOnly,
            RuntimeMode::ExternalIdeSubagent,
            RuntimeMode::LocalMicroAgent,
            RuntimeMode::Hybrid,
        ];
        for mode in modes {
            let json = serde_json::to_string(&mode).unwrap();
            let parsed: RuntimeMode = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, mode);
        }
    }

    #[test]
    fn auth_mode_parse_valid() {
        assert_eq!(AuthMode::parse("local"), Some(AuthMode::Local));
        assert_eq!(AuthMode::parse("online"), Some(AuthMode::Online));
        assert_eq!(AuthMode::parse("LOCAL"), Some(AuthMode::Local));
        assert_eq!(AuthMode::parse("Online"), Some(AuthMode::Online));
    }

    #[test]
    fn auth_mode_parse_invalid() {
        assert_eq!(AuthMode::parse(""), None);
        assert_eq!(AuthMode::parse("public"), None);
        assert_eq!(AuthMode::parse("0.0.0.0"), None);
    }

    #[test]
    fn auth_mode_resolve_precedence() {
        // flag wins over env over default
        assert_eq!(
            AuthMode::resolve(Some("online"), Some("local")),
            AuthMode::Online
        );
        assert_eq!(AuthMode::resolve(None, Some("online")), AuthMode::Online);
        assert_eq!(AuthMode::resolve(None, None), AuthMode::Local);
    }

    #[test]
    fn auth_mode_bind_addrs() {
        assert_eq!(AuthMode::Local.mcp_bind_addr(7748), "127.0.0.1:7748");
        assert_eq!(AuthMode::Online.mcp_bind_addr(7748), "0.0.0.0:7748");
        assert_eq!(AuthMode::Local.api_bind_addr(7747), "127.0.0.1:7747");
        assert_eq!(AuthMode::Online.api_bind_addr(7747), "0.0.0.0:7747");
    }
    #[test]
    fn test_tool_error_codes() {
        assert_eq!(
            ToolError::NotFound {
                name: "test".into()
            }
            .code(),
            "not_found"
        );
        assert_eq!(ToolError::Timeout { timeout_ms: 1000 }.code(), "timeout");
        assert_eq!(
            ToolError::CommandBlocked {
                command: "rm".into()
            }
            .code(),
            "command_blocked"
        );
    }

    #[test]
    fn test_tool_error_hints() {
        assert!(
            !ToolError::PathTraversal {
                path: "/etc".into()
            }
            .hint()
            .is_empty()
        );
    }
}

pub type WorkspaceId = String;
pub type ProjectId = String;
pub type RepoId = String;
pub type ClientId = String;
pub type SessionId = String;

// --- Model provider type aliases ---
pub type ModelProviderId = String;
pub type ModelId = String;
pub type SecretRef = String;

// --- Graph type aliases ---
pub type GraphNodeId = String;
pub type GraphEdgeId = String;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StorageMode {
    LocalOnly,
    LocalPlusBackup,
    OnlineOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeMode {
    DeterministicOnly,
    ExternalIdeSubagent,
    LocalMicroAgent,
    Hybrid,
}

/// Richer runtime source — use in new configs; keep `RuntimeMode` for backward compat.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentRuntimeSource {
    DeterministicOnly,
    ExternalIdeSubagent,
    LocalMicroAgent,
    ManagedRemoteApi,
    Hybrid,
}

/// Network exposure mode for the Brainiak MCP and API servers.
///
/// - `Local`: bind to 127.0.0.1 only. Auth is recommended but not enforced.
/// - `Online`: bind to 0.0.0.0. Auth via `BRAINIAK_MCP_TOKEN` is mandatory.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    Local,
    Online,
}

impl AuthMode {
    /// Parse from CLI string (accepts "local", "online", or snake_case variants).
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_lowercase().as_str() {
            "local" => Some(AuthMode::Local),
            "online" => Some(AuthMode::Online),
            _ => None,
        }
    }

    /// Resolve mode from explicit flag and optional env var.
    /// Precedence: explicit flag > env var > default.
    pub fn resolve(flag: Option<&str>, env: Option<&str>) -> Self {
        flag.and_then(Self::parse)
            .or_else(|| env.and_then(Self::parse))
            .unwrap_or(AuthMode::Local)
    }

    /// Default socket address for the MCP HTTP server.
    pub fn mcp_bind_addr(&self, port: u16) -> String {
        match self {
            AuthMode::Local => format!("127.0.0.1:{port}"),
            AuthMode::Online => format!("0.0.0.0:{port}"),
        }
    }

    /// Default socket address for the REST API server.
    pub fn api_bind_addr(&self, port: u16) -> String {
        match self {
            AuthMode::Local => format!("127.0.0.1:{port}"),
            AuthMode::Online => format!("0.0.0.0:{port}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Model / API provider types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelProviderKind {
    OpenAiCompatible,
    NvidiaNim,
    OpenRouter,
    OllamaHttp,
    Tgi,
    Vllm,
    CustomHttp,
    /// Anthropic Messages API (S78-001: supports explicit thinking effort +
    /// `cache_control` precise caching).
    Anthropic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderTemplate {
    pub name: String,
    /// Template string, e.g. `"Bearer {secret}"`. Resolved at request time.
    pub value_template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteModelProviderConfig {
    pub id: ModelProviderId,
    pub kind: ModelProviderKind,
    pub base_url: String,
    pub chat_path: String,
    #[serde(default)]
    pub embed_path: String,
    pub models_path: Option<String>,
    /// A secret reference like `env:API_KEY` or `keychain:brainiak/providers/my-provider`.
    /// Never store the raw secret here.
    pub api_key_secret_ref: Option<SecretRef>,
    pub default_model: Option<ModelId>,
    pub supports_tool_calls: bool,
    pub supports_streaming: bool,
    pub supports_json_mode: bool,
    pub extra_headers: Vec<HeaderTemplate>,
    /// SHA-256 hashes (hex) of expected TLS certificates for pinning.
    /// When empty, no pinning is enforced.
    #[serde(default)]
    pub certificate_pins: Vec<String>,
    /// If true, skip TLS certificate verification (for self-signed dev certs only).
    /// WARNING: disables all server identity validation.
    #[serde(default)]
    pub verify_tls: bool,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Graph / Knowledge graph types (Graphify-inspired)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceLevel {
    /// Extracted from AST / imports / symbols — concrete evidence.
    Extracted,
    /// Derived by heuristic or regex — lower confidence.
    Inferred,
    /// Confirmed explicitly by user.
    UserConfirmed,
    /// Excluded by policy decision.
    PolicyDerived,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GraphNodeKind {
    File,
    Symbol,
    Import,
    Test,
    Theme,
    Episode,
    Fact,
    Decision,
    Workspace,
    ExternalDoc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GraphEdgeKind {
    Contains,
    Exports,
    Imports,
    Tests,
    MentionsTheme,
    BelongsToTheme,
    EvidenceFrom,
    RelatesTo,
    DependsOn,
    SemanticallySimilarTo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDecisionKind {
    Allow,
    Deny {
        reason: String,
    },
    Ask {
        tool_name: String,
        arguments: serde_json::Value,
        reason: String,
        workspace_id: String,
        agent_id: String,
    },
    Sandbox,
    Redact,
    /// Route to local model only (for secret-heavy requests).
    LocalOnly {
        reason: String,
    },
    /// Summarize content instead of sending raw (for large sensitive content).
    Summarize {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyDecision {
    pub decision: PolicyDecisionKind,
    pub reason: String,
    pub requires_user_approval: bool,
    pub redactions: Vec<String>,
    pub audit_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub roots: Vec<String>,
    pub storage_mode: StorageMode,
    pub runtime_mode: RuntimeMode,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Project types (multi-project workspace support)
// ---------------------------------------------------------------------------

/// A project inside a workspace — a concrete codebase, repo, or subdirectory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRole {
    Frontend,
    Backend,
    Mobile,
    SharedLibrary,
    DesignSystem,
    Database,
    Infra,
    Docs,
    E2eTests,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub root_path: String,
    pub relative_label: String,
    pub repo_url: Option<String>,
    pub git_remote: Option<String>,
    pub git_branch: Option<String>,
    pub git_commit: Option<String>,
    pub role: ProjectRole,
    pub language_stack_json: Option<String>,
    pub frameworks_json: Option<String>,
    pub package_manager: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A relationship between two projects in the same workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRelation {
    pub id: String,
    pub workspace_id: WorkspaceId,
    pub from_project_id: ProjectId,
    pub to_project_id: ProjectId,
    pub relation_type: String,
    pub reason: String,
    pub source: String,
    pub confidence: f32,
    pub evidence_json: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Index status per project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectIndexStatus {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub last_indexed_at: Option<DateTime<Utc>>,
    pub file_count: u64,
    pub symbol_count: u64,
    pub dependency_count: u64,
    pub git_branch: Option<String>,
    pub git_commit: Option<String>,
    pub dirty_state: bool,
    pub index_version: u16,
    pub index_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolRequest {
    pub workspace_id: WorkspaceId,
    /// Optional project scope. When absent in a multi-project workspace,
    /// the MCP layer will return an ambiguity error asking the caller to
    /// pick a specific project.
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub tool: String,
    pub args: serde_json::Value,
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResponse {
    pub ok: bool,
    pub output: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextPack {
    pub id: String,
    pub workspace_id: WorkspaceId,
    /// The resolved project scope (None for legacy single-project workspaces
    /// or when the caller didn't specify one).
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub task: String,
    pub intent: String,
    pub confidence: f32,
    pub estimated_tokens: usize,
    /// Absolute file paths (internal, for MCP tool execution).
    pub files: Vec<String>,
    /// User-facing display paths: `project_id:relative/path`.
    #[serde(default)]
    pub display_paths: Vec<String>,
    pub symbols: Vec<String>,
    pub snippets: Vec<Snippet>,
    pub tests_to_run: Vec<String>,
    pub prior_decisions: Vec<String>,
    pub risks: Vec<String>,
    pub excluded: Vec<ExcludedItem>,
    // Phase 1 additions
    pub themes: Vec<String>,
    pub related_graph_nodes: Vec<GraphNodeId>,
    pub policy_notes: Vec<String>,
    pub provider_constraints: Vec<String>,
    pub redacted: bool,
    /// PII matches found during content-level scanning of snippets.
    #[serde(default)]
    pub pii_scan_results: Vec<PiiMatch>,
    /// Whether token budget enforcement (greedy drop) was triggered.
    #[serde(default)]
    pub budget_enforced: bool,
    /// Number of tokens dropped by greedy_drop to fit within budget.
    #[serde(default)]
    pub tokens_dropped: usize,
    /// Effective token budget used (max_tokens - POLICY_RESERVE).
    #[serde(default)]
    pub effective_budget: usize,
    /// Delegation hint telling the calling agent how to handle these results.
    /// When embeddings are unavailable, this signals `NeedsAgentReranking`.
    #[serde(default)]
    pub delegation: Option<DelegationHint>,
}

/// A detected PII (personally identifiable information) match in scanned content.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PiiMatch {
    pub kind: String,
    pub matched: String,
}

/// Delegation hint for the calling agent when the context pack needs
/// additional processing (e.g. reranking, human review) before use.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelegationHint {
    pub status: DelegationStatus,
    pub reason: Option<String>,
    pub instructions_for_agent: Option<String>,
    pub suggested_next_actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegationStatus {
    Complete,
    Partial,
    NeedsAgentReranking,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub file: String,
    pub reason: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcludedItem {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: SessionId,
    pub sensitive_unlocked_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub device_id: String,
    pub remember_login_hours: u64,
    pub sensitive_unlock_minutes: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            device_id: Uuid::new_v4().to_string(),
            remember_login_hours: 24,
            sensitive_unlock_minutes: 30,
        }
    }
}

// ---------------------------------------------------------------------------
// Conversation / chat import types
// ---------------------------------------------------------------------------

/// Source of an imported conversation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConversationSource {
    VSCodeCopilot,
    ClaudeCode,
    Cursor,
    Cline,
    CodexCli,
    OpenCode,
    GenericChat,
}

/// A single message in an imported conversation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConversationMessage {
    pub id: String,
    pub conversation_id: String,
    pub message_index: u32,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub tool_calls_json: Option<String>,
    #[serde(default)]
    pub timestamp: Option<DateTime<Utc>>,
    #[serde(default)]
    pub metadata_json: Option<String>,
}

/// A compaction/continuation marker detected in a conversation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionMarker {
    pub id: String,
    pub conversation_id: String,
    pub message_index: u32,
    pub marker_type: String, // compaction, checkpoint, handoff, decision
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    pub detected_automatically: bool,
    pub created_at: DateTime<Utc>,
}

/// An imported conversation (chat session).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub source: ConversationSource,
    #[serde(default)]
    pub source_external_id: Option<String>,
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub message_count: u32,
    pub content_hash: String,
    #[serde(default)]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_message_at: Option<DateTime<Utc>>,
    pub imported_at: DateTime<Utc>,
    #[serde(default)]
    pub last_imported_at: Option<DateTime<Utc>>,
}

/// A record of an import run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConversationImportRun {
    pub id: String,
    pub source_id: String,
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub source_path: Option<String>,
    pub started_at: DateTime<Utc>,
    #[serde(default)]
    pub finished_at: Option<DateTime<Utc>>,
    pub status: String, // running, completed, failed
    pub messages_imported: u32,
    pub messages_skipped: u32,
    #[serde(default)]
    pub errors_json: Option<String>,
}

/// A unified event memory entry linking operational actions to entities.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventMemory {
    pub id: String,
    pub workspace_id: WorkspaceId,
    pub event_type: String,
    pub source: String,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub symbol: Option<String>,
    #[serde(default)]
    pub context_pack_id: Option<String>,
    pub payload_json: String,
    pub sensitivity: String,
    pub created_at: DateTime<Utc>,
}

/// Status of a workflow skill.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SkillStatus {
    Candidate,
    Approved,
    Installed,
    Rejected,
}

/// A workflow skill extracted from conversation patterns and event memory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowSkill {
    pub id: String,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub trigger_conditions: Vec<String>,
    #[serde(default)]
    pub recommended_tools: Vec<String>,
    pub instructions: String,
    #[serde(default)]
    pub source_conversations: Vec<String>,
    #[serde(default)]
    pub source_events: Vec<String>,
    pub confidence: f32,
    pub status: SkillStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Error)]
pub enum BrainiakError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("path traversal: attempted {attempted:?}, allowed root {allowed_root:?}")]
    PathTraversal {
        attempted: PathBuf,
        allowed_root: PathBuf,
    },
}

/// Typed error enum for MCP tool handlers.
///
/// Replaces ad-hoc `anyhow!("...")` strings with structured, matchable errors
/// that serialize to consistent JSON for MCP clients.
#[derive(Debug, Clone, Error)]
pub enum ToolError {
    #[error("missing required parameter: {name}")]
    MissingParam { name: String },

    #[error("unknown tool: {name}")]
    UnknownTool { name: String },

    #[error("invalid input for field '{field}': {message}")]
    InvalidInput { field: String, message: String },

    #[error("database error: {detail}")]
    DbError { detail: String },

    #[error("internal error: {0}")]
    Internal(String),

    // ── Unified variants (UX-4902) ───────────────────────────────────
    #[error("tool not found: {name}")]
    NotFound { name: String },

    #[error("invalid arguments: {field} — {message}")]
    InvalidArgs { field: String, message: String },

    #[error("path escapes workspace boundary: {path}")]
    PathEscape { path: String },

    #[error("path traversal detected: {path}")]
    PathTraversal { path: String },

    #[error("secret policy violation: {path}")]
    SecretPolicy { path: String },

    #[error("approval required for tool: {tool}")]
    ApprovalRequired { tool: String },

    #[error("command blocked by allowlist: {command}")]
    CommandBlocked { command: String },

    #[error("execution timed out after {timeout_ms}ms")]
    Timeout { timeout_ms: u64 },

    #[error("execution error: {0}")]
    Execution(String),
}

impl ToolError {
    /// Error code string for JSON serialization (matches existing MCP protocol).
    pub fn code(&self) -> &'static str {
        match self {
            ToolError::MissingParam { .. } => "missing_param",
            ToolError::UnknownTool { .. } => "unknown_tool",
            ToolError::InvalidInput { .. } => "invalid_input",
            ToolError::DbError { .. } => "db_error",
            ToolError::Internal { .. } => "internal",
            ToolError::NotFound { .. } => "not_found",
            ToolError::InvalidArgs { .. } => "invalid_args",
            ToolError::PathEscape { .. } => "path_escape",
            ToolError::PathTraversal { .. } => "path_traversal",
            ToolError::SecretPolicy { .. } => "secret_policy",
            ToolError::ApprovalRequired { .. } => "approval_required",
            ToolError::CommandBlocked { .. } => "command_blocked",
            ToolError::Timeout { .. } => "timeout",
            ToolError::Execution(_) => "execution_error",
        }
    }

    /// Human-friendly hint for the caller.
    pub fn hint(&self) -> String {
        match self {
            ToolError::MissingParam { name } => {
                format!("Provide the '{}' parameter in the tool request.", name)
            }
            ToolError::UnknownTool { name } => format!(
                "Tool '{}' is not registered. Call tools/list for available tools.",
                name
            ),
            ToolError::InvalidInput { field, message } => {
                format!("Fix the '{}' field: {}", field, message)
            }
            ToolError::DbError { .. } => "Check database path and permissions.".to_string(),
            ToolError::Internal { .. } => {
                "This is an internal error. Check logs for details.".to_string()
            }
            ToolError::NotFound { .. } => {
                "Check the tool name and ensure it's registered.".to_string()
            }
            ToolError::InvalidArgs { .. } => {
                "Check the tool's input schema and provide valid arguments.".to_string()
            }
            ToolError::PathEscape { .. } => {
                "Ensure the path stays within the workspace boundary.".to_string()
            }
            ToolError::PathTraversal { .. } => "Remove '..' from the path.".to_string(),
            ToolError::SecretPolicy { .. } => {
                "This file is protected by the secret policy.".to_string()
            }
            ToolError::ApprovalRequired { .. } => {
                "This tool requires explicit approval.".to_string()
            }
            ToolError::CommandBlocked { .. } => "Use a command from the allowlist.".to_string(),
            ToolError::Timeout { .. } => {
                "Increase the timeout or optimize the command.".to_string()
            }
            ToolError::Execution(_) => "Check the command output for details.".to_string(),
        }
    }
}

impl From<ToolError> for ToolResponse {
    fn from(err: ToolError) -> Self {
        ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": err.code(),
                "message": err.to_string(),
                "hint": err.hint(),
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// From conversions (UX-4902)
// ---------------------------------------------------------------------------

impl From<anyhow::Error> for ToolError {
    fn from(e: anyhow::Error) -> Self {
        Self::Internal(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provenance {
    pub client_id: String,
    pub client_type: String,
    pub transport: String,
    pub workspace_id: String,
    pub repo_id: String,
    pub process_id: u32,
    pub executable_path: String,
    pub session_id: String,
    pub user_approved: bool,
}

// ---------------------------------------------------------------------------
// Agent-first response envelope (Sprint 18)
// ---------------------------------------------------------------------------

/// Metadata attached to every tool response for observability and routing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseMetadata {
    pub timestamp: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub duration_ms: Option<u64>,
}

/// Universal envelope that wraps every tool response in the Brainiak MCP.
///
/// This guarantees that **all** tool outputs are valid, structured JSON with
/// consistent top-level fields (`ok`, `tool`, `data`, `metadata`).  Never
/// returns plain-text responses.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentFirstResponse {
    pub ok: bool,
    pub tool: String,
    pub data: serde_json::Value,
    pub metadata: ResponseMetadata,
}
