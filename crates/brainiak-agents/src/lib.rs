use anyhow::{Result, anyhow};
use brainiak_core::PolicyDecisionKind;
use brainiak_models::{ChatMessage, ChatRequest, ModelClient, ToolSpec};
use brainiak_policy::{WorkspacePolicy, evaluate_provider_access};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::Mutex;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Approval queue — human-in-the-loop for PolicyDecisionKind::Ask
//
// UX-2703: the queue is persisted to SQLite so pending approvals survive a
// server restart. The process keeps the database path in a global OnceLock
// set at startup (`set_approval_db_path`); when unset the queue falls back
// to the legacy in-memory behaviour (used by unit tests and the runner).
// ---------------------------------------------------------------------------

/// Pending approval request from an agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub id: String,
    pub agent_id: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub reason: String,
    pub workspace_id: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub status: ApprovalStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Denied,
    Expired,
}

lazy_static::lazy_static! {
    static ref APPROVAL_QUEUE: Mutex<Vec<ApprovalRequest>> = Mutex::new(Vec::new());
    /// SQLite database backing the approval queue (UX-2703). When set, all
    /// queue operations read/write through it instead of the in-memory Vec.
    static ref APPROVAL_DB_PATH: Mutex<Option<String>> = Mutex::new(None);
}

/// Point the approval queue at a SQLite database (UX-2703).
///
/// Call once at server startup with the shared `auth.db` path; every
/// subsequent queue operation persists through it.
pub fn set_approval_db_path(path: &str) {
    let mut guard = APPROVAL_DB_PATH
        .lock()
        .expect("approval db path lock poisoned");
    *guard = Some(path.to_string());
}

fn approval_storage() -> Option<brainiak_storage::Storage> {
    let guard = APPROVAL_DB_PATH
        .lock()
        .expect("approval db path lock poisoned");
    guard
        .as_ref()
        .and_then(|p| brainiak_storage::Storage::open(p).ok())
}

fn to_stored(req: &ApprovalRequest) -> brainiak_storage::StoredApprovalRequest {
    brainiak_storage::StoredApprovalRequest {
        id: req.id.clone(),
        agent_id: req.agent_id.clone(),
        tool_name: req.tool_name.clone(),
        arguments: serde_json::to_string(&req.arguments).unwrap_or_else(|_| "{}".into()),
        reason: req.reason.clone(),
        workspace_id: req.workspace_id.clone(),
        created_at: req.created_at.to_rfc3339(),
        expires_at: req.expires_at.to_rfc3339(),
        status: match req.status {
            ApprovalStatus::Pending => "pending",
            ApprovalStatus::Approved => "approved",
            ApprovalStatus::Denied => "denied",
            ApprovalStatus::Expired => "expired",
        }
        .to_string(),
        resolved_at: None,
        resolved_by: None,
    }
}

fn from_stored(row: &brainiak_storage::StoredApprovalRequest) -> Option<ApprovalRequest> {
    Some(ApprovalRequest {
        id: row.id.clone(),
        agent_id: row.agent_id.clone(),
        tool_name: row.tool_name.clone(),
        arguments: serde_json::from_str(&row.arguments).unwrap_or(Value::Null),
        reason: row.reason.clone(),
        workspace_id: row.workspace_id.clone(),
        created_at: DateTime::parse_from_rfc3339(&row.created_at)
            .ok()?
            .with_timezone(&Utc),
        expires_at: DateTime::parse_from_rfc3339(&row.expires_at)
            .ok()?
            .with_timezone(&Utc),
        status: match row.status.as_str() {
            "pending" => ApprovalStatus::Pending,
            "approved" => ApprovalStatus::Approved,
            "denied" => ApprovalStatus::Denied,
            "expired" => ApprovalStatus::Expired,
            _ => return None,
        },
    })
}

