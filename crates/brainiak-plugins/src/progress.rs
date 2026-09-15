//! S85-004: progress streaming host fn (`host_emit_progress`).
//!
//! One-way (guest → host), permission-free: emitting progress is sandbox
//! safe. Events land in HostState.progress_log and the runtime drains them
//! into the harness event stream after each call. The 30s timeout renews on
//! heartbeat (bounded to 5 renewals) — enforced here, not in the guest.

use crate::wasm_runtime::HostState;
use anyhow::Result;
use serde_json::Value;

/// Maximum timeout renewals per tool invocation (heartbeat budget).
pub const MAX_HEARTBEATS: usize = 5;

pub(crate) fn host_emit_progress_impl(st: &mut HostState, input: &Value) -> Result<String> {
    let stage = input
        .get("stage")
        .and_then(|v| v.as_str())
        .unwrap_or("progress");
    let detail = input.get("detail").cloned().unwrap_or(Value::Null);
    // Heartbeat budget: refuse progress emission beyond the cap so a hostile
    // guest cannot renew the timeout forever.
    if stage == "heartbeat" && st.heartbeats >= MAX_HEARTBEATS {
        return Ok(serde_json::json!({
            "ok": false,
            "error": "heartbeat budget exhausted",
        })
        .to_string());
    }
    if stage == "heartbeat" {
        st.heartbeats += 1;
    }
    st.progress_log.push(serde_json::json!({
        "stage": stage,
        "detail": detail,
        "heartbeat": st.heartbeats,
    }));
    Ok(serde_json::json!({ "ok": true }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_budget_enforced() {
        let mut st = HostState::default();
        let hb = serde_json::json!({"stage": "heartbeat"});
        for _ in 0..MAX_HEARTBEATS {
            let out = host_emit_progress_impl(&mut st, &hb).unwrap();
            assert!(out.contains("\"ok\":true"));
        }
        let out = host_emit_progress_impl(&mut st, &hb).unwrap();
        assert!(out.contains("budget exhausted"));
    }

    #[test]
    fn progress_events_recorded() {
        let mut st = HostState::default();
        let _ = host_emit_progress_impl(
            &mut st,
            &serde_json::json!({"stage": "indexing", "detail": {"file": 42}}),
        )
        .unwrap();
        assert_eq!(st.progress_log.len(), 1);
        assert_eq!(st.progress_log[0]["stage"], "indexing");
    }
}
