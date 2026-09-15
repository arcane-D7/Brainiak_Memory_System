//! Host function implementations for the WASM sandbox (S83-002..S83-004).
//!
//! Each host fn receives the guest's JSON payload and returns a JSON reply
//! stored in guest memory (PTR convention). Permissions were already
//! checked at link time (`allowed_host_functions`); these implementations
//! are the enforcement points:
//!
//! - `host_fs_read/write`: rooted paths only (workspace roots + brainiak home)
//! - `host_exec`: allowlist enforced via `WasmRuntime::exec_allowed`
//! - `host_storage_query`: parameterized SQL only (injection-safe by contract)
//! - `host_http_fetch`: policy-filtered egress (deny-by-default here; the
//!   policy engine wire-up is the S84 surface)

use crate::wasm_runtime::HostState;
use anyhow::{Result, anyhow};
use serde_json::Value;

/// Read the guest's request payload: the host fn ABI passes (offset, len)
/// i64 params pointing at guest memory (PTR convention).
pub(crate) fn host_input_json(
    plugin: &mut extism::CurrentPlugin,
    inputs: &[extism::Val],
) -> Result<Value> {
    if inputs.len() < 2 {
        return Ok(Value::Null);
    }
    let (offs, len) = match (&inputs[0], &inputs[1]) {
        (extism::Val::I64(o), extism::Val::I64(l)) => (*o as u64, *l as u64),
        _ => return Ok(Value::Null),
    };
    if len == 0 || offs == 0 {
        return Ok(Value::Null);
    }
    let handle = plugin
        .memory_handle(offs)
        .ok_or_else(|| anyhow!("bad memory ptr"))?;
    let bytes = plugin.memory_bytes(handle)?.to_vec();
    Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Resolve `{"path": "..."}` against the request root. Paths must be
/// relative (no `..`, no absolute) — rooted sandbox.
fn safe_path(st: &HostState, raw: &str) -> Result<std::path::PathBuf> {
    let p = std::path::Path::new(raw);
    if p.is_absolute() || raw.contains("..") {
        return Err(anyhow!(
            "path must be relative to the workspace root: {raw}"
        ));
    }
    let root = st
        .request
        .get("root")
        .and_then(|v| v.as_str())
        .unwrap_or(".");
    Ok(std::path::Path::new(root).join(p))
}

pub(crate) fn host_fs_read_impl(st: &mut HostState, input: &Value) -> Result<String> {
    let path = input
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing path"))?;
    let full = safe_path(st, path)?;
    match std::fs::read(&full) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) => {
            // Structured miss (file not found) — the guest maps this to a
            // ToolOutput failure instead of trapping.
            Ok(format!("__HOST_MISS__:{e}"))
        }
    }
}

pub(crate) fn host_fs_write_impl(st: &mut HostState, input: &Value) -> Result<String> {
    let path = input
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing path"))?;
    let full = safe_path(st, path)?;
    // The guest sends raw content (fs_write serializes bytes as JSON string).
    let content = input.get("content").cloned().unwrap_or(Value::Null);
    let bytes: Vec<u8> = match &content {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(|v| v.as_u64().map(|n| n as u8))
            .collect(),
        _ => Vec::new(),
    };
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&full, &bytes)?;
    Ok(serde_json::json!({ "ok": true, "written": bytes.len() }).to_string())
}

