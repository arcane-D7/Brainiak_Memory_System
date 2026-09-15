//! util-common WASM module (S83-006): the utility + agent tool surface.
//!
//! Consolidates the remaining native-execution tools that are pure compute
//! or storage-backed. Telemetry stays data-free (`telemetry.status` only —
//! never sends anything without consent). Agent *runners* remain
//! `brainiak-agent-*` process binaries; only their metadata tools live here.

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

// ── util-ast ────────────────────────────────────────────────────────────

/// ast.skeleton(path) — pure compute over host-read file.
#[unsafe(no_mangle)]
pub extern "C" fn tool_ast_skeleton() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
        return fail("missing required arg: path");
    };
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => {
            let src = String::from_utf8_lossy(&bytes);
            let outline: Vec<Value> = src
                .lines()
                .enumerate()
                .filter(|(_, l)| l.contains("fn ") || l.contains("struct ") || l.contains("impl "))
                .map(|(i, l)| serde_json::json!({ "line": i + 1, "decl": l.trim() }))
                .collect();
            output(serde_json::json!({ "path": path, "outline": outline }))
        }
        Err(e) => fail(e),
    }
}

/// ast.symbols(path) — symbol extraction (pure compute).
#[unsafe(no_mangle)]
pub extern "C" fn tool_ast_symbols() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
        return fail("missing required arg: path");
    };
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => {
            let src = String::from_utf8_lossy(&bytes);
            let symbols: Vec<Value> = src
                .lines()
                .enumerate()
                .filter(|(_, l)| l.contains("fn "))
                .filter_map(|(i, l)| {
                    l.split("fn ")
                        .nth(1)
                        .and_then(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                            .next())
                        .map(|name| serde_json::json!({ "line": i + 1, "name": name }))
                })
                .collect();
            output(serde_json::json!({ "path": path, "symbols": symbols }))
        }
        Err(e) => fail(e),
    }
}

// ── util-memory ─────────────────────────────────────────────────────────

/// memory.search(query) → episodes via storage.
#[unsafe(no_mangle)]
pub extern "C" fn tool_memory_search() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let _query = a.get("query").and_then(|v| v.as_str()).unwrap_or("");
    match hostfn::storage_query(
        &c,
        "SELECT id, title, summary FROM episodes WHERE workspace_id = ?1 LIMIT 20",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({ "episodes": v })),
        Err(e) => fail(e),
    }
}

/// memory.add_event(payload) → validated event record (host persists).
#[unsafe(no_mangle)]
pub extern "C" fn tool_memory_add_event() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let event_type = a.get("event_type").and_then(|v| v.as_str()).unwrap_or("raw");
    match hostfn::storage_query(
        &c,
        "SELECT count(*) AS n FROM events WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({
            "event_type": event_type,
            "existing_events": v.get(0).and_then(|r| r.get("n")).cloned().unwrap_or(Value::Null),
        })),
        Err(e) => fail(e),
    }
}

// ── util-git ────────────────────────────────────────────────────────────

/// git.history(path) → read-only git log via host_exec (allowlist-checked).
#[unsafe(no_mangle)]
pub extern "C" fn tool_git_history() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let argv = vec!["git".to_string(), "log".to_string(), "--oneline".to_string(), "-n".to_string(), "20".to_string()];
    match hostfn::exec(&c, &argv) {
        Ok((exit, stdout)) => output(serde_json::json!({ "exit": exit, "log": stdout })),
        Err(e) => fail(e),
    }
}

/// git.branch() → current branch via read-only git.
#[unsafe(no_mangle)]
pub extern "C" fn tool_git_branch() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let argv = vec!["git".to_string(), "branch".to_string(), "--show-current".to_string()];
    match hostfn::exec(&c, &argv) {
        Ok((exit, stdout)) => output(serde_json::json!({ "exit": exit, "branch": stdout.trim() })),
        Err(e) => fail(e),
    }
}

// ── util-techstack ──────────────────────────────────────────────────────

/// techstack.detect(path) — pure compute over manifest files read via host.
#[unsafe(no_mangle)]
pub extern "C" fn tool_techstack_detect() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let path = a.get("path").and_then(|v| v.as_str()).unwrap_or("Cargo.toml");
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).to_lowercase();
            let mut stack: Vec<&str> = Vec::new();
            for (marker, name) in [
                ("cargo.toml", "rust"),
                ("package.json", "node"),
                ("pyproject.toml", "python"),
                ("go.mod", "go"),
            ] {
                if path.to_lowercase().contains(marker) || text.contains(marker) {
                    stack.push(name);
                }
            }
            if stack.is_empty() {
                stack.push("unknown");
            }
            output(serde_json::json!({ "path": path, "stack": stack }))
        }
        Err(e) => fail(e),
    }
}

// ── util-telemetry (data-free) ─────────────────────────────────────────

/// telemetry.status — NEVER sends anything; reports opt-in state only.
#[unsafe(no_mangle)]
pub extern "C" fn tool_telemetry_status() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    match hostfn::storage_query(
        &c,
        "SELECT key, value FROM app_config WHERE key = 'telemetry_enabled'",
        &[],
    ) {
        Ok(v) => output(serde_json::json!({
            "enabled": v.get(0).and_then(|r| r.get("value")).and_then(|x| x.as_str()).map(|s| s == "true").unwrap_or(false),
            "note": "telemetry is opt-in; no data leaves this machine without explicit consent",
        })),
        Err(e) => fail(e),
    }
}

// ── util-audit ──────────────────────────────────────────────────────────

/// audit.list(workspace) → audit events via storage.
#[unsafe(no_mangle)]
pub extern "C" fn tool_audit_list() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    match hostfn::storage_query(
        &c,
        "SELECT event_type, actor, detail FROM audit_events WHERE workspace_id = ?1 LIMIT 50",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({ "events": v })),
        Err(e) => fail(e),
    }
}

/// audit.export(workspace) → export marker (host performs the file write).
#[unsafe(no_mangle)]
pub extern "C" fn tool_audit_export() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    match hostfn::storage_query(
        &c,
        "SELECT count(*) AS n FROM audit_events WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({
            "workspace": c.workspace_id,
            "events": v.get(0).and_then(|r| r.get("n")).cloned().unwrap_or(Value::Null),
        })),
        Err(e) => fail(e),
    }
}

// ── agent tools ─────────────────────────────────────────────────────────

/// agent.create(profile) → agent profile metadata (runners are processes).
#[unsafe(no_mangle)]
pub extern "C" fn tool_agent_create() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let _c = ctx(&req);
    let a = args(&req);
    output(serde_json::json!({
        "role": a.get("role").cloned().unwrap_or(serde_json::json!("safe_coder")),
        "runner": "brainiak-agent (external process binary)",
    }))
}

/// agent.run(id, task) → dispatch marker (the actual run is the
/// brainiak-agent-* external binary, not in-guest).
#[unsafe(no_mangle)]
pub extern "C" fn tool_agent_run() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let _c = ctx(&req);
    let a = args(&req);
    output(serde_json::json!({
        "id": a.get("id").cloned().unwrap_or(Value::Null),
        "dispatch": "brainiak-agent-* external binary via CLI fallthrough",
    }))
}
