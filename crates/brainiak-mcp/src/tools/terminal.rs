//! Terminal tools for the MCP server.
//!
//! These tools delegate to the `brainiak-terminal` binary:
//! - terminal_run: Run a command in the native shell
//! - terminal_output: Get output from a terminal session
//! - terminal_list: List terminal sessions
//! - terminal_stop: Stop a terminal session

use brainiak_core::{ToolError, ToolRequest, ToolResponse};
use std::path::Path;
use std::process::Command;

/// Commands allowed to run through the terminal tool.
const DEFAULT_ALLOWED_COMMANDS: &[&str] = &[
    "cargo",
    "npm",
    "npx",
    "pnpm",
    "node",
    "tsc",
    "vitest",
    "biome",
    "git",
    "pwsh",
    "powershell",
    "rustc",
    "rustfmt",
    "clippy-driver",
    "echo",
];

/// Hard ceiling on timeout (seconds) — anything above is rejected.
const MAX_TIMEOUT_SECS: u64 = 600;

/// Hard ceiling on output truncation (bytes).
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

/// Structured result from the brainiak-terminal binary.
#[derive(serde::Serialize, serde::Deserialize)]
struct TerminalResult {
    exit_code: i32,
    stdout: String,
    stderr: String,
    duration_ms: u64,
    #[serde(default)]
    session_id: Option<String>,
}

/// Error message when brainiak-terminal binary is not found.
const BINARY_NOT_FOUND_MSG: &str = "brainiak-terminal binary not installed. \
    Run 'cargo build -p brainiak-terminal' and add to PATH, \
    or run 'scripts/install-terminal.ps1' if available.";

/// Find the brainiak-terminal binary.
fn terminal_binary() -> String {
    // Check BRAINIAK_TERMINAL env var first
    if let Ok(path) = std::env::var("BRAINIAK_TERMINAL") {
        return path;
    }
    // Default: assume it's in PATH
    "brainiak-terminal".to_string()
}

/// terminal_run tool: Run a command in the native shell.
pub fn terminal_run_tool(request: &ToolRequest) -> Result<ToolResponse, ToolError> {
    let command = request
        .args
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::MissingParam {
            name: "command".into(),
        })?;

    // ── Step 1: Parse and validate command against allowlist ──────────
    let argv = shlex::split(command).ok_or_else(|| ToolError::InvalidArgs {
        field: "command".into(),
        message: "failed to parse command string".into(),
    })?;

    if argv.is_empty() {
        return Err(ToolError::InvalidArgs {
            field: "command".into(),
            message: "empty command".into(),
        });
    }

    let program = &argv[0];
    let program_name = Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program);

    if !DEFAULT_ALLOWED_COMMANDS.contains(&program_name)
        && !DEFAULT_ALLOWED_COMMANDS.contains(&program.as_str())
    {
        return Err(ToolError::CommandBlocked {
            command: program.clone(),
        });
    }

    // ── Step 2: Validate timeout ceiling ──────────────────────────────
    let timeout = request
        .args
        .get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    if timeout > MAX_TIMEOUT_SECS {
        return Err(ToolError::InvalidArgs {
            field: "timeout".into(),
            message: format!(
                "timeout {} exceeds maximum of {} seconds",
                timeout, MAX_TIMEOUT_SECS
            ),
        });
    }

    let cwd = request.args.get("cwd").and_then(|v| v.as_str());

    let background = request
        .args
        .get("background")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // ── Step 3: Delegate to brainiak-terminal binary ──────────────────
    let mut cmd = Command::new(terminal_binary());
    cmd.arg("run").arg(command).arg("--format").arg("json");

    if let Some(cwd) = cwd {
        cmd.arg("--cwd").arg(cwd);
    }
    if timeout > 0 {
        cmd.arg("--timeout").arg(timeout.to_string());
    }
    if background {
        cmd.arg("--background");
    }

    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "isError": true,
                    "content": [{
                        "type": "text",
                        "text": BINARY_NOT_FOUND_MSG
                    }]
                }),
            });
        }
        Err(e) => {
            return Err(ToolError::Internal(format!(
                "failed to run brainiak-terminal: {e}"
            )));
        }
    };

    let mut stdout = String::from_utf8_lossy(&output.stdout).to_string();

    // ── Step 4: Truncate output if it exceeds the hard ceiling ────────
    if stdout.len() > MAX_OUTPUT_BYTES {
        stdout.truncate(MAX_OUTPUT_BYTES);
    }

    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let exit_code = output.status.code();

    // Parse JSON output — try structured TerminalResult first
    let json = serde_json::from_str::<TerminalResult>(&stdout)
        .map(|r| serde_json::to_value(r).unwrap_or_default())
        .or_else(|_| serde_json::from_str::<serde_json::Value>(&stdout))
        .unwrap_or_else(|_| {
            serde_json::json!({
                "stdout": stdout,
                "stderr": stderr,
                "exit_code": exit_code,
            })
        });

    Ok(ToolResponse {
        ok: output.status.success(),
        output: json,
    })
}

