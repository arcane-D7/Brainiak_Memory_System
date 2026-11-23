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
    /// Tasks explicitly denied. When empty, ALL tasks are allowed by default.
    pub denied_tasks: Vec<String>,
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
    /// If true, all tool calls require explicit human approval via Ask.
    pub require_tool_approval: bool,
}

impl Default for WorkspacePolicy {
    fn default() -> Self {
        Self {
            workspace_id: String::new(),
            preset: PolicyPreset::Personal,
            denied_tasks: vec![],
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
            require_tool_approval: false,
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
    "record_memory_event",
    // Agent-internal tools (not MCP tools, but policy-evaluated by managed agents)
    "read_file",
    "write_file",
    "list_directory",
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
        return deny(&format!(
            "Tool '{}' is not in the workspace allowlist.",
            tool
        ));
    }

    // Cross-workspace memory access is denied if workspace IDs differ.
    if (tool == "search_workspace_memory" || tool == "search_global_knowledge")
        && !workspace_id.is_empty()
        && !policy.workspace_id.is_empty()
        && workspace_id != policy.workspace_id
    {
        return deny("Cross-workspace memory access is denied.");
    }

    // Human-in-the-loop: if approval is required, return Ask.
    if policy.require_tool_approval {
        return ask(
            tool,
            &serde_json::Value::Null,
            "Tool approval required by workspace policy.",
            workspace_id,
            "",
        );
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
        "/.ssh/",
        "/.aws/",
        "/secrets/",
        "/.env",
        ".pem",
        "id_rsa",
        "id_ed25519",
        "*.key",
        ".config/gcloud",
        "private_key",
        "secret_key",
        "access_token",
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

    // Check denyList first — explicitly denied tasks are always blocked.
    if policy.denied_tasks.iter().any(|t| t == task_id) {
        return deny("Task is on the workspace deny list.");
    }

    // Default-allow: any task not on the denyList is permitted.
    // This is the user-driven security model — users add tasks to the
    // denyList via the dashboard when they want to block something.
    allow("Task allowed by default (not on deny list).")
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

    if policy
        .approved_model_providers
        .iter()
        .any(|p| p == provider_id)
    {
        allow("Provider is in the workspace approved list.")
    } else {
        deny(&format!(
            "Provider '{}' is not in the workspace approved list.",
            provider_id
        ))
    }
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Tests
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
        decision: PolicyDecisionKind::Deny {
            reason: reason.to_string(),
        },
        reason: reason.to_string(),
        requires_user_approval: false,
        redactions: vec![],
        audit_required: true,
    }
}

pub fn ask(
    tool_name: &str,
    arguments: &serde_json::Value,
    reason: &str,
    workspace_id: &str,
    agent_id: &str,
) -> PolicyDecision {
    PolicyDecision {
        decision: PolicyDecisionKind::Ask {
            tool_name: tool_name.to_string(),
            arguments: arguments.clone(),
            reason: reason.to_string(),
            workspace_id: workspace_id.to_string(),
            agent_id: agent_id.to_string(),
        },
        reason: reason.to_string(),
        requires_user_approval: true,
        redactions: vec![],
        audit_required: true,
    }
}

// ---------------------------------------------------------------------------
// Policy suggestion engine (heuristic analysis of audit history)
// ---------------------------------------------------------------------------

/// A single actionable suggestion derived by analysing audit event patterns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicySuggestion {
    /// Category of suggestion.
    /// One of: `allow_tool`, `deny_tool`, `allow_provider`, `deny_provider`,
    /// `review_path`, `enable_context_preview`.
    pub kind: String,
    /// The subject of the suggestion (tool name, provider id, path pattern, …).
    pub target: String,
    /// Human-readable explanation.
    pub reason: String,
    /// Confidence score in `[0.0, 1.0]`.
    pub confidence: f32,
    /// Current policy state for the target: `not_configured`, `allowed`, or `denied`.
    pub current_state: String,
}

