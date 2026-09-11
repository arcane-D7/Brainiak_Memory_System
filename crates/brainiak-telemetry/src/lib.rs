//! Lightweight structured telemetry for the Brainiak Memory System.
//!
//! * [`init_tracing`] — initialise the global `tracing` subscriber (reads `RUST_LOG`).
//! * [`TelemetrySession`] — in-memory per-session counters and event log.
//! * [`Span`] — simple wall-clock timing helper.
//! * [`TelemetryEvent`] — serialisable event that can be flushed to disk or forwarded.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tracing_subscriber::{EnvFilter, fmt};
use uuid::Uuid;

pub mod crash;

static TELEMETRY_ENABLED: AtomicBool = AtomicBool::new(false);

/// Enable or disable telemetry collection.
pub fn set_telemetry_enabled(enabled: bool) {
    TELEMETRY_ENABLED.store(enabled, Ordering::SeqCst);
}

/// Check if telemetry is currently enabled.
pub fn is_telemetry_enabled() -> bool {
    TELEMETRY_ENABLED.load(Ordering::SeqCst)
}

/// Clear all stored telemetry data in a session.
pub fn clear_telemetry(session: &TelemetrySession) {
    let mut inner = session.inner.lock().unwrap();
    inner.counters = SessionCounters::default();
    inner.events.clear();
}

// ---------------------------------------------------------------------------
// Event types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryEvent {
    pub id: String,
    pub session_id: String,
    pub kind: EventKind,
    pub label: String,
    pub duration_ms: Option<u64>,
    pub metadata: serde_json::Value,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    ContextPackPrepared,
    ToolCall,
    PolicyDecision,
    LlmCall,
    IndexRebuild,
    BackupRun,
    Error,
    Custom,
}

// ---------------------------------------------------------------------------
// Session counters
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
pub struct SessionCounters {
    pub context_packs: u64,
    pub tool_calls: u64,
    pub policy_denials: u64,
    pub llm_calls: u64,
    pub tokens_estimated: u64,
    pub errors: u64,
}

// ---------------------------------------------------------------------------
// TelemetrySession
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TelemetrySession {
    pub session_id: String,
    inner: Arc<Mutex<SessionInner>>,
}

#[derive(Debug)]
struct SessionInner {
    counters: SessionCounters,
    events: Vec<TelemetryEvent>,
}

impl Default for TelemetrySession {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetrySession {
    pub fn new() -> Self {
        TelemetrySession {
            session_id: Uuid::new_v4().to_string(),
            inner: Arc::new(Mutex::new(SessionInner {
                counters: SessionCounters::default(),
                events: Vec::new(),
            })),
        }
    }

