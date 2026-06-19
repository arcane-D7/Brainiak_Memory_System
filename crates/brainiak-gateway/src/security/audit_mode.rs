//! Audit-mode controls for the gateway security layer.
//!
//! The audit mode decides which intermediate request/response artifacts are
//! recorded for diagnostics. By default only non-sensitive artifacts are kept;
//! the pre-redaction prompt is never retained to avoid accidentally
//! persisting raw secrets.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Configuration flags for audit-mode persistence.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AuditModeConfig {
    /// Save the raw upstream provider response.
    #[serde(default)]
    pub save_raw_provider_response: bool,
    /// Save the response after sanitization.
    #[serde(default)]
    pub save_sanitized_response: bool,
    /// Save the prompt after redaction has been applied.
    #[serde(default)]
    pub save_prompt_after_redaction: bool,
    /// Save the prompt before redaction is applied.
    #[serde(default)]
    pub save_prompt_before_redaction: bool,
}

/// The audit data captured for a single request.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditData {
    pub request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_response: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sanitized_response: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post_redaction_prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_redaction_prompt: Option<String>,
}

/// A recorded audit entry with its capture timestamp.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditRecord {
    pub request_id: String,
    pub timestamp: DateTime<Utc>,
    pub data: AuditData,
}

/// Runtime audit-mode controller.
#[derive(Debug, Clone, Default)]
pub struct AuditMode {
    config: AuditModeConfig,
}

impl AuditMode {
    /// Builds an `AuditMode` from a configuration.
    pub fn from_config(config: AuditModeConfig) -> Self {
        Self { config }
    }

    /// Returns true when the raw provider response should be saved.
    pub fn should_save_raw_response(&self) -> bool {
        self.config.save_raw_provider_response
    }

    /// Returns true when the sanitized response should be saved.
    pub fn should_save_sanitized_response(&self) -> bool {
        self.config.save_sanitized_response
    }

    /// Returns true when the post-redaction prompt should be saved.
    pub fn should_save_post_redaction_prompt(&self) -> bool {
        self.config.save_prompt_after_redaction
    }

    /// Returns true when the pre-redaction prompt should be saved.
    ///
    /// This is always false by default to avoid capturing secrets.
    pub fn should_save_pre_redaction_prompt(&self) -> bool {
        false
    }

    /// Records audit data, filtering out any fields disabled by the policy.
    ///
    /// The pre-redaction prompt is always cleared regardless of configuration.
    pub fn record_audit_data(&self, request_id: &str, mut data: AuditData) -> AuditRecord {
        if !self.config.save_raw_provider_response {
            data.raw_response = None;
        }
        if !self.config.save_sanitized_response {
            data.sanitized_response = None;
        }
        if !self.config.save_prompt_after_redaction {
            data.post_redaction_prompt = None;
        }
        // Never persist pre-redaction prompts.
        data.pre_redaction_prompt = None;

        AuditRecord {
            request_id: request_id.to_string(),
            timestamp: Utc::now(),
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_data() -> AuditData {
        AuditData {
            request_id: "req-1".to_string(),
            raw_response: Some("raw".to_string()),
            sanitized_response: Some("sanitized".to_string()),
            post_redaction_prompt: Some("post".to_string()),
            pre_redaction_prompt: Some("pre".to_string()),
        }
    }

    #[test]
    fn default_audit_mode_saves_nothing() {
        let mode = AuditMode::default();
        assert!(!mode.should_save_raw_response());
        assert!(!mode.should_save_sanitized_response());
        assert!(!mode.should_save_post_redaction_prompt());
        assert!(!mode.should_save_pre_redaction_prompt());
    }

    #[test]
    fn audit_mode_respects_enabled_flags() {
        let config = AuditModeConfig {
            save_raw_provider_response: true,
            save_sanitized_response: true,
            save_prompt_after_redaction: true,
            save_prompt_before_redaction: true, // should still be ignored by runtime policy
        };
        let mode = AuditMode::from_config(config);

        assert!(mode.should_save_raw_response());
        assert!(mode.should_save_sanitized_response());
        assert!(mode.should_save_post_redaction_prompt());
        assert!(!mode.should_save_pre_redaction_prompt());
    }

    #[test]
    fn record_audit_data_clears_disabled_and_pre_redaction_fields() {
        let mode = AuditMode::default();
        let record = mode.record_audit_data("req-1", sample_data());

        assert_eq!(record.request_id, "req-1");
        assert!(record.data.raw_response.is_none());
        assert!(record.data.sanitized_response.is_none());
        assert!(record.data.post_redaction_prompt.is_none());
        assert!(record.data.pre_redaction_prompt.is_none());
    }

    #[test]
    fn record_audit_data_keeps_enabled_fields() {
        let config = AuditModeConfig {
            save_raw_provider_response: true,
            save_sanitized_response: false,
            save_prompt_after_redaction: true,
            ..Default::default()
        };
        let mode = AuditMode::from_config(config);
        let record = mode.record_audit_data("req-2", sample_data());

        assert_eq!(record.data.raw_response.as_deref(), Some("raw"));
        assert!(record.data.sanitized_response.is_none());
        assert_eq!(record.data.post_redaction_prompt.as_deref(), Some("post"));
        assert!(record.data.pre_redaction_prompt.is_none());
    }

    #[test]
    fn json_serde_roundtrip() {
        let config = AuditModeConfig {
            save_raw_provider_response: true,
            save_sanitized_response: true,
            ..Default::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        let parsed: AuditModeConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
    }
}
