use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub type WorkspaceId = String;
pub type RepoId = String;
pub type ClientId = String;
pub type SessionId = String;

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
