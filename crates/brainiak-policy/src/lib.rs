use brainiak_core::{PolicyDecision, PolicyDecisionKind};
use serde::{Deserialize, Serialize};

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
