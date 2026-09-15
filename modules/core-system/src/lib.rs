//! core-system WASM module (S83-004).
//!
//! Tools: run_terminal_command, git_status, backup_workspace.
//! The guest NEVER executes subprocesses itself — every exec goes through
//! `host_exec`, and the host validates argv against the workspace policy
//! allowlist inside the host function (S83-004 acceptance: a compromised
//! wasm module requesting a denied command is rejected regardless).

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

/// run_terminal_command(command, args) → forwarded to host_exec.
/// The guest does NOT validate the allowlist — the host host-fn does.
#[unsafe(no_mangle)]
pub extern "C" fn tool_run_terminal_command() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(command) = a.get("command").and_then(|v| v.as_str()) else {
        return fail("missing required arg: command");
    };
    let mut argv = vec![command.to_string()];
    if let Some(extra) = a.get("args").and_then(|v| v.as_array()) {
        for arg in extra {
            if let Some(s) = arg.as_str() {
                argv.push(s.to_string());
            }
        }
    }
    match hostfn::exec(&c, &argv) {
        Ok((exit, stdout)) => output(serde_json::json!({
            "exit": exit, "stdout": stdout, "command": command,
        })),
        Err(e) => fail(e),
    }
}

/// git_status(workspace) → git status via host_exec(["git", "status", ...]).
#[unsafe(no_mangle)]
pub extern "C" fn tool_git_status() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let argv = vec!["git".to_string(), "status".to_string(), "--short".to_string()];
    match hostfn::exec(&c, &argv) {
        Ok((exit, stdout)) => output(serde_json::json!({
            "exit": exit,
            "status": stdout,
        })),
        Err(e) => fail(e),
    }
}

/// backup_workspace(workspace) → metadata via storage query (the backup
/// binary itself runs as a brainiak-backup subcommand process).
#[unsafe(no_mangle)]
pub extern "C" fn tool_backup_workspace() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    match hostfn::storage_query(
        &c,
        "SELECT count(*) AS backups FROM backups WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({
            "workspace": c.workspace_id,
            "backups": v.get(0).and_then(|r| r.get("backups")).cloned().unwrap_or(Value::Null),
        })),
        Err(e) => fail(e),
    }
}
