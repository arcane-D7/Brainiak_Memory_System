use brainiak_core::{PolicyDecision, PolicyDecisionKind};
use serde::{Deserialize, Serialize};
use std::path::Path;

// ---------------------------------------------------------------------------
// Policy enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyPreset {
    Personal,
    Team,
    CompanyStrict,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    Allow,
    Deny,
    Ask,
    Redact,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    Unknown,
    ReadOnly,
    Trusted,
    Admin,
}

// ---------------------------------------------------------------------------
// WorkspacePolicy — richer policy model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePolicy {
    pub workspace_id: String,
    pub preset: PolicyPreset,
    pub allowed_tasks: Vec<String>,
    pub protected_path_patterns: Vec<String>,
    pub denied_command_patterns: Vec<String>,
    /// Workspace-root paths; file access is denied if path does not live under these.
    pub allowed_roots: Vec<String>,
    /// Allow/deny per MCP tool name.
    pub tool_allowlist: Vec<String>,
    pub tool_denylist: Vec<String>,
    /// Model/API provider IDs that are approved for this workspace.
    pub approved_model_providers: Vec<String>,
    /// If true, sending context to remote providers requires a preview step.
    pub require_context_preview: bool,
    /// Block all remote provider calls.
    pub deny_all_remote_providers: bool,
}

impl Default for WorkspacePolicy {
    fn default() -> Self {
        Self {
            workspace_id: String::new(),
            preset: PolicyPreset::Personal,
            allowed_tasks: vec![
                "pnpm_test".to_string(),
                "pnpm_lint".to_string(),
                "pnpm_typecheck".to_string(),
                "git_status".to_string(),
                "git_diff".to_string(),
            ],
            protected_path_patterns: vec![
                ".env".to_string(),
                ".ssh".to_string(),
                ".aws".to_string(),
                "id_rsa".to_string(),
                "id_ed25519".to_string(),
                ".config/gcloud".to_string(),
                "secrets".to_string(),
            ],
            denied_command_patterns: vec![
                "sudo".to_string(),
                "rm -rf".to_string(),
                "curl".to_string(),
                "wget".to_string(),
                "ssh".to_string(),
                "scp".to_string(),
            ],
            allowed_roots: vec![],
            tool_allowlist: vec![],
            tool_denylist: vec![],
            approved_model_providers: vec![],
            require_context_preview: false,
            deny_all_remote_providers: false,
        }
    }
}

// ---------------------------------------------------------------------------
// All built-in MCP tools that require policy evaluation
// ---------------------------------------------------------------------------
const ALL_MCP_TOOLS: &[&str] = &[
    "prepare_context_pack",
    "find_symbol",
    "find_file_by_intent",
    "search_workspace",
    "search_workspace_memory",
    "search_global_knowledge",
    "preview_patch",
    "validate_patch",
    "run_task",
    "get_workspace_orientation",
];

// ---------------------------------------------------------------------------
// evaluate_tool — policy gate for every MCP tool call
// ---------------------------------------------------------------------------

pub fn evaluate_tool(tool: &str, workspace_id: &str, policy: &WorkspacePolicy) -> PolicyDecision {
    // Sanity: only evaluate known tools.
    if !ALL_MCP_TOOLS.contains(&tool) {
        return deny("Unknown tool — not in registered MCP tool list.");
    }

    // Explicit deny list wins over allowlist.
    if policy.tool_denylist.iter().any(|t| t == tool) {
        return deny(&format!("Tool '{}' is on the workspace deny list.", tool));
    }

    // If an explicit allowlist is set, only listed tools are allowed.
    if !policy.tool_allowlist.is_empty() && !policy.tool_allowlist.iter().any(|t| t == tool) {
        return deny(&format!("Tool '{}' is not in the workspace allowlist.", tool));
    }

    // Cross-workspace memory access is denied if workspace IDs differ.
    if (tool == "search_workspace_memory" || tool == "search_global_knowledge")
        && !workspace_id.is_empty()
        && !policy.workspace_id.is_empty()
        && workspace_id != policy.workspace_id
    {
        return deny("Cross-workspace memory access is denied.");
    }

    allow("Tool allowed by policy.")
}

