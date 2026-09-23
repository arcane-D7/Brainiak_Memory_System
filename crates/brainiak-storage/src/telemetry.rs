//! Gateway telemetry storage — persists AI gateway request metrics to SQLite.
//!
//! This module provides CRUD operations for the `gateway_telemetry` table
//! introduced in Sprint 35.

use crate::{Result, Storage};
use rusqlite::params;

/// A gateway telemetry row — mirrors the `gateway_telemetry` table.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StoredTelemetry {
    pub id: String,
    pub request_id: String,
    pub conversation_id: Option<String>,
    pub workspace_id: Option<String>,
    pub provider: String,
    pub model_requested: String,
    pub model_served: String,
    pub status_code: u16,
    pub ttft_ms: u64,
    pub total_latency_ms: u64,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub reasoning_tokens: u32,
    pub cache_read_tokens: u32,
    pub cache_write_tokens: u32,
    pub tokens_per_second: f64,
    pub retry_count: u32,
    pub rate_limit_count: u32,
    pub error_type: Option<String>,
    pub websearch_provider: Option<String>,
    pub websearch_used: bool,
    pub context_tokens_injected: u32,
    pub skills_injected: u32,
    pub tools_injected: u32,
    pub secrets_redacted: u32,
    /// Whether the request was streaming (UX-4205).
    pub streaming: bool,
    /// Number of secrets detected by the scanner (UX-4205).
    pub secrets_detected: u32,
    /// Number of placeholders rehydrated in the response (UX-4205).
    pub placeholders_rehydrated: u32,
    /// The policy decision kind (e.g. "Allow", "Deny", "LocalOnly") (UX-4205).
    pub policy_decision: String,
    /// Budget profile selected by the context compiler
    /// ("minimal" | "default" | "deep_debug") — training label (B-2).
    pub context_profile: String,
    pub timestamp: String,
}

impl Storage {
    /// Appends a telemetry row to the `gateway_telemetry` table.
    pub fn append_telemetry(&self, row: &StoredTelemetry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO gateway_telemetry(
                id, request_id, conversation_id, workspace_id, provider, model_requested,
                model_served, status_code, ttft_ms, total_latency_ms, input_tokens, output_tokens,
                reasoning_tokens, cache_read_tokens, cache_write_tokens, tokens_per_second,
                retry_count, rate_limit_count, error_type, websearch_provider, websearch_used,
                context_tokens_injected, skills_injected, tools_injected, secrets_redacted,
                streaming, secrets_detected, placeholders_rehydrated, policy_decision,
                context_profile, timestamp
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31)",
            params![
                row.id,
                row.request_id,
                row.conversation_id,
                row.workspace_id,
                row.provider,
                row.model_requested,
                row.model_served,
                row.status_code,
                row.ttft_ms,
                row.total_latency_ms,
                row.input_tokens,
                row.output_tokens,
                row.reasoning_tokens,
                row.cache_read_tokens,
                row.cache_write_tokens,
                row.tokens_per_second,
                row.retry_count,
                row.rate_limit_count,
                row.error_type,
                row.websearch_provider,
                row.websearch_used,
                row.context_tokens_injected,
                row.skills_injected,
                row.tools_injected,
                row.secrets_redacted,
                row.streaming,
                row.secrets_detected,
                row.placeholders_rehydrated,
                row.policy_decision,
                row.context_profile,
                row.timestamp,
            ],
        )?;
        Ok(())
    }

    /// Returns the most recent telemetry rows.
    pub fn list_telemetry(&self, limit: usize) -> Result<Vec<StoredTelemetry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, conversation_id, workspace_id, provider, model_requested,
                    model_served, status_code, ttft_ms, total_latency_ms, input_tokens, output_tokens,
                    reasoning_tokens, cache_read_tokens, cache_write_tokens, tokens_per_second,
                    retry_count, rate_limit_count, error_type, websearch_provider, websearch_used,
                    context_tokens_injected, skills_injected, tools_injected, secrets_redacted,
                    streaming, secrets_detected, placeholders_rehydrated, policy_decision,
                    context_profile, timestamp
             FROM gateway_telemetry ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], map_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Returns telemetry rows for a specific provider.
    pub fn list_telemetry_by_provider(
        &self,
        provider: &str,
        limit: usize,
    ) -> Result<Vec<StoredTelemetry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, conversation_id, workspace_id, provider, model_requested,
                    model_served, status_code, ttft_ms, total_latency_ms, input_tokens, output_tokens,
                    reasoning_tokens, cache_read_tokens, cache_write_tokens, tokens_per_second,
                    retry_count, rate_limit_count, error_type, websearch_provider, websearch_used,
                    context_tokens_injected, skills_injected, tools_injected, secrets_redacted,
                    streaming, secrets_detected, placeholders_rehydrated, policy_decision,
                    context_profile, timestamp
             FROM gateway_telemetry WHERE provider = ?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![provider, limit as i64], map_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Returns telemetry rows for a specific served model.
    pub fn list_telemetry_by_model(
        &self,
        model: &str,
        limit: usize,
    ) -> Result<Vec<StoredTelemetry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, request_id, conversation_id, workspace_id, provider, model_requested,
                    model_served, status_code, ttft_ms, total_latency_ms, input_tokens, output_tokens,
                    reasoning_tokens, cache_read_tokens, cache_write_tokens, tokens_per_second,
                    retry_count, rate_limit_count, error_type, websearch_provider, websearch_used,
                    context_tokens_injected, skills_injected, tools_injected, secrets_redacted,
                    streaming, secrets_detected, placeholders_rehydrated, policy_decision,
                    context_profile, timestamp
             FROM gateway_telemetry WHERE model_served = ?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![model, limit as i64], map_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}