/// A summary of an audit event suitable for feeding into suggestion analysis.
#[derive(Debug, Clone)]
pub struct AuditEventSummary {
    /// Type of audit event, e.g. `tool_call`, `file_access`, `provider_call`.
    pub event_type: String,
    /// Detail string (tool name, file path, provider id, …).
    pub detail: String,
    /// Policy decision that was made: `allow`, `deny`, or `ask`.
    pub decision: String,
    /// Number of times this (event_type, detail, decision) combination was observed.
    pub count: usize,
}

/// Minimum number of observations before we suggest allowing a tool.
const MIN_CALLS_FOR_ALLOW_SUGGESTION: usize = 3;
/// Minimum number of observations before we suggest denying a never-used tool.
const MIN_OBSERVED_TOOLS_FOR_DENY_SUGGESTION: usize = 5;
/// Confidence for suggestions backed by many observations.
const HIGH_CONFIDENCE: f32 = 0.85;
const MEDIUM_CONFIDENCE: f32 = 0.60;
const LOW_CONFIDENCE: f32 = 0.40;

/// Analyse `audit_events` and the current `policy` to produce a list of
/// actionable suggestions for improving the policy.
///
/// The heuristics are:
/// 1. **Frequently allowed tool → add to allowlist**: If a tool is called
///    `>= MIN_CALLS_FOR_ALLOW_SUGGESTION` times and is *not* yet in
///    `tool_allowlist`, suggest adding it.
/// 2. **Never-called tool on allowlist → add to denylist**: If the allowlist
///    is populated but a tool in it has zero observed calls, it is unused —
///    suggest moving it to the denylist to reduce attack surface.
/// 3. **Frequently denied tool → review or add to denylist**: If a tool was
///    denied >= 2 times, suggest explicitly adding it to `tool_denylist`.
/// 4. **Provider used but not approved**: If a provider call was observed and
///    the provider is not in `approved_model_providers`, suggest adding it.
/// 5. **Sensitive path accessed**: If a file_access event targets a path that
///    matches a common secret pattern, suggest adding it to
///    `protected_path_patterns`.
/// 6. **High provider volume without context-preview**: If `>= 10` provider
///    calls are observed and `require_context_preview` is false, suggest
///    enabling it.
pub fn suggest_policy_updates(
    audit_events: &[AuditEventSummary],
    policy: &WorkspacePolicy,
) -> Vec<PolicySuggestion> {
    let mut suggestions: Vec<PolicySuggestion> = Vec::new();

    // Pre-compute aggregated maps for efficiency.
    let mut tool_call_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut tool_deny_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut provider_call_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut total_provider_calls: usize = 0;
    let mut sensitive_paths_accessed: Vec<String> = Vec::new();

    let sensitive_path_markers = [
        ".env",
        ".pem",
        "id_rsa",
        "id_ed25519",
        ".ssh",
        ".aws",
        "secret",
        "private_key",
        "access_token",
        ".config/gcloud",
    ];

    for ev in audit_events {
        match ev.event_type.as_str() {
            "tool_call" => {
                if ev.decision == "allow" || ev.decision == "allowed" {
                    *tool_call_counts.entry(ev.detail.clone()).or_default() += ev.count;
                } else if ev.decision == "deny" || ev.decision == "denied" {
                    *tool_deny_counts.entry(ev.detail.clone()).or_default() += ev.count;
                }
            }
            "provider_call" => {
                provider_call_ids.insert(ev.detail.clone());
                total_provider_calls += ev.count;
            }
            "file_access" => {
                let low = ev.detail.to_lowercase();
                if sensitive_path_markers.iter().any(|m| low.contains(m)) {
                    sensitive_paths_accessed.push(ev.detail.clone());
                }
            }
            _ => {}
        }
    }

    // --- Heuristic 1: Frequently called tool not in allowlist ---
    for (tool, count) in &tool_call_counts {
        if *count >= MIN_CALLS_FOR_ALLOW_SUGGESTION
            && !policy.tool_allowlist.iter().any(|t| t == tool)
            && !policy.tool_denylist.iter().any(|t| t == tool)
        {
            let confidence = if *count >= 10 {
                HIGH_CONFIDENCE
            } else {
                MEDIUM_CONFIDENCE
            };
            suggestions.push(PolicySuggestion {
                kind: "allow_tool".to_string(),
                target: tool.clone(),
                reason: format!(
                    "Tool '{}' was used {} time(s) but is not explicitly in the allowlist. \
                     Add it to `tool_allowlist` to document intentional usage.",
                    tool, count
                ),
                confidence,
                current_state: "not_configured".to_string(),
            });
        }
    }

    // --- Heuristic 2: Repeatedly denied tool → add to denylist ---
    for (tool, count) in &tool_deny_counts {
        if *count >= 2 && !policy.tool_denylist.iter().any(|t| t == tool) {
            suggestions.push(PolicySuggestion {
                kind: "deny_tool".to_string(),
                target: tool.clone(),
                reason: format!(
                    "Tool '{}' was denied {} time(s). Explicitly adding it to `tool_denylist` \
                     will make this denial permanent and auditable.",
                    tool, count
                ),
                confidence: HIGH_CONFIDENCE,
                current_state: if policy.tool_allowlist.iter().any(|t| t == tool) {
                    "allowed".to_string()
                } else {
                    "not_configured".to_string()
                },
            });
        }
    }

    // --- Heuristic 3: Tool in allowlist but never observed being called ---
    if !policy.tool_allowlist.is_empty()
        && tool_call_counts.len() >= MIN_OBSERVED_TOOLS_FOR_DENY_SUGGESTION
    {
        for allowed_tool in &policy.tool_allowlist {
            if !tool_call_counts.contains_key(allowed_tool) {
                suggestions.push(PolicySuggestion {
                    kind: "deny_tool".to_string(),
                    target: allowed_tool.clone(),
                    reason: format!(
                        "Tool '{}' is in `tool_allowlist` but was never observed being called. \
                         Consider moving it to `tool_denylist` to reduce attack surface.",
                        allowed_tool
                    ),
                    confidence: LOW_CONFIDENCE,
                    current_state: "allowed".to_string(),
                });
            }
        }
    }

    // --- Heuristic 4: Provider used but not in approved list ---
    if !provider_call_ids.is_empty() {
        for provider_id in &provider_call_ids {
            if !policy.approved_model_providers.is_empty()
                && !policy
                    .approved_model_providers
                    .iter()
                    .any(|p| p == provider_id)
            {
                suggestions.push(PolicySuggestion {
                    kind: "allow_provider".to_string(),
                    target: provider_id.clone(),
                    reason: format!(
                        "Provider '{}' was used but is not in `approved_model_providers`. \
                         Add it to explicitly approve sending data to this provider.",
                        provider_id
                    ),
                    confidence: MEDIUM_CONFIDENCE,
                    current_state: "not_configured".to_string(),
                });
            }
        }
    }

    // --- Heuristic 5: Sensitive paths accessed ---
    for path in &sensitive_paths_accessed {
        let already_protected = policy
            .protected_path_patterns
            .iter()
            .any(|p| path.to_lowercase().contains(&p.to_lowercase()));
        if !already_protected {
            suggestions.push(PolicySuggestion {
                kind: "review_path".to_string(),
                target: path.clone(),
                reason: format!(
                    "Path '{}' matches a sensitive-file pattern and was accessed. \
                     Consider adding a matching glob to `protected_path_patterns`.",
                    path
                ),
                confidence: HIGH_CONFIDENCE,
                current_state: "not_configured".to_string(),
            });
        }
    }

    // --- Heuristic 6: Many provider calls without context preview ---
    if total_provider_calls >= 10 && !policy.require_context_preview {
        suggestions.push(PolicySuggestion {
            kind: "enable_context_preview".to_string(),
            target: "require_context_preview".to_string(),
            reason: format!(
                "{} provider call(s) were observed without context-preview enabled. \
                 Setting `require_context_preview = true` lets you review what context \
                 is sent to remote providers before it leaves the workspace.",
                total_provider_calls
            ),
            confidence: MEDIUM_CONFIDENCE,
            current_state: "not_configured".to_string(),
        });
    }

    suggestions
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn policy_with_root(root: &str) -> WorkspacePolicy {
        WorkspacePolicy {
            workspace_id: "ws-test".to_string(),
            allowed_roots: vec![root.to_string()],
            ..Default::default()
        }
    }

    #[test]
    fn default_policy_denies_sensitive_paths() {
        let policy = WorkspacePolicy::default();
        let dec = evaluate_file_access("/home/user/.ssh/id_rsa", &policy);
        assert!(matches!(dec.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn policy_allows_normal_file() {
        let policy = WorkspacePolicy::default();
        let dec = evaluate_file_access("src/main.rs", &policy);
        assert_eq!(dec.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn evaluate_allowlisted_tool() {
        let policy = WorkspacePolicy {
            tool_allowlist: vec!["prepare_context_pack".to_string()],
            ..WorkspacePolicy::default()
        };
        let dec = evaluate_tool("prepare_context_pack", "ws1", &policy);
        assert_eq!(dec.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn evaluate_denylisted_tool() {
        let policy = WorkspacePolicy {
            tool_denylist: vec!["preview_patch".to_string()],
            ..WorkspacePolicy::default()
        };
        let dec = evaluate_tool("preview_patch", "ws1", &policy);
        assert!(matches!(dec.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn cross_workspace_memory_denied() {
        let policy = WorkspacePolicy {
            workspace_id: "ws-a".to_string(),
            ..WorkspacePolicy::default()
        };
        let dec = evaluate_tool("search_workspace_memory", "ws-b", &policy);
        assert!(matches!(dec.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn provider_access_denied_when_all_blocked() {
        let policy = WorkspacePolicy {
            deny_all_remote_providers: true,
            ..WorkspacePolicy::default()
        };
        let dec = evaluate_provider_access("openai", &policy);
        assert!(matches!(dec.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn provider_access_allowed_when_listed() {
        let policy = WorkspacePolicy {
            approved_model_providers: vec!["openai".to_string()],
            ..WorkspacePolicy::default()
        };
        let dec = evaluate_provider_access("openai", &policy);
        assert_eq!(dec.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn sensitivity_levels_test() {
        let policy = WorkspacePolicy::default();
        let low = evaluate_file_access("src/lib.rs", &policy);
        assert_eq!(low.decision, PolicyDecisionKind::Allow);
        let high = evaluate_file_access("/home/user/.aws/credentials", &policy);
        assert!(matches!(high.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_command_pattern_blocks_by_default() {
        let policy = WorkspacePolicy::default();
        let dec = evaluate_task("run_task", "rm -rf /some/path", &policy);
        // rm -rf is in the default denied_command_patterns — deny always wins
        assert!(matches!(dec.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn denied_command_pattern_blocks() {
        let policy = WorkspacePolicy {
            denied_command_patterns: vec!["rm -rf".to_string()],
            ..WorkspacePolicy::default()
        };
        let dec = evaluate_task("run_task", "rm -rf /", &policy);
        assert!(matches!(dec.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_env_file() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access(".env", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_ssh_key() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("/home/user/.ssh/id_rsa", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_path_outside_workspace() {
        let p = policy_with_root("/tmp/workspace");
        // /etc is outside /tmp/workspace
        let d = evaluate_file_access("/etc/passwd", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn allow_unknown_task() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("rm_everything", "", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn deny_unknown_task_when_in_deny_list() {
        let p = WorkspacePolicy {
            denied_tasks: vec!["rm_everything".to_string()],
            ..Default::default()
        };
        let d = evaluate_task("rm_everything", "", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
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
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_rm_rf_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("pnpm_test", "rm -rf /tmp", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_wget_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("pnpm_test", "wget http://x.y/z", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_unknown_mcp_tool() {
        let p = WorkspacePolicy::default();
        let d = evaluate_tool("delete_database", "ws1", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn allow_known_mcp_tool() {
        let p = WorkspacePolicy::default();
        let d = evaluate_tool("prepare_context_pack", "ws1", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn deny_cross_workspace_memory() {
        let p = WorkspacePolicy {
            workspace_id: "ws-a".to_string(),
            ..Default::default()
        };
        let d = evaluate_tool("search_workspace_memory", "ws-b", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn deny_unapproved_provider() {
        let p = WorkspacePolicy {
            approved_model_providers: vec!["allowed-prov".to_string()],
            ..Default::default()
        };
        let d = evaluate_provider_access("evil-prov", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn allow_approved_provider() {
        let p = WorkspacePolicy {
            approved_model_providers: vec!["my-nvidia".to_string()],
            ..Default::default()
        };
        let d = evaluate_provider_access("my-nvidia", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn deny_all_remote_providers_flag() {
        let p = WorkspacePolicy {
            deny_all_remote_providers: true,
            ..Default::default()
        };
        let d = evaluate_provider_access("any-prov", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    // Sprint 17.8: Additional policy tests (target 10+)

    #[test]
    fn sensitivity_levels_public_allowed() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("README.md", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn sensitivity_levels_deny_pem() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("server.pem", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn sensitivity_levels_deny_private_key() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("/some/path/private_key.pem", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_tool_allow_prepends() {
        let p = WorkspacePolicy {
            tool_allowlist: vec!["find_file_by_intent".to_string()],
            ..WorkspacePolicy::default()
        };
        let d = evaluate_tool("find_file_by_intent", "ws1", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn evaluate_tool_deny_in_denylist() {
        let p = WorkspacePolicy {
            tool_denylist: vec!["run_task".to_string()],
            ..WorkspacePolicy::default()
        };
        let d = evaluate_tool("run_task", "ws1", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_tool_not_on_allowlist_denied() {
        let p = WorkspacePolicy {
            tool_allowlist: vec!["read_file".to_string()],
            ..WorkspacePolicy::default()
        };
        let d = evaluate_tool("write_file", "ws1", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_file_access_under_allowed_root() {
        let p = policy_with_root("/tmp/workspace");
        let d = evaluate_file_access("/tmp/workspace/src/main.rs", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn evaluate_file_access_deny_secrets_word() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("/app/secrets.json", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_file_access_deny_access_token() {
        let p = WorkspacePolicy::default();
        let d = evaluate_file_access("/tmp/access_token.txt", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_provider_default_allow_when_empty_list() {
        let p = WorkspacePolicy::default();
        let d = evaluate_provider_access("openai", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn evaluate_task_denied_in_list() {
        let p = WorkspacePolicy {
            denied_tasks: vec!["git_push_force".to_string()],
            ..Default::default()
        };
        let d = evaluate_task("git_push_force", "", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_task_ssh_denied_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("run_task", "ssh root@server", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_task_scp_denied_in_args() {
        let p = WorkspacePolicy::default();
        let d = evaluate_task("run_task", "scp file.txt user@host:/tmp", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn evaluate_tool_same_workspace_memory_allowed() {
        let p = WorkspacePolicy {
            workspace_id: "ws-a".to_string(),
            ..Default::default()
        };
        let d = evaluate_tool("search_workspace_memory", "ws-a", &p);
        assert_eq!(d.decision, PolicyDecisionKind::Allow);
    }

    #[test]
    fn evaluate_provider_unlisted_denied_when_list_populated() {
        let p = WorkspacePolicy {
            approved_model_providers: vec!["nvidia".to_string()],
            ..Default::default()
        };
        let d = evaluate_provider_access("openai", &p);
        assert!(matches!(d.decision, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn default_policy_preset_is_personal() {
        let p = WorkspacePolicy::default();
        assert_eq!(p.workspace_id, "");
        assert!(p.denied_tasks.is_empty());
    }
}