/// terminal_output tool: Get output from a terminal session.
pub fn terminal_output_tool(request: &ToolRequest) -> Result<ToolResponse, ToolError> {
    let session_id = request
        .args
        .get("session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::MissingParam {
            name: "session_id".into(),
        })?;

    let lines = request
        .args
        .get("lines")
        .and_then(|v| v.as_u64())
        .unwrap_or(100) as usize;

    let filter = request.args.get("filter").and_then(|v| v.as_str());

    let stream = request
        .args
        .get("stream")
        .and_then(|v| v.as_str())
        .unwrap_or("all");

    let mut cmd = Command::new(terminal_binary());
    cmd.arg("output")
        .arg(session_id)
        .arg("--format")
        .arg("json");
    cmd.arg("--lines").arg(lines.to_string());
    cmd.arg("--stream").arg(stream);

    if let Some(filter) = filter {
        cmd.arg("--filter").arg(filter);
    }

    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "isError": true,
                    "content": [{
                        "type": "text",
                        "text": BINARY_NOT_FOUND_MSG
                    }]
                }),
            });
        }
        Err(e) => {
            return Err(ToolError::Internal(format!(
                "failed to run brainiak-terminal: {e}"
            )));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let exit_code = output.status.code();

    // Parse JSON output — try structured TerminalResult first
    let json = serde_json::from_str::<TerminalResult>(&stdout)
        .map(|r| serde_json::to_value(r).unwrap_or_default())
        .or_else(|_| serde_json::from_str::<serde_json::Value>(&stdout))
        .unwrap_or_else(|_| {
            serde_json::json!({
                "error": "failed to parse terminal output",
                "raw": stdout,
                "stderr": stderr,
                "exit_code": exit_code,
            })
        });

    Ok(ToolResponse {
        ok: output.status.success(),
        output: json,
    })
}

/// terminal_list tool: List terminal sessions.
pub fn terminal_list_tool(request: &ToolRequest) -> Result<ToolResponse, ToolError> {
    let running_only = request
        .args
        .get("running_only")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut cmd = Command::new(terminal_binary());
    cmd.arg("list").arg("--format").arg("json");

    if running_only {
        cmd.arg("--running-only");
    }

    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "isError": true,
                    "content": [{
                        "type": "text",
                        "text": BINARY_NOT_FOUND_MSG
                    }]
                }),
            });
        }
        Err(e) => {
            return Err(ToolError::Internal(format!(
                "failed to run brainiak-terminal: {e}"
            )));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let exit_code = output.status.code();

    // Parse JSON output — try structured TerminalResult first
    let json = serde_json::from_str::<TerminalResult>(&stdout)
        .map(|r| serde_json::to_value(r).unwrap_or_default())
        .or_else(|_| serde_json::from_str::<serde_json::Value>(&stdout))
        .unwrap_or_else(|_| {
            serde_json::json!({
                "error": "failed to parse session list",
                "raw": stdout,
                "stderr": stderr,
                "exit_code": exit_code,
            })
        });

    // Wrap in { sessions: [...], count: N } structure for consistency
    let mut sessions = match &json {
        serde_json::Value::Array(arr) => arr.clone(),
        serde_json::Value::Object(obj) => {
            // If the parsed object has a "sessions" array, use it directly
            if let Some(s) = obj.get("sessions").and_then(|v| v.as_array()) {
                s.clone()
            } else {
                // Single session object — wrap in array
                vec![json.clone()]
            }
        }
        _ => vec![],
    };

    // Limit the number of sessions returned to prevent unbounded growth
    // in the response. Default: 50 most recent sessions.
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as usize;
    if sessions.len() > limit {
        sessions = sessions.into_iter().take(limit).collect();
    }
    let count = sessions.len();

    Ok(ToolResponse {
        ok: output.status.success(),
        output: serde_json::json!({
            "sessions": sessions,
            "count": count,
        }),
    })
}