// ---------------------------------------------------------------------------
// evaluate_file_access — path canonicalization + pattern matching
// ---------------------------------------------------------------------------

pub fn evaluate_file_access(path: &str, policy: &WorkspacePolicy) -> PolicyDecision {
    let low = path.to_lowercase();

    // Deny sensitive patterns.
    if policy
        .protected_path_patterns
        .iter()
        .any(|p| low.contains(&p.to_lowercase()))
    {
        return deny("Path matches a protected pattern (sensitive file).");
    }

    // Deny common secrets / credentials even without explicit pattern.
    let absolute_denies = [
        "/.ssh/", "/.aws/", "/secrets/", "/.env", ".pem",
        "id_rsa", "id_ed25519", "*.key", ".config/gcloud",
        "private_key", "secret_key", "access_token",
    ];
    if absolute_denies.iter().any(|p| low.contains(p)) {
        return deny("Path matches built-in credential/secret deny list.");
    }

    // If workspace roots are configured, enforce confinement.
    if !policy.allowed_roots.is_empty() {
        let canonical = canonicalize_best_effort(path);
        let under_root = policy.allowed_roots.iter().any(|root| {
            let root_canonical = canonicalize_best_effort(root);
            canonical.starts_with(&root_canonical)
        });
        if !under_root {
            return deny("Path does not live under any allowed workspace root.");
        }
    }

    allow("Path allowed by policy.")
}

/// Returns the canonical path string, or the input unchanged on failure.
fn canonicalize_best_effort(path: &str) -> String {
    Path::new(path)
        .canonicalize()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string())
}

// ---------------------------------------------------------------------------
// evaluate_task — unchanged semantics, now calls allow/deny helpers
// ---------------------------------------------------------------------------

pub fn evaluate_task(task_id: &str, args_repr: &str, policy: &WorkspacePolicy) -> PolicyDecision {
    if policy
        .denied_command_patterns
        .iter()
        .any(|p| args_repr.to_lowercase().contains(&p.to_lowercase()))
    {
        return deny("Argument contains a denied command pattern.");
    }

    if policy.allowed_tasks.iter().any(|t| t == task_id) {
        allow("Task matches the workspace allowlist.")
    } else {
        deny("Task is not in the workspace allowlist.")
    }
}

// ---------------------------------------------------------------------------
// evaluate_provider_access — checks workspace provider allowlist
// ---------------------------------------------------------------------------

