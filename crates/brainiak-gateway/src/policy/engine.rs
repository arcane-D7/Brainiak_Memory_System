use crate::security::audit::PolicyAuditLogger;
use crate::security::scanner::SecretType;
use brainiak_core::PolicyDecisionKind;

/// The type of content being evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentType {
    Code,
    Documentation,
    Configuration,
    Secrets,
    PrivateKey,
    Pii,
    Generic,
}

/// The request mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestMode {
    Sync,
    Streaming,
}

/// The approval state for human-in-the-loop.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ApprovalState {
    #[default]
    NotRequired,
    Pending,
    Approved,
    Denied,
}

/// All inputs to the policy engine.
#[derive(Debug, Clone, Default)]
pub struct PolicyInputs {
    pub content_type: Option<ContentType>,
    pub file_path: Option<String>,
    pub secret_type: Option<SecretType>,
    pub workspace_id: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub request_mode: Option<RequestMode>,
    pub tool_call: Option<String>,
    pub risk_score: f64,
    pub user_approval_state: ApprovalState,
    pub context_size: usize,
}

/// The unified policy decision.
#[derive(Debug, Clone)]
pub struct PolicyDecision {
    pub kind: PolicyDecisionKind,
    pub reason: String,
    pub audit_required: bool,
}

impl PolicyDecision {
    pub fn allow() -> Self {
        Self {
            kind: PolicyDecisionKind::Allow,
            reason: "Allowed by policy".to_string(),
            audit_required: false,
        }
    }

    pub fn block(reason: &str) -> Self {
        Self {
            kind: PolicyDecisionKind::Deny {
                reason: reason.to_string(),
            },
            reason: reason.to_string(),
            audit_required: true,
        }
    }

    pub fn redact(reason: &str) -> Self {
        Self {
            kind: PolicyDecisionKind::Redact,
            reason: reason.to_string(),
            audit_required: true,
        }
    }

    pub fn local_only(reason: &str) -> Self {
        Self {
            kind: PolicyDecisionKind::LocalOnly {
                reason: reason.to_string(),
            },
            reason: reason.to_string(),
            audit_required: true,
        }
    }

    pub fn summarize(reason: &str) -> Self {
        Self {
            kind: PolicyDecisionKind::Summarize {
                reason: reason.to_string(),
            },
            reason: reason.to_string(),
            audit_required: true,
        }
    }

    pub fn ask_approval(reason: &str) -> Self {
        Self {
            kind: PolicyDecisionKind::Ask {
                tool_name: String::new(),
                arguments: serde_json::Value::Null,
                reason: reason.to_string(),
                workspace_id: String::new(),
                agent_id: String::new(),
            },
            reason: reason.to_string(),
            audit_required: true,
        }
    }
}

/// The unified policy engine — accepts all inputs and returns a unified decision.
pub struct PolicyEngine {
    audit_logger: std::sync::Arc<PolicyAuditLogger>,
}

impl PolicyEngine {
    pub fn new(audit_logger: std::sync::Arc<PolicyAuditLogger>) -> Self {
        Self { audit_logger }
    }

    /// Evaluates the policy inputs and returns a unified decision.
    pub fn evaluate(&self, inputs: &PolicyInputs) -> PolicyDecision {
        // 1. Block if private key detected and not local
        if inputs.content_type == Some(ContentType::PrivateKey)
            && inputs.provider_id.as_deref() != Some("local")
        {
            let decision =
                PolicyDecision::block("Private key content detected — blocking remote provider");
            self.log_decision(inputs, &decision);
            return decision;
        }

        // 2. LocalOnly if secret-heavy (multiple secrets detected)
        if inputs.secret_type.is_some()
            && inputs.risk_score > 0.7
            && inputs.provider_id.as_deref() != Some("local")
        {
            let decision = PolicyDecision::local_only(
                "High-risk secret content — routing to local model only",
            );
            self.log_decision(inputs, &decision);
            return decision;
        }

        // 3. Summarize if large sensitive content
        if inputs.context_size > 10_000 && inputs.risk_score > 0.5 {
            let decision =
                PolicyDecision::summarize("Large sensitive content — summarizing before sending");
            self.log_decision(inputs, &decision);
            return decision;
        }

        // 4. Redact if secrets detected
        if inputs.secret_type.is_some() {
            let decision =
                PolicyDecision::redact("Secrets detected — redacting before provider call");
            self.log_decision(inputs, &decision);
            return decision;
        }

        // 5. Ask approval if required
        if inputs.user_approval_state == ApprovalState::Pending {
            let decision = PolicyDecision::ask_approval("User approval required");
            self.log_decision(inputs, &decision);
            return decision;
        }

        // 6. Default: Allow
        let decision = PolicyDecision::allow();
        self.log_decision(inputs, &decision);
        decision
    }