/// Submit a tool call for human approval.
pub fn request_approval(
    agent_id: &str,
    tool_name: &str,
    arguments: &serde_json::Value,
    reason: &str,
    workspace_id: &str,
) -> String {
    let id = Uuid::new_v4().to_string();
    let now = Utc::now();
    let request = ApprovalRequest {
        id: id.clone(),
        agent_id: agent_id.to_string(),
        tool_name: tool_name.to_string(),
        arguments: arguments.clone(),
        reason: reason.to_string(),
        workspace_id: workspace_id.to_string(),
        created_at: now,
        expires_at: now + Duration::minutes(5),
        status: ApprovalStatus::Pending,
    };

    // Persisted path first (UX-2703): a crash right after this call still
    // leaves the pending approval visible to the dashboard.
    if let Some(storage) = approval_storage() {
        if let Err(e) = storage.insert_approval_request(&to_stored(&request)) {
            eprintln!("approval queue: failed to persist request {id}: {e}");
        }
        return id;
    }

    if let Ok(mut queue) = APPROVAL_QUEUE.lock() {
        queue.push(request);
    }
    id
}

/// Get all pending approval requests.
pub fn get_pending_approvals() -> Vec<ApprovalRequest> {
    if let Some(storage) = approval_storage() {
        return storage
            .list_approval_requests("pending")
            .unwrap_or_default()
            .iter()
            .filter_map(from_stored)
            .collect();
    }
    if let Ok(queue) = APPROVAL_QUEUE.lock() {
        let now = Utc::now();
        let mut pending: Vec<ApprovalRequest> = queue
            .iter()
            .filter(|r| r.status == ApprovalStatus::Pending)
            .cloned()
            .collect();
        // Expire old requests
        for req in &mut pending {
            if req.expires_at < now {
                req.status = ApprovalStatus::Expired;
            }
        }
        pending
    } else {
        vec![]
    }
}

/// Approve or deny a pending request.
pub fn resolve_approval(request_id: &str, approved: bool) -> Result<bool, String> {
    if let Some(storage) = approval_storage() {
        return storage
            .resolve_approval_request(request_id, approved, "dashboard")
            .map(|_| approved)
            .map_err(|e| e.to_string());
    }
    if let Ok(mut queue) = APPROVAL_QUEUE.lock() {
        if let Some(request) = queue.iter_mut().find(|r| r.id == request_id) {
            if request.status != ApprovalStatus::Pending {
                return Err("request already resolved".to_string());
            }
            if approved {
                if request.expires_at < Utc::now() {
                    request.status = ApprovalStatus::Expired;
                    return Err("request expired".to_string());
                }
                request.status = ApprovalStatus::Approved;
            } else {
                request.status = ApprovalStatus::Denied;
            }
            Ok(approved)
        } else {
            Err("request not found".to_string())
        }
    } else {
        Err("queue lock failed".to_string())
    }
}

// ---------------------------------------------------------------------------
// Agent cancellation (UX-2702)
// ---------------------------------------------------------------------------

/// A registered running agent that can be cancelled from the dashboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningAgent {
    pub agent_id: String,
    pub workspace_id: String,
    pub task: String,
    pub started_at: DateTime<Utc>,
}

lazy_static::lazy_static! {
    /// Per-agent cancellation signal plus run metadata (UX-2702). The sender
    /// half is kept here so the API layer can trigger it; the agent loop
    /// holds the receiver in a `tokio::select!`.
    static ref CANCELLATIONS: Mutex<HashMap<String, (RunningAgent, tokio::sync::oneshot::Sender<()>)>> =
        Mutex::new(HashMap::new());
}

use std::collections::HashMap;

/// RAII registration of a running agent. Dropping it deregisters the agent
/// (normal completion or panic), so the dashboard never shows stale runs.
pub struct AgentRunRegistration {
    agent_id: String,
}

impl Drop for AgentRunRegistration {
    fn drop(&mut self) {
        if let Ok(mut map) = CANCELLATIONS.lock() {
            map.remove(&self.agent_id);
        }
    }
}

/// Register a running agent and obtain its cancellation receiver.
///
/// Returns `None` if the agent_id is already running (the caller should
/// reject duplicate concurrent runs of the same agent).
pub fn register_agent_run(
    agent_id: &str,
    workspace_id: &str,
    task: &str,
) -> Option<(AgentRunRegistration, tokio::sync::oneshot::Receiver<()>)> {
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let mut map = CANCELLATIONS.lock().ok()?;
    if map.contains_key(agent_id) {
        return None; // already running
    }
    let entry = (
        RunningAgent {
            agent_id: agent_id.to_string(),
            workspace_id: workspace_id.to_string(),
            task: task.to_string(),
            started_at: Utc::now(),
        },
        tx,
    );
    map.insert(agent_id.to_string(), entry);
    Some((
        AgentRunRegistration {
            agent_id: agent_id.to_string(),
        },
        rx,
    ))
}