fn map_row(row: &rusqlite::Row<'_>) -> std::result::Result<StoredTelemetry, rusqlite::Error> {
    Ok(StoredTelemetry {
        id: row.get(0)?,
        request_id: row.get(1)?,
        conversation_id: row.get(2)?,
        workspace_id: row.get(3)?,
        provider: row.get(4)?,
        model_requested: row.get(5)?,
        model_served: row.get(6)?,
        status_code: row.get(7)?,
        ttft_ms: row.get(8)?,
        total_latency_ms: row.get(9)?,
        input_tokens: row.get(10)?,
        output_tokens: row.get(11)?,
        reasoning_tokens: row.get(12)?,
        cache_read_tokens: row.get(13)?,
        cache_write_tokens: row.get(14)?,
        tokens_per_second: row.get(15)?,
        retry_count: row.get(16)?,
        rate_limit_count: row.get(17)?,
        error_type: row.get(18)?,
        websearch_provider: row.get(19)?,
        websearch_used: row.get(20)?,
        context_tokens_injected: row.get(21)?,
        skills_injected: row.get(22)?,
        tools_injected: row.get(23)?,
        secrets_redacted: row.get(24)?,
        streaming: row.get(25)?,
        secrets_detected: row.get(26)?,
        placeholders_rehydrated: row.get(27)?,
        policy_decision: row.get(28)?,
        context_profile: row.get(29)?,
        timestamp: row.get(30)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn in_memory() -> Storage {
        Storage::open(":memory:").unwrap()
    }

    fn sample_row(id: &str) -> StoredTelemetry {
        StoredTelemetry {
            id: id.to_string(),
            request_id: format!("req-{}", Uuid::new_v4()),
            conversation_id: Some("conv-1".to_string()),
            workspace_id: Some("ws-1".to_string()),
            provider: "openai".to_string(),
            model_requested: "gpt-4".to_string(),
            model_served: "gpt-4o".to_string(),
            status_code: 200,
            ttft_ms: 120,
            total_latency_ms: 890,
            input_tokens: 512,
            output_tokens: 128,
            reasoning_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            tokens_per_second: 85.5,
            retry_count: 0,
            rate_limit_count: 0,
            error_type: None,
            websearch_provider: None,
            websearch_used: false,
            context_tokens_injected: 64,
            skills_injected: 1,
            tools_injected: 0,
            secrets_redacted: 2,
            streaming: false,
            secrets_detected: 0,
            placeholders_rehydrated: 0,
            policy_decision: "Allow".to_string(),
            context_profile: "default".to_string(),
            timestamp: "2026-06-19T10:00:00Z".to_string(),
        }
    }

    #[test]
    fn append_and_list_telemetry() {
        let storage = in_memory();
        let row = sample_row("t1");
        storage.append_telemetry(&row).unwrap();
        let rows = storage.list_telemetry(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "t1");
        assert_eq!(rows[0].provider, "openai");
    }

    #[test]
    fn list_by_provider() {
        let storage = in_memory();
        let mut openai = sample_row("t2");
        openai.provider = "openai".to_string();
        let mut anthropic = sample_row("t3");
        anthropic.id = "t3".to_string();
        anthropic.provider = "anthropic".to_string();
        storage.append_telemetry(&openai).unwrap();
        storage.append_telemetry(&anthropic).unwrap();

        let rows = storage.list_telemetry_by_provider("anthropic", 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].provider, "anthropic");
    }

    #[test]
    fn list_by_model() {
        let storage = in_memory();
        let mut a = sample_row("t4");
        a.model_served = "model-a".to_string();
        let mut b = sample_row("t5");
        b.id = "t5".to_string();
        b.model_served = "model-b".to_string();
        storage.append_telemetry(&a).unwrap();
        storage.append_telemetry(&b).unwrap();

        let rows = storage.list_telemetry_by_model("model-b", 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].model_served, "model-b");
    }
}