/// terminal_stop tool: Stop a terminal session.
pub fn terminal_stop_tool(request: &ToolRequest) -> Result<ToolResponse, ToolError> {
    let session_id = request
        .args
        .get("session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::MissingParam {
            name: "session_id".into(),
        })?;

    let signal = request
        .args
        .get("signal")
        .and_then(|v| v.as_str())
        .unwrap_or("SIGTERM");

    let mut cmd = Command::new(terminal_binary());
    cmd.arg("stop").arg(session_id).arg("--signal").arg(signal);

    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "isError": true,
                    "content": [{
                        "type": "text",
                        "text": BINARY_NOT_FOUND_MSG
                    }]
                }),
            });
        }
        Err(e) => {
            return Err(ToolError::Internal(format!(
                "failed to run brainiak-terminal: {e}"
            )));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    Ok(ToolResponse {
        ok: output.status.success(),
        output: serde_json::json!({
            "session_id": session_id,
            "signal": signal,
            "message": stdout.trim(),
            "error": stderr.trim(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;

    fn make_request(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test-workspace".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test-req-id".to_string(),
        }
    }

    #[test]
    fn test_terminal_run_missing_command() {
        let request = make_request("terminal_run", serde_json::json!({}));
        let result = terminal_run_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_terminal_output_missing_session_id() {
        let request = make_request("terminal_output", serde_json::json!({}));
        let result = terminal_output_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_terminal_stop_missing_session_id() {
        let request = make_request("terminal_stop", serde_json::json!({}));
        let result = terminal_stop_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_terminal_list_no_args() {
        // Should not error even with no args
        let request = make_request("terminal_list", serde_json::json!({}));
        // This will try to run brainiak-terminal, which may not be installed
        // Just check it doesn't panic
        let _ = terminal_list_tool(&request);
    }

    // ── UX-5102: Allowlist and validation tests ───────────────────────

    #[test]
    fn test_terminal_run_rejects_non_allowlisted_command() {
        let request = make_request(
            "terminal_run",
            serde_json::json!({
                "command": "rm -rf /"
            }),
        );
        let result = terminal_run_tool(&request);
        assert!(result.is_err());
        match result.unwrap_err() {
            ToolError::CommandBlocked { command } => {
                assert!(command.contains("rm") || command.contains("rm -rf /"));
            }
            other => panic!("expected CommandBlocked, got: {other:?}"),
        }
    }

    #[test]
    fn test_terminal_run_rejects_excessive_timeout() {
        let request = make_request(
            "terminal_run",
            serde_json::json!({
                "command": "cargo build",
                "timeout": 9999
            }),
        );
        let result = terminal_run_tool(&request);
        match result.unwrap_err() {
            ToolError::InvalidArgs { field, message } => {
                assert_eq!(field, "timeout");
                assert!(message.contains("9999"));
            }
            other => panic!("expected InvalidArgs, got: {other:?}"),
        }
    }

    #[test]
    fn test_terminal_run_accepts_allowlisted_command() {
        let request = make_request(
            "terminal_run",
            serde_json::json!({
                "command": "cargo build"
            }),
        );
        let result = terminal_run_tool(&request);
        // It might fail because brainiak-terminal isn't in PATH,
        // but it should NOT fail with CommandBlocked
        if let Err(e) = &result {
            assert!(
                !matches!(e, ToolError::CommandBlocked { .. }),
                "got CommandBlocked for allowlisted command: {e:?}"
            );
        }
    }
}
