//! Policy audit log — logs all redaction/rehydration events.
//!
//! Every redaction and rehydration event is logged locally for audit purposes.
//! The log stores:
//! - request_id, timestamp, workspace_id
//! - provider, model
//! - secrets_detected, secrets_redacted
//! - pii_detected, blocked_items
//! - rehydrated_items, policy_decision, reason
//!
//! Secrets are NEVER stored in clear text in the audit log — only counts
//! and placeholder IDs are recorded.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A policy audit event — logged for every redaction/rehydration operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: String,
    pub request_id: String,
    pub timestamp: DateTime<Utc>,
    pub workspace_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub secrets_detected: u32,
    pub secrets_redacted: u32,
    pub pii_detected: u32,
    pub blocked_items: u32,
    pub rehydrated_items: u32,
    pub policy_decision: String,
    pub reason: String,
}

impl Default for AuditEvent {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            request_id: String::new(),
            timestamp: Utc::now(),
            workspace_id: None,
            provider: String::new(),
            model: String::new(),
            secrets_detected: 0,
            secrets_redacted: 0,
            pii_detected: 0,
            blocked_items: 0,
            rehydrated_items: 0,
            policy_decision: "allow".to_string(),
            reason: String::new(),
        }
    }
}

impl AuditEvent {
    /// Creates a new audit event for a redaction operation.
    pub fn for_redaction(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        secrets_detected: u32,
        secrets_redacted: u32,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            secrets_detected,
            secrets_redacted,
            policy_decision: "redact".to_string(),
            reason: format!("Redacted {secrets_redacted} of {secrets_detected} detected secrets"),
            ..Default::default()
        }
    }

    /// Creates a new audit event for a rehydration operation.
    pub fn for_rehydration(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        rehydrated_items: u32,
        rejected_invented: u32,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            rehydrated_items,
            blocked_items: rejected_invented,
            policy_decision: "rehydrate".to_string(),
            reason: format!(
                "Rehydrated {rehydrated_items} placeholders, rejected {rejected_invented} invented"
            ),
            ..Default::default()
        }
    }

    /// Creates a new audit event for a blocked request.
    pub fn for_blocked(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        reason: &str,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            policy_decision: "block".to_string(),
            reason: reason.to_string(),
            ..Default::default()
        }
    }

    /// Creates a new audit event for an ALLOW policy decision.
    pub fn for_allow(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        reason: &str,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            policy_decision: "allow".to_string(),
            reason: reason.to_string(),
            ..Default::default()
        }
    }

    /// Creates a new audit event for an ASK_APPROVAL policy decision.
    pub fn for_ask_approval(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        reason: &str,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            policy_decision: "ask_approval".to_string(),
            reason: reason.to_string(),
            ..Default::default()
        }
    }

    /// Creates a new audit event for a LOCAL_ONLY policy decision.
    pub fn for_local_only(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        reason: &str,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            policy_decision: "local_only".to_string(),
            reason: reason.to_string(),
            ..Default::default()
        }
    }

    /// Creates a new audit event for a SUMMARIZE policy decision.
    pub fn for_summarize(
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        reason: &str,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            workspace_id: workspace_id.map(|s| s.to_string()),
            provider: provider.to_string(),
            model: model.to_string(),
            policy_decision: "summarize".to_string(),
            reason: reason.to_string(),
            ..Default::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Logger
// ---------------------------------------------------------------------------

/// A policy audit logger that stores events in memory and optionally
/// persists them to SQLite via `brainiak_storage::Storage`.
pub struct PolicyAuditLogger {
    events: std::sync::Mutex<Vec<AuditEvent>>,
    storage: Option<std::sync::Arc<std::sync::Mutex<brainiak_storage::Storage>>>,
}

impl Default for PolicyAuditLogger {
    fn default() -> Self {
        Self::new()
    }
}

impl PolicyAuditLogger {
    /// Creates a new empty audit logger with no SQLite persistence.
    pub fn new() -> Self {
        Self {
            events: std::sync::Mutex::new(Vec::new()),
            storage: None,
        }
    }

    /// Creates a new audit logger with SQLite persistence.
    pub fn with_storage(
        storage: std::sync::Arc<std::sync::Mutex<brainiak_storage::Storage>>,
    ) -> Self {
        Self {
            events: std::sync::Mutex::new(Vec::new()),
            storage: Some(storage),
        }
    }

    /// Persists an audit event to SQLite if storage is available.
    fn persist_event(&self, event: &AuditEvent) {
        if let Some(ref storage) = self.storage
            && let Ok(s) = storage.lock()
        {
            let stored = brainiak_storage::StoredPolicyAuditEvent {
                id: event.id.clone(),
                request_id: event.request_id.clone(),
                timestamp: event.timestamp.to_rfc3339(),
                workspace_id: event.workspace_id.clone(),
                provider: event.provider.clone(),
                model: event.model.clone(),
                secrets_detected: event.secrets_detected,
                secrets_redacted: event.secrets_redacted,
                pii_detected: event.pii_detected,
                blocked_items: event.blocked_items,
                rehydrated_items: event.rehydrated_items,
                policy_decision: event.policy_decision.clone(),
                reason: event.reason.clone(),
            };
            if let Err(e) = s.append_policy_audit_event(&stored) {
                tracing::warn!(error = %e, "failed to persist audit event to SQLite");
            }
        }
    }

    /// Logs an audit event.
    pub fn log(&self, event: AuditEvent) {
        self.persist_event(&event);
        self.events.lock().unwrap().push(event);
    }

    /// Logs a redaction event.
    pub fn log_redaction(
        &self,
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        secrets_detected: u32,
        secrets_redacted: u32,
    ) {
        let event = AuditEvent::for_redaction(
            request_id,
            workspace_id,
            provider,
            model,
            secrets_detected,
            secrets_redacted,
        );
        self.persist_event(&event);
        self.events.lock().unwrap().push(event);
    }

    /// Logs a rehydration event.
    pub fn log_rehydration(
        &self,
        request_id: &str,
        workspace_id: Option<&str>,
        provider: &str,
        model: &str,
        rehydrated_items: u32,
        rejected_invented: u32,
    ) {
        let event = AuditEvent::for_rehydration(
            request_id,
            workspace_id,
            provider,
            model,
            rehydrated_items,
            rejected_invented,
        );
        self.persist_event(&event);
        self.events.lock().unwrap().push(event);
    }

    /// Returns all events for a specific request ID.
    pub fn get_by_request(&self, request_id: &str) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.request_id == request_id)
            .cloned()
            .collect()
    }

    /// Returns all events for a specific workspace.
    pub fn get_by_workspace(&self, workspace_id: &str) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.workspace_id.as_deref() == Some(workspace_id))
            .cloned()
            .collect()
    }

    /// Returns all events within a time range.
    pub fn get_by_date_range(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.timestamp >= from && e.timestamp <= to)
            .cloned()
            .collect()
    }

    /// Returns all events.
    pub fn get_all(&self) -> Vec<AuditEvent> {
        self.events.lock().unwrap().clone()
    }

    /// Returns the total number of events.
    pub fn len(&self) -> usize {
        self.events.lock().unwrap().len()
    }

    /// Returns true if there are no events.
    pub fn is_empty(&self) -> bool {
        self.events.lock().unwrap().is_empty()
    }

    /// Clears all events.
    pub fn clear(&self) {
        self.events.lock().unwrap().clear();
    }

    /// Returns summary statistics.
    pub fn summary(&self) -> AuditSummary {
        let events = self.events.lock().unwrap();
        let total = events.len() as u32;
        let total_secrets_detected: u32 = events.iter().map(|e| e.secrets_detected).sum();
        let total_secrets_redacted: u32 = events.iter().map(|e| e.secrets_redacted).sum();
        let total_rehydrated: u32 = events.iter().map(|e| e.rehydrated_items).sum();
        let total_blocked: u32 = events.iter().map(|e| e.blocked_items).sum();

        AuditSummary {
            total_events: total,
            total_secrets_detected,
            total_secrets_redacted,
            total_rehydrated_items: total_rehydrated,
            total_blocked_items: total_blocked,
        }
    }
}