/// Request cancellation of a running agent.
///
/// Idempotent: cancelling an unknown or already-finished agent reports
/// `false` (no-op) instead of failing, so UI double-clicks are harmless.
/// Fires an audit event when a live cancellation happens.
pub fn cancel_agent(agent_id: &str, actor: &str, db_path: &str) -> Result<bool> {
    let tx = {
        let mut map = CANCELLATIONS
            .lock()
            .map_err(|_| anyhow!("cancellation registry lock poisoned"))?;
        match map.remove(agent_id) {
            Some((meta, tx)) => {
                let _ = tx.send(());
                let _ = meta; // metadata only needed by list_running_agents
                true
            }
            None => false,
        }
    };
    if tx {
        // Audit the cancellation (best-effort — audit failure must not
        // block the cancel signal that already fired).
        let event = brainiak_storage::StoredAuditEvent {
            id: Uuid::new_v4().to_string(),
            event_type: "agent_cancelled".to_string(),
            workspace_id: String::new(),
            detail: format!("agent {agent_id} cancelled by {actor}"),
            actor: actor.to_string(),
            decision: "allow".to_string(),
            created_at: Utc::now().to_rfc3339(),
        };
        if let Ok(storage) = brainiak_storage::Storage::open(db_path) {
            let _ = storage.append_audit_event(&event);
        }
    }
    Ok(tx)
}

/// List agents currently registered as running.
pub fn list_running_agents() -> Vec<RunningAgent> {
    match CANCELLATIONS.lock() {
        Ok(map) => map.values().map(|(meta, _)| meta.clone()).collect(),
        Err(_) => vec![],
    }
}

// ---------------------------------------------------------------------------
// Agent role
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ManagedAgentRole {
    ContextLibrarian,
    ErrorLogSummarizer,
    PatchReviewer,
    SafeCoder,
    Custom(String),
}

impl std::fmt::Display for ManagedAgentRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManagedAgentRole::ContextLibrarian => write!(f, "context_librarian"),
            ManagedAgentRole::ErrorLogSummarizer => write!(f, "error_log_summarizer"),
            ManagedAgentRole::PatchReviewer => write!(f, "patch_reviewer"),
            ManagedAgentRole::SafeCoder => write!(f, "safe_coder"),
            ManagedAgentRole::Custom(s) => write!(f, "custom:{s}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Agent profile
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedAgentProfile {
    pub id: String,
    pub workspace_id: String,
    pub role: ManagedAgentRole,
    pub model_provider_id: String,
    pub model_id: String,
    pub system_prompt: Option<String>,
    pub max_steps: u32,
    pub max_context_tokens: u32,
    pub tools_allowed: Vec<String>,
    pub tools_denied: Vec<String>,
    pub require_policy_approval: bool,
}

impl Default for ManagedAgentProfile {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            workspace_id: String::new(),
            role: ManagedAgentRole::SafeCoder,
            model_provider_id: String::new(),
            model_id: String::new(),
            system_prompt: None,
            max_steps: 10,
            max_context_tokens: 8192,
            tools_allowed: vec![],
            tools_denied: vec![],
            require_policy_approval: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Step result
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStep {
    pub step: u32,
    pub tool_called: Option<String>,
    pub tool_args: Option<Value>,
    pub tool_result: Option<Value>,
    pub policy_denied: bool,
    pub model_response: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRunResult {
    pub agent_id: String,
    pub workspace_id: String,
    pub task: String,
    pub steps: Vec<AgentStep>,
    pub final_response: Option<String>,
    pub success: bool,
    pub error: Option<String>,
    /// Terminal state of the run: `completed`, `cancelled`, or `failed`
    /// (UX-2702). Absent/None is treated as completed by older readers.
    #[serde(default)]
    pub status: Option<String>,
}

// ---------------------------------------------------------------------------
// Built-in tool registry for agents
// ---------------------------------------------------------------------------

fn built_in_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "search_workspace".to_string(),
            description: "Search files and symbols in the workspace by query.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Search query"},
                    "max_results": {"type": "integer", "description": "Max results to return", "default": 10}
                },
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "read_file".to_string(),
            description: "Read the content of a file in the workspace.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Relative file path"},
                    "start_line": {"type": "integer", "description": "Start line (1-indexed)"},
                    "end_line": {"type": "integer", "description": "End line (1-indexed)"}
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "finish".to_string(),
            description:
                "Signal that the agent has completed its task. Call with the final answer."
                    .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "answer": {"type": "string", "description": "The final answer or result"}
                },
                "required": ["answer"]
            }),
        },
    ]
}

