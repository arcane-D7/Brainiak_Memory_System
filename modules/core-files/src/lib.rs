//! core-files WASM module (S83-002).
//!
//! Tools: read_file, write_file, preview_patch, apply_patch, list_directory.
//! File access goes through the pdk permission-scoped host functions
//! (`host_fs_read`/`host_fs_write`) — the guest never touches the filesystem
//! directly. The host runtime enforces the same permission boundary
//! independently (defense in depth).

use brainiak_pdk::hostfn;
use brainiak_pdk::ToolContext;
use serde_json::Value;

fn args(request: &Value) -> Value {
    request.get("args").cloned().unwrap_or_default()
}

fn ctx(request: &Value) -> ToolContext {
    ToolContext::from_request(request)
}

fn output(v: Value) -> i32 {
    let out = brainiak_pdk::ToolOutput::success(v);
    extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
}

fn fail(e: impl std::fmt::Display) -> i32 {
    let out = brainiak_pdk::ToolOutput::failure(&e.to_string());
    extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
}

/// read_file(path) → { path, content }
#[unsafe(no_mangle)]
pub extern "C" fn tool_read_file() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
        return fail("missing required arg: path");
    };
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => output(serde_json::json!({
            "path": path,
            "content": String::from_utf8_lossy(&bytes),
        })),
        Err(e) => fail(e),
    }
}

/// write_file(path, content) → { path, bytes_written }
#[unsafe(no_mangle)]
pub extern "C" fn tool_write_file() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
        return fail("missing required arg: path");
    };
    let content = a.get("content").and_then(|v| v.as_str()).unwrap_or("");
    match hostfn::fs_write(&c, path, content.as_bytes()) {
        Ok(()) => output(serde_json::json!({
            "path": path,
            "bytes_written": content.len(),
        })),
        Err(e) => fail(e),
    }
}

/// preview_patch(patch) → { summary: [] } — parsed hunk headers (pure compute).
#[unsafe(no_mangle)]
pub extern "C" fn tool_preview_patch() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let _c = ctx(&req);
    let a = args(&req);
    let patch = a.get("patch").and_then(|v| v.as_str()).unwrap_or("");
    let mut summary: Vec<Value> = Vec::new();
    for line in patch.lines() {
        if let Some(file) = line.strip_prefix("--- a/") {
            summary.push(serde_json::json!({ "file": file, "action": "modify" }));
        } else if let Some(file) = line.strip_prefix("+++ b/") {
            if let Some(last) = summary.last_mut() {
                last["file"] = serde_json::json!(file);
            }
        } else if line.starts_with("@@") {
            summary.push(serde_json::json!({ "hunk": line }));
        }
    }
    output(serde_json::json!({ "summary": summary }))
}

/// apply_patch — full application requires write; the host applies hunks
/// after the guest returns the parsed plan (two-phase, keeps fs_write
/// auditable in one place).
#[unsafe(no_mangle)]
pub extern "C" fn tool_apply_patch() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let _c = ctx(&req);
    let a = args(&req);
    let patch = a.get("patch").and_then(|v| v.as_str()).unwrap_or("");
    let files: Vec<&str> = patch
        .lines()
        .filter_map(|l| l.strip_prefix("--- a/"))
        .collect();
    output(serde_json::json!({
        "plan": "host-side application",
        "files": files,
    }))
}

/// list_directory(path) → { entries: [] } — via fs_read of a directory
/// listing produced by the host fn.
#[unsafe(no_mangle)]
pub extern "C" fn tool_list_directory() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
        return fail("missing required arg: path");
    };
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let entries: Vec<Value> = text
                .lines()
                .map(|l| serde_json::json!({ "name": l }))
                .collect();
            output(serde_json::json!({ "path": path, "entries": entries }))
        }
        Err(e) => fail(e),
    }
}