    /// Record a tool-call event with its wall-clock duration.
    pub fn record_tool_call(&self, tool_name: &str, duration_ms: u64) {
        if !is_telemetry_enabled() {
            return;
        }
        let mut inner = self.inner.lock().unwrap();
        inner.counters.tool_calls += 1;
        inner.events.push(TelemetryEvent {
            id: Uuid::new_v4().to_string(),
            session_id: self.session_id.clone(),
            kind: EventKind::ToolCall,
            label: tool_name.to_string(),
            duration_ms: Some(duration_ms),
            metadata: serde_json::Value::Null,
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    /// Record a context-pack preparation with the token budget consumed.
    pub fn record_context_pack(&self, token_budget: u64) {
        if !is_telemetry_enabled() {
            return;
        }
        let mut inner = self.inner.lock().unwrap();
        inner.counters.context_packs += 1;
        inner.counters.tokens_estimated += token_budget;
        inner.events.push(TelemetryEvent {
            id: Uuid::new_v4().to_string(),
            session_id: self.session_id.clone(),
            kind: EventKind::ContextPackPrepared,
            label: "context_pack".to_string(),
            duration_ms: None,
            metadata: serde_json::json!({ "token_budget": token_budget }),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    /// Record a policy denial.
    pub fn record_policy_denial(&self, tool: &str, reason: &str) {
        if !is_telemetry_enabled() {
            return;
        }
        let mut inner = self.inner.lock().unwrap();
        inner.counters.policy_denials += 1;
        inner.events.push(TelemetryEvent {
            id: Uuid::new_v4().to_string(),
            session_id: self.session_id.clone(),
            kind: EventKind::PolicyDecision,
            label: tool.to_string(),
            duration_ms: None,
            metadata: serde_json::json!({ "reason": reason, "decision": "deny" }),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    /// Record an LLM call with token counts.
    pub fn record_llm_call(&self, model: &str, prompt_tokens: u64, completion_tokens: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.counters.llm_calls += 1;
        inner.counters.tokens_estimated += prompt_tokens + completion_tokens;
        inner.events.push(TelemetryEvent {
            id: Uuid::new_v4().to_string(),
            session_id: self.session_id.clone(),
            kind: EventKind::LlmCall,
            label: model.to_string(),
            duration_ms: None,
            metadata: serde_json::json!({
                "prompt_tokens": prompt_tokens,
                "completion_tokens": completion_tokens,
            }),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    /// Record an error event.
    pub fn record_error(&self, context: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.counters.errors += 1;
        inner.events.push(TelemetryEvent {
            id: Uuid::new_v4().to_string(),
            session_id: self.session_id.clone(),
            kind: EventKind::Error,
            label: context.to_string(),
            duration_ms: None,
            metadata: serde_json::Value::Null,
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    /// Snapshot of current session counters.
    pub fn counters(&self) -> SessionCounters {
        self.inner.lock().unwrap().counters.clone()
    }

    /// Drain and return all buffered events, clearing the internal buffer.
    pub fn drain_events(&self) -> Vec<TelemetryEvent> {
        let mut inner = self.inner.lock().unwrap();
        std::mem::take(&mut inner.events)
    }
}

// ---------------------------------------------------------------------------
// Span helper
// ---------------------------------------------------------------------------

/// A lightweight wall-clock timing span.
pub struct Span {
    pub label: String,
    start: Instant,
}

impl Span {
    pub fn start(label: impl Into<String>) -> Self {
        Span {
            label: label.into(),
            start: Instant::now(),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
}

// ---------------------------------------------------------------------------
// Tracing subscriber init
// ---------------------------------------------------------------------------

/// Initialise the global `tracing` subscriber once.
/// Reads `RUST_LOG`; defaults to `info` if unset.
/// Safe to call multiple times — ignores the error when already initialised.
pub fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = fmt()
        .with_env_filter(filter)
        .with_target(false)
        .without_time()
        .try_init();
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_counters_increment() {
        set_telemetry_enabled(true);
        let s = TelemetrySession::new();
        s.record_tool_call("prepare_context_pack", 42);
        s.record_context_pack(4_000);
        s.record_policy_denial("run_shell", "denied by policy");
        s.record_llm_call("gpt-4o", 1_000, 500);
        let c = s.counters();
        assert_eq!(c.tool_calls, 1);
        assert_eq!(c.context_packs, 1);
        assert_eq!(c.policy_denials, 1);
        assert_eq!(c.llm_calls, 1);
        assert_eq!(c.tokens_estimated, 4_000 + 1_500);
        set_telemetry_enabled(false);
    }

    #[test]
    fn span_timing() {
        let sp = Span::start("test-op");
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(sp.elapsed_ms() >= 5);
    }

    #[test]
    fn drain_clears_buffer() {
        set_telemetry_enabled(true);
        let s = TelemetrySession::new();
        s.record_tool_call("find_symbol", 10);
        let events = s.drain_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].label, "find_symbol");
        assert!(s.drain_events().is_empty());
    }

    #[test]
    fn error_counter() {
        let s = TelemetrySession::new();
        s.record_error("backup failed");
        assert_eq!(s.counters().errors, 1);
    }
}
