use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub type WorkspaceId = String;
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
    Deny,
    Ask,
    Sandbox,
    Redact,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolRequest {
    pub workspace_id: WorkspaceId,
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
    pub task: String,
    pub intent: String,
    pub confidence: f32,
    pub estimated_tokens: usize,
    pub files: Vec<String>,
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