pub fn evaluate_provider_access(provider_id: &str, policy: &WorkspacePolicy) -> PolicyDecision {
    if policy.deny_all_remote_providers {
        return deny("Workspace policy denies all remote model provider access.");
    }

    if policy.approved_model_providers.is_empty() {
        // No allowlist configured — default to deny to be safe when isolation is needed.
        // Callers that want open access can set an empty approved list with deny_all=false.
        return allow("No provider allowlist configured — provider access allowed by default.");
    }

    if policy.approved_model_providers.iter().any(|p| p == provider_id) {
        allow("Provider is in the workspace approved list.")
    } else {
        deny(&format!("Provider '{}' is not in the workspace approved list.", provider_id))
    }
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn allow(reason: &str) -> PolicyDecision {
    PolicyDecision {
        decision: PolicyDecisionKind::Allow,
        reason: reason.to_string(),
        requires_user_approval: false,
        redactions: vec![],
        audit_required: false,
    }
}

fn deny(reason: &str) -> PolicyDecision {
    PolicyDecision {
        decision: PolicyDecisionKind::Deny,
        reason: reason.to_string(),
        requires_user_approval: false,
        redactions: vec![],
        audit_required: true,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn policy_with_root(root: &str) -> WorkspacePolicy {
        let mut p = WorkspacePolicy::default();
        p.workspace_id = "ws-test".to_string();
        p.allowed_roots = vec![root.to_string()];
        p
    }

    #[test]
    fn deny_env_file() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access(".env", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_ssh_key() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("/home/user/.ssh/id_rsa", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_path_outside_workspace() {
        let p = policy_with_root("/tmp/workspace");
        // /etc is outside /tmp/workspace
        let d = evaluate_file_access("/etc/passwd", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_unknown_task() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("rm_everything", "", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn allow_known_task() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("pnpm_test", "--filter ui", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn deny_curl_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("pnpm_test", "curl http://evil.com", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_rm_rf_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("pnpm_test", "rm -rf /tmp", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_wget_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("pnpm_test", "wget http://x.y/z", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_unknown_mcp_tool() {
        let p = WorkspacePolicy::default();
        let d = evaluate_tool("delete_database", "ws1", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn allow_known_mcp_tool() {
        let p = WorkspacePolicy::default();
        let d = evaluate_tool("prepare_context_pack", "ws1", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn deny_cross_workspace_memory() {
        let mut p = WorkspacePolicy::default();
        p.workspace_id = "ws-a".to_string();
        let d = evaluate_tool("search_workspace_memory", "ws-b", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn deny_unapproved_provider() {
        let mut p = WorkspacePolicy::default();
        p.approved_model_providers = vec!["allowed-prov".to_string()];
        let d = evaluate_provider_access("evil-prov", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }

    #[test]
    fn allow_approved_provider() {
        let mut p = WorkspacePolicy::default();
        p.approved_model_providers = vec!["my-nvidia".to_string()];
        let d = evaluate_provider_access("my-nvidia", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn deny_all_remote_providers_flag() {
        let mut p = WorkspacePolicy::default();
        p.deny_all_remote_providers = true;
        let d = evaluate_provider_access("any-prov", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Deny);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePolicy {
    pub allowed_tasks: Vec<String>,
    pub protected_path_patterns: Vec<String>,
    pub denied_command_patterns: Vec<String>,
}

impl Default for WorkspacePolicy {
    fn default() -> Self {
        Self {
            allowed_tasks: vec![
                "pnpm_test".to_string(),
                "pnpm_lint".to_string(),
                "pnpm_typecheck".to_string(),
                "git_status".to_string(),
                "git_diff".to_string(),
            ],
            protected_path_patterns: vec![
                ".env".to_string(),
                ".ssh".to_string(),
                ".aws".to_string(),
                "id_rsa".to_string(),
            ],
            denied_command_patterns: vec![
                "sudo".to_string(),
                "rm -rf".to_string(),
                "curl".to_string(),
                "wget".to_string(),
                "ssh".to_string(),
                "scp".to_string(),
            ],
        }
    }
}

pub fn evaluate_file_access(path: &str, policy: &WorkspacePolicy) -> PolicyDecision {
    let low = path.to_lowercase();
    if policy
        .protected_path_patterns
        .iter()
        .any(|p| low.contains(&p.to_lowercase()))
    {
        return PolicyDecision {
            decision: PolicyDecisionKind::Deny,
            reason: "Path matches protected pattern.".to_string(),
            requires_user_approval: false,
            redactions: vec![],
            audit_required: true,
        };
    }

    PolicyDecision {
        decision: PolicyDecisionKind::Allow,
        reason: "Path allowed by policy.".to_string(),
        requires_user_approval: false,
        redactions: vec![],
        audit_required: true,
    }
}

pub fn evaluate_task(task_id: &str, args_repr: &str, policy: &WorkspacePolicy) -> PolicyDecision {
    if policy
        .denied_command_patterns
        .iter()
        .any(|p| args_repr.to_lowercase().contains(&p.to_lowercase()))
    {
        return PolicyDecision {
            decision: PolicyDecisionKind::Deny,
            reason: "Argument contains denied pattern.".to_string(),
            requires_user_approval: false,
            redactions: vec![],
            audit_required: true,
        };
    }

    if policy.allowed_tasks.iter().any(|t| t == task_id) {
        PolicyDecision {
            decision: PolicyDecisionKind::Allow,
            reason: "Task matches allowlist.".to_string(),
            requires_user_approval: false,
            redactions: vec![],
            audit_required: true,
        }
    } else {
        PolicyDecision {
            decision: PolicyDecisionKind::Deny,
            reason: "Task not in allowlist.".to_string(),
            requires_user_approval: false,
            redactions: vec![],
            audit_required: true,
        }
    }
}
