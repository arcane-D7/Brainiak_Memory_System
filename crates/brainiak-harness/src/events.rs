//! Harness event stream (S76-006).
//!
//! One loop, many renderers: the headless JSON output, the future TUI
//! (sprint 79) and the Copilot extension (sprint 79) all consume this
//! enum. Serialized to newline-delimited JSON on stdout with `--json`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Completed,
    Failed,
    MaxStepsReached,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum HarnessEvent {
    TaskStarted {
        task: String,
        session_id: String,
    },
    #[serde(rename_all = "snake_case")]
    ToolCallStarted {
        tool: String,
        args_digest: String,
    },
    #[serde(rename_all = "snake_case")]
    ToolCallFinished {
        tool: String,
        status: String,
        duration_ms: u64,
    },
    /// Emitted by the triage router (S78-002) and thinking-capable
    /// providers (S78-003).
    #[serde(rename_all = "snake_case")]
    Thinking {
        effort: Option<String>,
        model: Option<String>,
        rationale: Option<String>,
        content_digest: Option<String>,
    },
    /// Throttled batch of streamed model text (S78-003).
    #[serde(rename_all = "snake_case")]
    StreamDelta {
        text: String,
    },
    /// Token accounting per step (S78-004).
    #[serde(rename_all = "snake_case")]
    Usage {
        prompt_tokens: u64,
        completion_tokens: u64,
        cache_read_tokens: u64,
        cache_write_tokens: u64,
    },
    /// Compaction applied (S77-005).
    #[serde(rename_all = "snake_case")]
    CompactionApplied {
        messages_compacted: usize,
        tokens_saved: u64,
    },
    TaskFinished {
        status: TaskStatus,
        summary: String,
    },
    /// Autopilot budget exhausted (S103-002). Structured terminal event:
    /// counters only, never prompt text, keys, or workspace content.
    #[serde(rename_all = "snake_case")]
    BudgetExhausted {
        dimension: String,
        limit: u64,
        observed: u64,
    },
    Error {
        message: String,
    },
}

impl HarnessEvent {
    pub fn name(&self) -> &'static str {
        match self {
            HarnessEvent::TaskStarted { .. } => "task_started",
            HarnessEvent::ToolCallStarted { .. } => "tool_call_started",
            HarnessEvent::ToolCallFinished { .. } => "tool_call_finished",
            HarnessEvent::Thinking { .. } => "thinking",
            HarnessEvent::StreamDelta { .. } => "stream_delta",
            HarnessEvent::Usage { .. } => "usage",
            HarnessEvent::CompactionApplied { .. } => "compaction_applied",
            HarnessEvent::TaskFinished { .. } => "task_finished",
            HarnessEvent::BudgetExhausted { .. } => "budget_exhausted",
            HarnessEvent::Error { .. } => "error",
        }
    }
}

/// SHA-256-based digest of tool args (short, for event logs — no secrets
/// in full form).
pub fn args_digest(args: &serde_json::Value) -> String {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    hasher.update(args.to_string().as_bytes());
    let out = hasher.finalize();
    let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
    hex.chars().take(16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn event_serialization_uses_tagged_names() {
        let e = HarnessEvent::TaskStarted {
            task: "t".into(),
            session_id: "s".into(),
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["event"], json!("task_started"));
    }

    #[test]
    fn digest_is_short_and_stable() {
        let a = args_digest(&serde_json::json!({"path": "x.rs"}));
        let b = args_digest(&serde_json::json!({"path": "x.rs"}));
        assert_eq!(a, b);
        assert_eq!(a.len(), 16);
    }
}
