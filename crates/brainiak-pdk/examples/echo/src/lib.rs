//! Echo example: the canonical brainiak-pdk module (S83-001 acceptance
//! fixture). Builds to `wasm32-wasip1` and loads through the S81
//! `WasmToolAdapter` for the round-trip conformance test.

use brainiak_pdk::{ToolContext, ToolOutput};

/// Echo tool entry — the host calls export `tool_echo` with the request JSON.
#[unsafe(no_mangle)]
pub extern "C" fn tool_echo() -> i32 {
    let input = extism_pdk::input::<serde_json::Value>().unwrap_or_default();
    let _ctx = ToolContext::from_request(&input);
    let args = input.get("args").cloned().unwrap_or_default();
    let out = ToolOutput::success(serde_json::json!({ "echoed": args }));
    extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
}

#[unsafe(no_mangle)]
pub extern "C" fn tool_ping() -> i32 {
    0
}