    fn log_decision(&self, inputs: &PolicyInputs, decision: &PolicyDecision) {
        let event = crate::security::audit::AuditEvent {
            id: uuid::Uuid::new_v4().to_string(),
            request_id: String::new(),
            timestamp: chrono::Utc::now(),
            workspace_id: inputs.workspace_id.clone(),
            provider: inputs.provider_id.clone().unwrap_or_default(),
            model: inputs.model.clone().unwrap_or_default(),
            secrets_detected: if inputs.secret_type.is_some() { 1 } else { 0 },
            secrets_redacted: 0,
            pii_detected: 0,
            blocked_items: if matches!(decision.kind, PolicyDecisionKind::Deny { .. }) {
                1
            } else {
                0
            },
            rehydrated_items: 0,
            policy_decision: format!("{:?}", decision.kind),
            reason: decision.reason.clone(),
        };
        self.audit_logger.log(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::audit::PolicyAuditLogger;

    fn make_inputs() -> PolicyInputs {
        PolicyInputs::default()
    }

    #[test]
    fn test_allow_default() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let decision = engine.evaluate(&make_inputs());
        assert_eq!(decision.kind, PolicyDecisionKind::Allow);
        assert!(!decision.audit_required);
    }

    #[test]
    fn test_block_private_key() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            content_type: Some(ContentType::PrivateKey),
            provider_id: Some("openai".to_string()),
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        assert!(matches!(decision.kind, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn test_local_only_high_risk() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            secret_type: Some(SecretType::OpenAiKey),
            risk_score: 0.8,
            provider_id: Some("openai".to_string()),
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        assert!(matches!(
            decision.kind,
            PolicyDecisionKind::LocalOnly { .. }
        ));
    }

    #[test]
    fn test_summarize_large_sensitive() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            context_size: 20_000,
            risk_score: 0.6,
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        assert!(matches!(
            decision.kind,
            PolicyDecisionKind::Summarize { .. }
        ));
    }

    #[test]
    fn test_redact_secrets() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            secret_type: Some(SecretType::GitHubToken),
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        assert!(matches!(decision.kind, PolicyDecisionKind::Redact));
    }

    #[test]
    fn test_ask_approval() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            user_approval_state: ApprovalState::Pending,
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        assert!(matches!(decision.kind, PolicyDecisionKind::Ask { .. }));
    }

    #[test]
    fn test_local_provider_bypasses_block() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            content_type: Some(ContentType::PrivateKey),
            provider_id: Some("local".to_string()),
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        // Private key with local provider should not be blocked
        assert!(!matches!(decision.kind, PolicyDecisionKind::Deny { .. }));
    }

    #[test]
    fn test_local_provider_bypasses_local_only() {
        let logger = std::sync::Arc::new(PolicyAuditLogger::new());
        let engine = PolicyEngine::new(logger);
        let inputs = PolicyInputs {
            secret_type: Some(SecretType::OpenAiKey),
            risk_score: 0.9,
            provider_id: Some("local".to_string()),
            ..Default::default()
        };
        let decision = engine.evaluate(&inputs);
        // High-risk with local provider should not trigger LocalOnly
        assert!(!matches!(
            decision.kind,
            PolicyDecisionKind::LocalOnly { .. }
        ));
    }

    #[test]
    fn test_policy_decision_constructors() {
        let allow = PolicyDecision::allow();
        assert_eq!(allow.kind, PolicyDecisionKind::Allow);

        let block = PolicyDecision::block("test");
        assert!(matches!(block.kind, PolicyDecisionKind::Deny { .. }));

        let redact = PolicyDecision::redact("test");
        assert_eq!(redact.kind, PolicyDecisionKind::Redact);

        let local = PolicyDecision::local_only("test");
        assert!(matches!(local.kind, PolicyDecisionKind::LocalOnly { .. }));

        let summarize = PolicyDecision::summarize("test");
        assert!(matches!(
            summarize.kind,
            PolicyDecisionKind::Summarize { .. }
        ));

        let ask = PolicyDecision::ask_approval("test");
        assert!(matches!(ask.kind, PolicyDecisionKind::Ask { .. }));
    }
}