/// Summary statistics for audit events.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuditSummary {
    pub total_events: u32,
    pub total_secrets_detected: u32,
    pub total_secrets_redacted: u32,
    pub total_rehydrated_items: u32,
    pub total_blocked_items: u32,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_redaction_creates_event() {
        let logger = PolicyAuditLogger::new();
        logger.log_redaction("req_1", Some("ws_1"), "umans", "kimi", 3, 3);

        let events = logger.get_by_request("req_1");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].secrets_detected, 3);
        assert_eq!(events[0].secrets_redacted, 3);
        assert_eq!(events[0].policy_decision, "redact");
    }

    #[test]
    fn log_rehydration_creates_event() {
        let logger = PolicyAuditLogger::new();
        logger.log_rehydration("req_1", None, "umans", "kimi", 2, 1);

        let events = logger.get_by_request("req_1");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].rehydrated_items, 2);
        assert_eq!(events[0].blocked_items, 1);
        assert_eq!(events[0].policy_decision, "rehydrate");
    }

    #[test]
    fn log_blocked_creates_event() {
        let logger = PolicyAuditLogger::new();
        logger.log(AuditEvent::for_blocked(
            "req_1",
            Some("ws_1"),
            "umans",
            "kimi",
            "Private key detected — request blocked",
        ));

        let events = logger.get_by_request("req_1");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].policy_decision, "block");
        assert!(events[0].reason.contains("Private key"));
    }

    #[test]
    fn get_by_workspace_filters_correctly() {
        let logger = PolicyAuditLogger::new();
        logger.log_redaction("req_1", Some("ws_a"), "umans", "kimi", 1, 1);
        logger.log_redaction("req_2", Some("ws_b"), "umans", "kimi", 1, 1);
        logger.log_redaction("req_3", Some("ws_a"), "umans", "kimi", 1, 1);

        let ws_a_events = logger.get_by_workspace("ws_a");
        assert_eq!(ws_a_events.len(), 2);
    }

    #[test]
    fn get_by_date_range_filters_correctly() {
        let logger = PolicyAuditLogger::new();
        let now = Utc::now();
        let past = now - chrono::Duration::hours(2);
        let future = now + chrono::Duration::hours(2);

        logger.log_redaction("req_1", None, "umans", "kimi", 1, 1);

        let events = logger.get_by_date_range(past, future);
        assert_eq!(events.len(), 1);

        let no_events = logger.get_by_date_range(future, future + chrono::Duration::hours(1));
        assert!(no_events.is_empty());
    }

    #[test]
    fn summary_aggregates_statistics() {
        let logger = PolicyAuditLogger::new();
        logger.log_redaction("req_1", None, "umans", "kimi", 5, 5);
        logger.log_redaction("req_2", None, "umans", "kimi", 3, 2);
        logger.log_rehydration("req_1", None, "umans", "kimi", 4, 1);

        let summary = logger.summary();
        assert_eq!(summary.total_events, 3);
        assert_eq!(summary.total_secrets_detected, 8);
        assert_eq!(summary.total_secrets_redacted, 7);
        assert_eq!(summary.total_rehydrated_items, 4);
        assert_eq!(summary.total_blocked_items, 1);
    }

    #[test]
    fn clear_removes_all_events() {
        let logger = PolicyAuditLogger::new();
        logger.log_redaction("req_1", None, "umans", "kimi", 1, 1);
        assert_eq!(logger.len(), 1);

        logger.clear();
        assert!(logger.is_empty());
    }

    #[test]
    fn get_all_returns_all_events() {
        let logger = PolicyAuditLogger::new();
        logger.log_redaction("req_1", None, "umans", "kimi", 1, 1);
        logger.log_redaction("req_2", None, "umans", "kimi", 1, 1);

        let all = logger.get_all();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn audit_event_has_unique_id() {
        let e1 = AuditEvent::for_redaction("req_1", None, "umans", "kimi", 1, 1);
        let e2 = AuditEvent::for_redaction("req_1", None, "umans", "kimi", 1, 1);
        assert_ne!(e1.id, e2.id);
    }

    #[test]
    fn for_allow_creates_event() {
        let event = AuditEvent::for_allow("req_1", Some("ws_1"), "umans", "kimi", "policy allowed");
        assert_eq!(event.policy_decision, "allow");
        assert_eq!(event.request_id, "req_1");
        assert_eq!(event.reason, "policy allowed");
    }

    #[test]
    fn for_ask_approval_creates_event() {
        let event =
            AuditEvent::for_ask_approval("req_1", None, "umans", "kimi", "needs human approval");
        assert_eq!(event.policy_decision, "ask_approval");
        assert_eq!(event.reason, "needs human approval");
    }

    #[test]
    fn for_local_only_creates_event() {
        let event =
            AuditEvent::for_local_only("req_1", None, "umans", "kimi", "local processing only");
        assert_eq!(event.policy_decision, "local_only");
    }

    #[test]
    fn for_summarize_creates_event() {
        let event = AuditEvent::for_summarize("req_1", None, "umans", "kimi", "summarized");
        assert_eq!(event.policy_decision, "summarize");
    }

    #[test]
    fn with_storage_persists_to_sqlite() {
        let storage = std::sync::Arc::new(std::sync::Mutex::new(
            brainiak_storage::Storage::open(":memory:").unwrap(),
        ));
        let logger = PolicyAuditLogger::with_storage(storage.clone());

        logger.log_redaction("req_sqlite", Some("ws_sqlite"), "umans", "kimi", 5, 5);

        // Verify the event was persisted to SQLite
        let s = storage.lock().unwrap();
        let events = s.list_policy_audit_by_request("req_sqlite").unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].secrets_detected, 5);
        assert_eq!(events[0].secrets_redacted, 5);
        assert_eq!(events[0].policy_decision, "redact");
    }

    #[test]
    fn with_storage_persists_rehydration() {
        let storage = std::sync::Arc::new(std::sync::Mutex::new(
            brainiak_storage::Storage::open(":memory:").unwrap(),
        ));
        let logger = PolicyAuditLogger::with_storage(storage.clone());

        logger.log_rehydration("req_rehydrate", None, "umans", "kimi", 3, 1);

        let s = storage.lock().unwrap();
        let events = s.list_policy_audit_by_request("req_rehydrate").unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].rehydrated_items, 3);
        assert_eq!(events[0].blocked_items, 1);
        assert_eq!(events[0].policy_decision, "rehydrate");
    }

    #[test]
    fn with_storage_persists_custom_event() {
        let storage = std::sync::Arc::new(std::sync::Mutex::new(
            brainiak_storage::Storage::open(":memory:").unwrap(),
        ));
        let logger = PolicyAuditLogger::with_storage(storage.clone());

        let event = AuditEvent::for_allow("req_allow", None, "umans", "kimi", "allowed by policy");
        logger.log(event);

        let s = storage.lock().unwrap();
        let events = s.list_policy_audit_by_request("req_allow").unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].policy_decision, "allow");
    }

    #[test]
    fn events_survive_restart() {
        // Simulate a "restart" by creating a new logger with the same storage
        let storage = std::sync::Arc::new(std::sync::Mutex::new(
            brainiak_storage::Storage::open(":memory:").unwrap(),
        ));

        // First session
        {
            let logger = PolicyAuditLogger::with_storage(storage.clone());
            logger.log_redaction("req_restart", None, "umans", "kimi", 2, 2);
        }

        // Second session (new logger, same storage)
        {
            let logger = PolicyAuditLogger::with_storage(storage.clone());
            logger.log_redaction("req_restart2", None, "umans", "kimi", 1, 1);
        }

        // Events from both sessions should be in SQLite
        let s = storage.lock().unwrap();
        let all = s.search_policy_audit(None, None, None, 100).unwrap();
        assert_eq!(all.len(), 2);
    }
}
