//! In-memory request metrics collection for the Brainiak Local AI Gateway.
//!
//! `RequestMetrics` captures per-request telemetry and `MetricsCollector` keeps
//! a bounded, thread-safe ring buffer of recent requests for dashboards and
//! diagnostics.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// Per-request gateway telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestMetrics {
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
    pub timestamp: DateTime<Utc>,
}

/// Thread-safe ring buffer of recent request metrics.
#[derive(Debug)]
pub struct MetricsCollector {
    buffer: Mutex<Vec<RequestMetrics>>,
    capacity: usize,
}

impl Default for MetricsCollector {
    fn default() -> Self {
        Self::with_capacity(10_000)
    }
}

impl MetricsCollector {
    /// Creates a collector that retains up to `capacity` recent entries.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buffer: Mutex::new(Vec::with_capacity(capacity.min(10_000))),
            capacity,
        }
    }

    /// Records a new metrics entry, evicting the oldest entry when full.
    pub fn record(&self, metrics: RequestMetrics) {
        let mut buf = self.buffer.lock().unwrap_or_else(|e| e.into_inner());
        if buf.len() >= self.capacity {
            buf.remove(0);
        }
        buf.push(metrics);
    }

    /// Returns the `count` most recent metrics entries (newest first).
    pub fn get_recent(&self, count: usize) -> Vec<RequestMetrics> {
        let buf = self.buffer.lock().unwrap_or_else(|e| e.into_inner());
        buf.iter().rev().take(count).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str) -> RequestMetrics {
        RequestMetrics {
            request_id: id.to_string(),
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
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn records_and_retrieves_recent() {
        let collector = MetricsCollector::with_capacity(5);
        collector.record(sample("r1"));
        collector.record(sample("r2"));
        let recent = collector.get_recent(2);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].request_id, "r2");
        assert_eq!(recent[1].request_id, "r1");
    }

    #[test]
    fn respects_capacity() {
        let collector = MetricsCollector::with_capacity(2);
        collector.record(sample("r1"));
        collector.record(sample("r2"));
        collector.record(sample("r3"));
        let recent = collector.get_recent(10);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].request_id, "r3");
        assert_eq!(recent[1].request_id, "r2");
    }

    #[test]
    fn get_recent_within_bounds() {
        let collector = MetricsCollector::with_capacity(10);
        collector.record(sample("r1"));
        let recent = collector.get_recent(5);
        assert_eq!(recent.len(), 1);
    }
}
