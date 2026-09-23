//! Persistent telemetry storage adapter for the gateway.
//!
//! Wraps `brainiak_storage::Storage` and converts gateway `RequestMetrics` to
//! `StoredTelemetry` rows in the `gateway_telemetry` table.

use crate::telemetry::metrics::RequestMetrics;
use brainiak_storage::{Storage, StorageError, StoredTelemetry};
use chrono::Utc;
use thiserror::Error;
use uuid::Uuid;

/// Error type for gateway telemetry storage operations.
#[derive(Error, Debug)]
pub enum TelemetryStoreError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("missing timestamp")]
    MissingTimestamp,
}

/// Gateway-facing telemetry store.
pub struct TelemetryStore {
    storage: Storage,
}

impl TelemetryStore {
    /// Opens the telemetry store at the given SQLite path.
    pub fn open(path: &str) -> Result<Self, TelemetryStoreError> {
        Ok(Self {
            storage: Storage::open(path)?,
        })
    }

    /// Persists a `RequestMetrics` entry.
    pub fn append_telemetry(&self, metrics: &RequestMetrics) -> Result<(), TelemetryStoreError> {
        let row = Self::to_stored(metrics)?;
        self.storage.append_telemetry(&row)?;
        Ok(())
    }

    /// Lists the most recent telemetry entries.
    pub fn list_telemetry(&self, limit: usize) -> Result<Vec<RequestMetrics>, TelemetryStoreError> {
        let rows = self.storage.list_telemetry(limit)?;
        Ok(rows.into_iter().map(Self::from_stored).collect())
    }

    /// Lists telemetry entries for a specific provider.
    pub fn list_telemetry_by_provider(
        &self,
        provider: &str,
        limit: usize,
    ) -> Result<Vec<RequestMetrics>, TelemetryStoreError> {
        let rows = self.storage.list_telemetry_by_provider(provider, limit)?;
        Ok(rows.into_iter().map(Self::from_stored).collect())
    }

    /// Lists telemetry entries for a specific served model.
    pub fn list_telemetry_by_model(
        &self,
        model: &str,
        limit: usize,
    ) -> Result<Vec<RequestMetrics>, TelemetryStoreError> {
        let rows = self.storage.list_telemetry_by_model(model, limit)?;
        Ok(rows.into_iter().map(Self::from_stored).collect())
    }

    fn to_stored(metrics: &RequestMetrics) -> Result<StoredTelemetry, TelemetryStoreError> {
        Ok(StoredTelemetry {
            id: Uuid::new_v4().to_string(),
            request_id: metrics.request_id.clone(),
            conversation_id: metrics.conversation_id.clone(),
            workspace_id: metrics.workspace_id.clone(),
            provider: metrics.provider.clone(),
            model_requested: metrics.model_requested.clone(),
            model_served: metrics.model_served.clone(),
            status_code: metrics.status_code,
            ttft_ms: metrics.ttft_ms,
            total_latency_ms: metrics.total_latency_ms,
            input_tokens: metrics.input_tokens,
            output_tokens: metrics.output_tokens,
            reasoning_tokens: metrics.reasoning_tokens,
            cache_read_tokens: metrics.cache_read_tokens,
            cache_write_tokens: metrics.cache_write_tokens,
            tokens_per_second: metrics.tokens_per_second,
            retry_count: metrics.retry_count,
            rate_limit_count: metrics.rate_limit_count,
            error_type: metrics.error_type.clone(),
            websearch_provider: metrics.websearch_provider.clone(),
            websearch_used: metrics.websearch_used,
            context_tokens_injected: metrics.context_tokens_injected,
            skills_injected: metrics.skills_injected,
            tools_injected: metrics.tools_injected,
            secrets_redacted: metrics.secrets_redacted,
            streaming: metrics.streaming,
            secrets_detected: metrics.secrets_detected,
            placeholders_rehydrated: metrics.placeholders_rehydrated,
            policy_decision: metrics.policy_decision.clone(),
            context_profile: metrics.context_profile.clone(),
            timestamp: metrics.timestamp.to_rfc3339(),
        })
    }

    fn from_stored(row: StoredTelemetry) -> RequestMetrics {
        RequestMetrics {
            request_id: row.request_id,
            conversation_id: row.conversation_id,
            workspace_id: row.workspace_id,
            provider: row.provider,
            model_requested: row.model_requested,
            model_served: row.model_served,
            status_code: row.status_code,
            ttft_ms: row.ttft_ms,
            total_latency_ms: row.total_latency_ms,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            reasoning_tokens: row.reasoning_tokens,
            cache_read_tokens: row.cache_read_tokens,
            cache_write_tokens: row.cache_write_tokens,
            tokens_per_second: row.tokens_per_second,
            retry_count: row.retry_count,
            rate_limit_count: row.rate_limit_count,
            error_type: row.error_type,
            websearch_provider: row.websearch_provider,
            websearch_used: row.websearch_used,
            context_tokens_injected: row.context_tokens_injected,
            skills_injected: row.skills_injected,
            tools_injected: row.tools_injected,
            secrets_redacted: row.secrets_redacted,
            streaming: row.streaming,
            secrets_detected: row.secrets_detected,
            placeholders_rehydrated: row.placeholders_rehydrated,
            policy_decision: row.policy_decision,
            context_profile: row.context_profile,
            timestamp: row
                .timestamp
                .parse::<chrono::DateTime<Utc>>()
                .unwrap_or_else(|_| Utc::now()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::metrics::RequestMetrics;
    use chrono::Utc;

    fn sample(id: &str) -> RequestMetrics {
        RequestMetrics {
            request_id: id.to_string(),
            conversation_id: Some("conv-1".to_string()),
            workspace_id: Some("ws-1".to_string()),
            provider: "umans".to_string(),
            model_requested: "umans-k2.7".to_string(),
            model_served: "umans-k2.7".to_string(),
            status_code: 200,
            ttft_ms: 45,
            total_latency_ms: 1200,
            input_tokens: 256,
            output_tokens: 512,
            reasoning_tokens: 128,
            cache_read_tokens: 64,
            cache_write_tokens: 0,
            tokens_per_second: 120.0,
            retry_count: 0,
            rate_limit_count: 0,
            error_type: None,
            websearch_provider: Some("tavily".to_string()),
            websearch_used: true,
            context_tokens_injected: 128,
            skills_injected: 2,
            tools_injected: 1,
            secrets_redacted: 0,
            streaming: false,
            secrets_detected: 0,
            placeholders_rehydrated: 0,
            policy_decision: "Allow".to_string(),
            context_profile: "default".to_string(),
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn append_and_list_roundtrip() {
        let store = TelemetryStore::open(":memory:").unwrap();
        let metrics = sample("req-1");
        store.append_telemetry(&metrics).unwrap();
        let rows = store.list_telemetry(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].request_id, "req-1");
        assert_eq!(rows[0].provider, "umans");
    }

    #[test]
    fn filter_by_provider_and_model() {
        let store = TelemetryStore::open(":memory:").unwrap();
        let mut a = sample("req-a");
        a.provider = "openai".to_string();
        a.model_served = "gpt-4o".to_string();
        let mut b = sample("req-b");
        b.provider = "anthropic".to_string();
        b.model_served = "claude-3-5-sonnet".to_string();
        store.append_telemetry(&a).unwrap();
        store.append_telemetry(&b).unwrap();

        let providers = store.list_telemetry_by_provider("anthropic", 10).unwrap();
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].request_id, "req-b");

        let models = store.list_telemetry_by_model("gpt-4o", 10).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].request_id, "req-a");
    }
}