fn default_system_prompt(role: &ManagedAgentRole) -> String {
    match role {
        ManagedAgentRole::ContextLibrarian => {
            "You are a Context Librarian. Your job is to find and summarize relevant code context. \
             Search the workspace, read files, and return a concise, structured context summary. \
             Call 'finish' when done."
                .to_string()
        }
        ManagedAgentRole::ErrorLogSummarizer => {
            "You are an Error Log Summarizer. Analyze the provided logs, group errors by type, \
             identify root causes, and produce a structured summary with recommended next steps. \
             Call 'finish' when done."
                .to_string()
        }
        ManagedAgentRole::PatchReviewer => {
            "You are a Patch Reviewer. Review the provided code patch for correctness, security, \
             style, and potential bugs. Provide specific, actionable feedback. \
             Call 'finish' when done."
                .to_string()
        }
        ManagedAgentRole::SafeCoder => {
            "You are a Safe Coder. You may only write code, run tests, and lint. \
             Never delete files, push code, or modify infrastructure. \
             Call 'finish' when your code changes are complete."
                .to_string()
        }
        ManagedAgentRole::Custom(name) => {
            format!(
                "You are a managed agent with role '{name}'. Complete the assigned task and call 'finish' when done."
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Dispatch a tool call from the agent
// ---------------------------------------------------------------------------

fn dispatch_tool(
    tool_name: &str,
    args: &Value,
    index: &brainiak_indexer::IndexOutput,
    cwd: &str,
) -> Value {
    match tool_name {
        "search_workspace" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let max = args
                .get("max_results")
                .and_then(|v| v.as_u64())
                .unwrap_or(10) as usize;
            let results: Vec<Value> = index
                .files
                .iter()
                .filter(|f| f.to_lowercase().contains(&query.to_lowercase()))
                .take(max)
                .map(|f| json!(f))
                .collect();
            json!({ "results": results, "count": results.len() })
        }
        "read_file" => {
            let path_str = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            // Security: only allow relative paths that exist in the index.
            // Build the absolute path by joining the workspace root so that
            // the file can actually be found on disk regardless of process CWD.
            let is_in_index = index.files.iter().any(|f| f.ends_with(path_str));
            if !is_in_index {
                return json!({ "error": "file not in workspace index" });
            }
            let abs_path = std::path::Path::new(cwd).join(path_str);
            let start = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let end = args.get("end_line").and_then(|v| v.as_u64());
            match std::fs::read_to_string(&abs_path) {
                Ok(content) => {
                    // Optionally slice to requested line range.
                    let lines: Vec<&str> = content.lines().collect();
                    let from = start.saturating_sub(1).min(lines.len());
                    let to = end
                        .map(|e| (e as usize).min(lines.len()))
                        .unwrap_or(lines.len());
                    let slice = lines[from..to].join("\n");
                    json!({ "content": slice })
                }
                Err(e) => json!({ "error": e.to_string() }),
            }
        }
        "run_task" => {
            let task = args.get("task").and_then(|v| v.as_str()).unwrap_or("");
            match brainiak_sandbox::run_task(task, args, cwd) {
                Ok(result) => json!({
                    "status": result.status,
                    "exit_code": result.exit_code,
                    "summary": result.summary,
                    "output": result.redacted_output,
                }),
                Err(e) => json!({ "error": e.to_string() }),
            }
        }
        _ => json!({ "error": format!("unknown tool: {}", tool_name) }),
    }
}

// ---------------------------------------------------------------------------
// Core agent loop
// ---------------------------------------------------------------------------

/// Run a managed agent with a given profile and task.
/// The agent will use the model to decide which tools to call and loop
/// up to `profile.max_steps` times, then return the result.
pub async fn run_managed_agent(
    profile: &ManagedAgentProfile,
    task: &str,
    index: &brainiak_indexer::IndexOutput,
    policy: &WorkspacePolicy,
    model_client: Arc<dyn ModelClient>,
    workspace_root: &str,
) -> Result<AgentRunResult> {
    run_managed_agent_with_cancel(
        profile,
        task,
        index,
        policy,
        model_client,
        workspace_root,
        None,
    )
    .await
}

/// Run a managed agent with an external cancellation channel (UX-2702).
///
/// The loop races each model call against the cancellation receiver: when
/// the signal fires the run stops at the current step, records the
/// `cancelled` status, and returns (never waits for the provider).
pub async fn run_managed_agent_with_cancel(
    profile: &ManagedAgentProfile,
    task: &str,
    index: &brainiak_indexer::IndexOutput,
    policy: &WorkspacePolicy,
    model_client: Arc<dyn ModelClient>,
    workspace_root: &str,
    cancel: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Result<AgentRunResult> {
    // Split the optional receiver so every iteration can race the SAME
    // signal: `select!` consumes the future without consuming the receiver.
    let mut cancel = cancel;

    let mut result = AgentRunResult {
        agent_id: profile.id.clone(),
        workspace_id: profile.workspace_id.clone(),
        task: task.to_string(),
        steps: vec![],
        final_response: None,
        success: false,
        error: None,
        status: None,
    };

    // Policy gate: check provider access
    let provider_decision = evaluate_provider_access(&profile.model_provider_id, policy);
    if let PolicyDecisionKind::Deny { .. } = provider_decision.decision {
        result.error = Some(format!(
            "policy denied provider '{}': {}",
            profile.model_provider_id, provider_decision.reason
        ));
        return Ok(result);
    }

    let system_prompt = profile
        .system_prompt
        .clone()
        .unwrap_or_else(|| default_system_prompt(&profile.role));

    // Filter tools by allowed/denied lists
    let available_tools: Vec<ToolSpec> = built_in_tools()
        .into_iter()
        .filter(|t| {
            let allowed =
                profile.tools_allowed.is_empty() || profile.tools_allowed.contains(&t.name);
            let denied = profile.tools_denied.contains(&t.name);
            allowed && !denied
        })
        .collect();

    let mut messages: Vec<ChatMessage> = vec![
        ChatMessage {
            role: "system".to_string(),
            content: system_prompt,
            tool_call_id: None,
            tool_calls: None,
        },
        ChatMessage {
            role: "user".to_string(),
            content: task.to_string(),
            tool_call_id: None,
            tool_calls: None,
        },
    ];

    for step_num in 0..profile.max_steps {
        let request = ChatRequest {
            model: profile.model_id.clone(),
            messages: messages.clone(),
            max_tokens: Some(profile.max_context_tokens.min(4096)),
            tools: Some(available_tools.clone()),
            tool_choice: Some("auto".to_string()),
            ..Default::default()
        };

        let resilient = brainiak_models::ResilientModelClient::new(model_client.clone());
        let chat_fut = resilient.chat(request);
        let response = match cancel.take() {
            Some(mut rx) => {
                tokio::select! {
                    biased;
                    _ = &mut rx => {
                        // UX-2702: cancellation fired — stop immediately.
                        result.status = Some("cancelled".to_string());
                        result.error = Some("agent cancelled by user".to_string());
                        result.steps.push(AgentStep {
                            step: step_num,
                            tool_called: None,
                            tool_args: None,
                            tool_result: None,
                            policy_denied: false,
                            model_response: None,
                        });
                        return Ok(result);
                    }
                    response = chat_fut => {
                        // Keep the receiver alive so later steps can cancel too.
                        cancel = Some(rx);
                        response
                    }
                }
            }
            None => chat_fut.await,
        }
        .map_err(|e| anyhow!("model call failed at step {step_num}: {e}"))?;

        // Check for finish or no tool calls
        if response.tool_calls.is_empty() {
            let content = response.content.clone().unwrap_or_default();
            result.steps.push(AgentStep {
                step: step_num,
                tool_called: None,
                tool_args: None,
                tool_result: None,
                policy_denied: false,
                model_response: Some(content.clone()),
            });
            result.final_response = Some(content);
            result.success = true;
            result.status = Some("completed".to_string());
            return Ok(result);
        }

        // Check if the model called "finish" (may be in any position).
        if let Some(finish_tc) = response.tool_calls.iter().find(|tc| tc.name == "finish") {
            let args: Value = serde_json::from_str(&finish_tc.arguments).unwrap_or(Value::Null);
            let answer = args
                .get("answer")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            result.steps.push(AgentStep {
                step: step_num,
                tool_called: Some("finish".to_string()),
                tool_args: Some(args),
                tool_result: None,
                policy_denied: false,
                model_response: response.content,
            });
            result.final_response = Some(answer);
            result.success = true;
            result.status = Some("completed".to_string());
            return Ok(result);
        }

        // Build the OpenAI-compatible tool_calls array to echo back in the
        // assistant message (required by the OpenAI chat completions API).
        let tool_calls_value: Value = response
            .tool_calls
            .iter()
            .map(|tc| {
                json!({
                    "id": tc.id,
                    "type": "function",
                    "function": { "name": tc.name, "arguments": tc.arguments }
                })
            })
            .collect::<Vec<_>>()
            .into();

        // Add assistant message with the tool_calls array (required by OpenAI).
        messages.push(ChatMessage {
            role: "assistant".to_string(),
            content: response.content.clone().unwrap_or_default(),
            tool_call_id: None,
            tool_calls: Some(tool_calls_value),
        });

        // Process ALL tool calls returned by the model (not just the first).
        for tc in &response.tool_calls {
            let tool_decision =
                brainiak_policy::evaluate_tool(&tc.name, &profile.workspace_id, policy);
            let policy_denied = matches!(tool_decision.decision, PolicyDecisionKind::Deny { .. });

            let tool_result = if policy_denied {
                json!({ "error": format!("policy denied tool '{}'", tc.name) })
            } else if matches!(tool_decision.decision, PolicyDecisionKind::Ask { .. }) {
                let args: Value = serde_json::from_str(&tc.arguments).unwrap_or(Value::Null);
                if let PolicyDecisionKind::Ask {
                    tool_name,
                    arguments,
                    reason,
                    workspace_id,
                    agent_id,
                } = &tool_decision.decision
                {
                    let request_id =
                        request_approval(agent_id, tool_name, arguments, reason, workspace_id);

                    // Wait for approval with polling (max 5 minutes)
                    let start = std::time::Instant::now();
                    let timeout = std::time::Duration::from_secs(300);

                    loop {
                        if start.elapsed() > timeout {
                            return Err(anyhow!("approval request {request_id} timed out"));
                        }

                        let pending = get_pending_approvals();
                        if let Some(req) = pending.iter().find(|r| r.id == request_id) {
                            match req.status {
                                ApprovalStatus::Approved => {
                                    break;
                                }
                                ApprovalStatus::Denied => {
                                    return Ok(AgentRunResult {
                                        agent_id: profile.id.clone(),
                                        workspace_id: profile.workspace_id.clone(),
                                        task: task.to_string(),
                                        steps: vec![AgentStep {
                                            step: step_num,
                                            tool_called: Some(tool_name.clone()),
                                            tool_args: Some(args.clone()),
                                            tool_result: None,
                                            policy_denied: true,
                                            model_response: response.content.clone(),
                                        }],
                                        final_response: None,
                                        success: false,
                                        error: Some(format!("tool {tool_name} was denied by user")),
                                        status: Some("completed".to_string()),
                                    });
                                }
                                ApprovalStatus::Expired => {
                                    return Err(anyhow!("approval request {request_id} expired"));
                                }
                                _ => {
                                    tokio::time::sleep(tokio::time::Duration::from_millis(500))
                                        .await;
                                }
                            }
                        } else {
                            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
                        }
                    }
                }
                // After approval, execute the tool
                dispatch_tool(&tc.name, &args, index, workspace_root)
            } else {
                let args: Value = serde_json::from_str(&tc.arguments).unwrap_or(Value::Null);
                dispatch_tool(&tc.name, &args, index, workspace_root)
            };

            result.steps.push(AgentStep {
                step: step_num,
                tool_called: Some(tc.name.clone()),
                tool_args: serde_json::from_str(&tc.arguments).ok(),
                tool_result: Some(tool_result.clone()),
                policy_denied,
                model_response: response.content.clone(),
            });

            // Feed each tool result back with the matching tool_call_id.
            messages.push(ChatMessage {
                role: "tool".to_string(),
                content: serde_json::to_string(&tool_result)?,
                tool_call_id: Some(tc.id.clone()),
                tool_calls: None,
            });
        }
    }

    result.error = Some(format!("agent exhausted max_steps ({})", profile.max_steps));
    result.status = Some("completed".to_string());
    Ok(result)
}

// ---------------------------------------------------------------------------
// Factory helpers
// ---------------------------------------------------------------------------

/// Build a ManagedAgentProfile from primitive params. Does NOT make network calls.
pub fn build_agent_profile(
    workspace_id: &str,
    role: ManagedAgentRole,
    model_provider_id: &str,
    model_id: &str,
    max_steps: u32,
) -> ManagedAgentProfile {
    ManagedAgentProfile {
        id: Uuid::new_v4().to_string(),
        workspace_id: workspace_id.to_string(),
        role,
        model_provider_id: model_provider_id.to_string(),
        model_id: model_id.to_string(),
        max_steps,
        max_context_tokens: 8192,
        ..Default::default()
    }
}

/// Parse a role string to ManagedAgentRole.
pub fn parse_role(s: &str) -> ManagedAgentRole {
    match s {
        "context_librarian" => ManagedAgentRole::ContextLibrarian,
        "error_log_summarizer" => ManagedAgentRole::ErrorLogSummarizer,
        "patch_reviewer" => ManagedAgentRole::PatchReviewer,
        "safe_coder" => ManagedAgentRole::SafeCoder,
        other => ManagedAgentRole::Custom(other.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_indexer::IndexOutput;

    #[test]
    fn parse_role_known() {
        assert_eq!(
            parse_role("context_librarian"),
            ManagedAgentRole::ContextLibrarian
        );
        assert_eq!(parse_role("safe_coder"), ManagedAgentRole::SafeCoder);
    }

    #[test]
    fn parse_role_custom() {
        match parse_role("my_custom_agent") {
            ManagedAgentRole::Custom(s) => assert_eq!(s, "my_custom_agent"),
            _ => panic!("expected custom"),
        }
    }

    #[test]
    fn build_profile_defaults() {
        let p = build_agent_profile("ws1", ManagedAgentRole::SafeCoder, "openai", "gpt-4o", 5);
        assert_eq!(p.workspace_id, "ws1");
        assert_eq!(p.model_id, "gpt-4o");
        assert_eq!(p.max_steps, 5);
        assert!(p.require_policy_approval);
    }

    #[test]
    fn dispatch_unknown_tool_returns_error() {
        let index = IndexOutput::default();
        let result = dispatch_tool("rm_rf", &json!({}), &index, ".");
        assert!(result.get("error").is_some());
    }

    #[test]
    fn dispatch_run_task_unknown_denied() {
        let index = IndexOutput::default();
        let result = dispatch_tool("run_task", &json!({"task": "rm -rf /"}), &index, ".");
        assert!(result.get("error").is_some());
    }

    #[test]
    fn dispatch_run_task_real_sandbox_path() {
        // Verifies the real sandbox is called (not the old mock).
        // git_status runs `git status --short` — always available in CI.
        let index = IndexOutput::default();
        let result = dispatch_tool("run_task", &json!({"task": "git_status"}), &index, ".");
        // Real sandbox always returns exit_code; mock never did.
        assert!(
            result.get("exit_code").is_some(),
            "expected real sandbox response, got: {result}"
        );
    }

    // ── UX-2703: persisted approval queue ──────────────────────────────────

    #[test]
    fn approval_queue_persists_across_db_reopen() {
        // Serialise tests that swap the global APPROVAL_DB_PATH.
        let _lock = APPROVAL_TEST_MUTEX
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_string();
        {
            set_approval_db_path(&path);
            let id = request_approval(
                "agent-x",
                "run_task",
                &json!({"task": "cargo test"}),
                "needs approval",
                "ws-1",
            );
            let pending = get_pending_approvals();
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].id, id);
        }
        // Simulated restart: storage is reopened from the same file inside
        // approval_storage(), and the pending request must still be there.
        let pending = get_pending_approvals();
        assert_eq!(
            pending.len(),
            1,
            "pending approvals must survive storage reopen (UX-2703)"
        );
        assert_eq!(pending[0].agent_id, "agent-x");
        assert_eq!(pending[0].status, ApprovalStatus::Pending);
        // Reset the global db path so other tests use the in-memory queue.
        *(APPROVAL_DB_PATH.lock().unwrap()) = None;
    }

    #[test]
    fn resolve_via_db_updates_status() {
        // Serialise tests that swap the global APPROVAL_DB_PATH.
        let _lock = APPROVAL_TEST_MUTEX
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_string();
        set_approval_db_path(&path);
        let id = request_approval("agent-y", "apply_patch", &json!({}), "write", "ws-2");
        resolve_approval(&id, true).expect("approve should succeed");
        assert!(get_pending_approvals().is_empty());
        *(APPROVAL_DB_PATH.lock().unwrap()) = None;
    }

    // ── UX-2702: agent cancellation ────────────────────────────────────────

    #[tokio::test]
    // The std mutex only serialises this test against the other CANCELLATIONS
    // tests; it is never contended by a runtime worker, so holding it across
    // the await is deliberate here.
    #[allow(clippy::await_holding_lock)]
    async fn cancel_agent_signals_running_run() {
        // Serialise tests that touch the global CANCELLATIONS registry.
        let _lock = CANCEL_TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());

        let (_reg, rx) = register_agent_run("agent-c1", "ws-1", "long task")
            .expect("registration must succeed for a fresh agent");
        assert!(
            list_running_agents()
                .iter()
                .any(|a| a.agent_id == "agent-c1")
        );

        // No db file needed for the signal itself; pass a temp path so the
        // audit write is exercised harmlessly.
        let db = tempfile::NamedTempFile::new().unwrap();
        let cancelled = cancel_agent("agent-c1", "tester", db.path().to_str().unwrap())
            .expect("cancel must not error");
        assert!(cancelled, "a running agent must report cancelled=true");

        // The agent loop would be parked in select!; the receiver fires.
        let fired = tokio::time::timeout(std::time::Duration::from_secs(1), rx).await;
        assert!(fired.is_ok(), "cancellation signal must fire immediately");
    }

    #[tokio::test]
    async fn cancel_agent_is_idempotent_for_finished_agent() {
        let _lock = CANCEL_TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());

        let (reg, _rx) = register_agent_run("agent-c2", "ws-1", "task").unwrap();
        drop(reg); // run finished — registration cleaned up
        let db = tempfile::NamedTempFile::new().unwrap();
        let cancelled = cancel_agent("agent-c2", "tester", db.path().to_str().unwrap())
            .expect("cancel of a finished agent is a no-op, not an error");
        assert!(!cancelled, "cancelling a finished agent reports false");
    }

    #[test]
    fn duplicate_run_of_same_agent_rejected() {
        let _lock = CANCEL_TEST_MUTEX.lock().unwrap_or_else(|p| p.into_inner());

        let reg = register_agent_run("agent-c3", "ws-1", "task");
        assert!(reg.is_some());
        let dup = register_agent_run("agent-c3", "ws-1", "task again");
        assert!(dup.is_none(), "duplicate concurrent run must be rejected");
        drop(reg);
        let again = register_agent_run("agent-c3", "ws-1", "task after finish");
        assert!(
            again.is_some(),
            "after deregistration the agent can run again"
        );
    }

    lazy_static::lazy_static! {
        /// Tests touching CANCELLATIONS run one at a time.
        static ref CANCEL_TEST_MUTEX: Mutex<()> = Mutex::new(());
        /// Tests that swap the global APPROVAL_DB_PATH run one at a time.
        static ref APPROVAL_TEST_MUTEX: Mutex<()> = Mutex::new(());
    }
}