pub(crate) fn host_http_fetch_impl(st: &mut HostState, input: &Value) -> Result<String> {
    // S85-002: policy-filtered egress. A request is allowed only when BOTH:
    // 1. the module manifest declared net permission (link-time gate), AND
    // 2. the request envelope lists the target host in `net_hosts` (the host
    //    fills this from the workspace policy allowlist).
    // Redirects are not followed (simple curl semantics would skip this
    // check) — the guest must issue a new fetch per hop, each re-gated.
    let url = input
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing url"))?;
    let allowed_hosts: Vec<String> = st
        .request
        .get("net_hosts")
        .cloned()
        .map(|v| serde_json::from_value(v).unwrap_or_default())
        .unwrap_or_default();
    let host = extract_host(url);
    let allowed = match &host {
        None => false,
        Some(h) => allowed_hosts.iter().any(|a| a.eq_ignore_ascii_case(h)),
    };
    if !allowed {
        st.exec_log.push(format!("NET DENIED {url}"));
        return Ok(serde_json::json!({
            "ok": false,
            "error": format!(
                "egress denied: host '{}' is not on the workspace net allowlist",
                host.as_deref().unwrap_or("?")
            ),
        })
        .to_string());
    }
    st.exec_log.push(format!("NET {url}"));
    // Real egress via ureq (no redirects — each hop re-gated by the guest).
    let body = input.get("body").and_then(|v| v.as_str()).unwrap_or("");
    match ureq::post(url).send_string(body) {
        Ok(resp) => {
            let mut text = String::new();
            use std::io::Read;
            resp.into_reader()
                .take(4 * 1024 * 1024)
                .read_to_string(&mut text)
                .map_err(|e| anyhow!("read: {e}"))?;
            Ok(serde_json::json!({ "ok": true, "body": text, "status": 200 })
                .to_string())
        }
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.to_string() }).to_string()),
    }
}

/// Extract the host component from a URL (`scheme://host[:port]/path`).
fn extract_host(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let authority = rest.split('/').next()?;
    Some(authority.split(':').next().unwrap_or(authority).to_string())
}

pub(crate) fn host_exec_impl(st: &mut HostState, input: &Value) -> Result<String> {
    let argv: Vec<String> = input
        .get("argv")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let allowlist: Vec<String> = st
        .request
        .get("exec_allowlist")
        .cloned()
        .map(|v| serde_json::from_value(v).unwrap_or_default())
        .unwrap_or_default();
    let argv_refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    if !crate::wasm_runtime::WasmRuntime::exec_allowed(&argv_refs, &allowlist) {
        st.exec_log.push(format!("DENIED {argv:?}"));
        return Ok(serde_json::json!({
            "ok": false,
            "exit": 126,
            "stdout": "",
            "error": "command denied by host exec allowlist",
        })
        .to_string());
    }
    st.exec_log.push(format!("EXEC {argv:?}"));
    // Read-only git commands are the standard allowlisted surface.
    let output = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .output();
    match output {
        Ok(o) => Ok(serde_json::json!({
            "ok": o.status.success(),
            "exit": o.status.code().unwrap_or(1),
            "stdout": String::from_utf8_lossy(&o.stdout),
        })
        .to_string()),
        Err(e) => Ok(
            serde_json::json!({ "ok": false, "exit": 127, "stdout": "", "error": e.to_string() })
                .to_string(),
        ),
    }
}

pub(crate) fn host_storage_query_impl(st: &mut HostState, input: &Value) -> Result<String> {
    // S85-001: real bridge when a StorageHandle was injected. Table
    // allowlist comes from the request envelope (`storage_tables`), filled
    // by the host from the module manifest. Read-only enforced twice (here
    // and in StorageHandle::query_json).
    let Some(handle) = st.storage.clone() else {
        let sql = input.get("sql").and_then(|v| v.as_str()).unwrap_or("");
        st.exec_log.push(format!("SQL (no handle) {sql}"));
        return Ok(serde_json::json!({
            "ok": false,
            "rows": [],
            "error": "storage bridge pending (S85-001: injected handle)",
        })
        .to_string());
    };
    let sql = input
        .get("sql")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing sql"))?;
    let params: Vec<Value> = input
        .get("params")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let allowed_tables: Vec<String> = st
        .request
        .get("storage_tables")
        .cloned()
        .map(|v| serde_json::from_value(v).unwrap_or_default())
        .unwrap_or_default();
    st.exec_log.push(format!("SQL {sql}"));
    match handle.query_json(sql, &params, &allowed_tables) {
        Ok(rows) => Ok(serde_json::json!({ "ok": true, "rows": rows }).to_string()),
        Err(e) => Ok(serde_json::json!({
            "ok": false,
            "rows": [],
            "error": e.to_string(),
        })
        .to_string()),
    }
}
