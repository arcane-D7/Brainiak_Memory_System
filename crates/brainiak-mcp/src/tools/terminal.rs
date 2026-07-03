//! Terminal tools for the MCP server.
//!
//! These tools delegate to the `brainiak-terminal` binary:
//! - terminal_run: Run a command in the native shell
//! - terminal_output: Get output from a terminal session
//! - terminal_list: List terminal sessions
//! - terminal_stop: Stop a terminal session

use brainiak_core::{ToolError, ToolRequest, ToolResponse};
use std::process::Command;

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

    let cwd = request.args.get("cwd").and_then(|v| v.as_str());

    let timeout = request
        .args
        .get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let background = request
        .args
        .get("background")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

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

    let output = cmd
        .output()
        .map_err(|e| ToolError::Internal(format!("failed to run brainiak-terminal: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    // Parse JSON output
    match serde_json::from_str::<serde_json::Value>(&stdout) {
        Ok(json) => Ok(ToolResponse {
            ok: true,
            output: json,
        }),
        Err(_) => {
            // If JSON parsing fails, return raw output
            Ok(ToolResponse {
                ok: output.status.success(),
                output: serde_json::json!({
                    "stdout": stdout,
                    "stderr": String::from_utf8_lossy(&output.stderr).to_string(),
                    "exit_code": output.status.code(),
                }),
            })
        }
    }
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

    let output = cmd
        .output()
        .map_err(|e| ToolError::Internal(format!("failed to run brainiak-terminal: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    match serde_json::from_str::<serde_json::Value>(&stdout) {
        Ok(json) => Ok(ToolResponse {
            ok: true,
            output: json,
        }),
        Err(_) => Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({ "error": "failed to parse terminal output", "raw": stdout }),
        }),
    }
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

    let output = cmd
        .output()
        .map_err(|e| ToolError::Internal(format!("failed to run brainiak-terminal: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    match serde_json::from_str::<serde_json::Value>(&stdout) {
        Ok(json) => Ok(ToolResponse {
            ok: true,
            output: json,
        }),
        Err(_) => Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({ "error": "failed to parse session list", "raw": stdout }),
        }),
    }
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

    let output = cmd
        .output()
        .map_err(|e| ToolError::Internal(format!("failed to run brainiak-terminal: {e}")))?;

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
}
