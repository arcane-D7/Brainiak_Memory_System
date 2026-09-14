//! Sprint 78 — intelligence metrics: per-session cost, cache hit rate,
//! effort mix, and tool error rate.
//!
//! Aggregated from harness events persisted per session (S77-004).

use crate::events::HarnessEvent;
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct SessionMetrics {
    pub session_id: String,
    pub total_prompt_tokens: u64,
    pub total_completion_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub tool_calls: u64,
    pub tool_errors: u64,
    pub tool_error_rate: f64,
    pub cache_hit_rate: f64,
    pub effort_mix: EffortMix,
    pub estimated_cost_usd: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct EffortMix {
    pub simple: u64,
    pub medium: u64,
    pub complex: u64,
    pub max: u64,
}

/// Crude cost model — refined per provider pricing table in brainiak.json.
fn estimate_cost(prompt: u64, completion: u64, cache_read: u64) -> f64 {
    // $0.30/MTok cached input, $3.00/MTok uncached input, $15/MTok output
    // (Manus-documented Anthropic pricing band).
    let cached = cache_read as f64 / 1_000_000.0 * 0.30;
    let uncached = (prompt.saturating_sub(cache_read)) as f64 / 1_000_000.0 * 3.00;
    let out = completion as f64 / 1_000_000.0 * 15.00;
    cached + uncached + out
}

/// Fold a session's events into metrics.
pub fn compute_session_metrics(session_id: &str, events: &[HarnessEvent]) -> SessionMetrics {
    let mut m = SessionMetrics {
        session_id: session_id.to_string(),
        ..Default::default()
    };
    for e in events {
        match e {
            HarnessEvent::Usage {
                prompt_tokens,
                completion_tokens,
                cache_read_tokens,
                cache_write_tokens,
            } => {
                m.total_prompt_tokens += prompt_tokens;
                m.total_completion_tokens += completion_tokens;
                m.cache_read_tokens += cache_read_tokens;
                m.cache_write_tokens += cache_write_tokens;
            }
            HarnessEvent::ToolCallFinished { status, .. } => {
                m.tool_calls += 1;
                if status != "success" {
                    m.tool_errors += 1;
                }
            }
            HarnessEvent::Thinking { effort, .. } => match effort.as_deref() {
                Some("low") | Some("simple") => m.effort_mix.simple += 1,
                Some("medium") => m.effort_mix.medium += 1,
                Some("high") | Some("complex") => m.effort_mix.complex += 1,
                Some("max") => m.effort_mix.max += 1,
                _ => {}
            },
            _ => {}
        }
    }
    m.tool_error_rate = if m.tool_calls > 0 {
        m.tool_errors as f64 / m.tool_calls as f64
    } else {
        0.0
    };
    let total_input = m.total_prompt_tokens + m.cache_read_tokens + m.cache_write_tokens;
    m.cache_hit_rate = if total_input > 0 {
        m.cache_read_tokens as f64 / total_input as f64
    } else {
        0.0
    };
    m.estimated_cost_usd = estimate_cost(
        m.total_prompt_tokens,
        m.total_completion_tokens,
        m.cache_read_tokens,
    );
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_usage_and_tool_events() {
        let events = vec![
            HarnessEvent::Usage {
                prompt_tokens: 1000,
                completion_tokens: 100,
                cache_read_tokens: 800,
                cache_write_tokens: 200,
            },
            HarnessEvent::ToolCallStarted {
                tool: "t".into(),
                args_digest: "x".into(),
            },
            HarnessEvent::ToolCallFinished {
                tool: "t".into(),
                status: "success".into(),
                duration_ms: 1,
            },
            HarnessEvent::ToolCallFinished {
                tool: "t".into(),
                status: "error".into(),
                duration_ms: 2,
            },
            HarnessEvent::Thinking {
                effort: Some("low".into()),
                model: None,
                rationale: None,
                content_digest: None,
            },
            HarnessEvent::Thinking {
                effort: Some("high".into()),
                model: None,
                rationale: None,
                content_digest: None,
            },
        ];
        let m = compute_session_metrics("s", &events);
        assert_eq!(m.total_prompt_tokens, 1000);
        assert_eq!(m.tool_calls, 2);
        assert_eq!(m.tool_errors, 1);
        assert!((m.tool_error_rate - 0.5).abs() < 1e-9);
        assert!((m.cache_hit_rate - 0.4).abs() < 1e-9, "800/2000");
        assert_eq!(m.effort_mix.simple, 1);
        assert_eq!(m.effort_mix.complex, 1);
        assert!(m.estimated_cost_usd > 0.0);
    }

    #[test]
    fn empty_session_zero_metrics() {
        let m = compute_session_metrics("s", &[]);
        assert_eq!(m.tool_calls, 0);
        assert_eq!(m.cache_hit_rate, 0.0);
        assert_eq!(m.estimated_cost_usd, 0.0);
    }
}
