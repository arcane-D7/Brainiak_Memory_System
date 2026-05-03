use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Default maximum wall-clock time for any sandboxed task.
const TASK_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskResult {
    pub status: String,
    pub exit_code: i32,
    pub summary: String,
    pub redacted_output: String,
}

pub fn run_task(task_id: &str, args: &serde_json::Value, cwd: &str) -> Result<TaskResult> {
    let (cmd, cmd_args): (&str, Vec<String>) = match task_id {
        "pnpm_test" => {
            let mut v = vec!["test".to_string()];
            if let Some(filter) = args.get("filter").and_then(|v| v.as_str()) {
                v.push("--filter".to_string());
                v.push(filter.to_string());
            }
            ("pnpm", v)
        }
        "pnpm_lint" => ("pnpm", vec!["lint".to_string()]),
        "pnpm_typecheck" => ("pnpm", vec!["typecheck".to_string()]),
        "git_status" => ("git", vec!["status".to_string(), "--short".to_string()]),
        "git_diff" => ("git", vec!["diff".to_string()]),
        "cargo_check" => {
            let mut v = vec!["check".to_string()];
            if let Some(pkg) = args.get("package").and_then(|v| v.as_str()) {
                v.push("-p".to_string());
                v.push(pkg.to_string());
            } else {
                v.push("--workspace".to_string());
            }
            ("cargo", v)
        }
        "cargo_build" => {
            let mut v = vec!["build".to_string()];
            if let Some(pkg) = args.get("package").and_then(|v| v.as_str()) {
                v.push("-p".to_string());
                v.push(pkg.to_string());
            } else {
                v.push("--workspace".to_string());
            }
            ("cargo", v)
        }
        "cargo_test" => {
            let mut v = vec!["test".to_string()];
            if let Some(pkg) = args.get("package").and_then(|v| v.as_str()) {
                v.push("-p".to_string());
                v.push(pkg.to_string());
            } else {
                v.push("--workspace".to_string());
            }
            ("cargo", v)
        }
        "cargo_clippy" => {
            let mut v = vec!["clippy".to_string()];
            if let Some(pkg) = args.get("package").and_then(|v| v.as_str()) {
                v.push("-p".to_string());
                v.push(pkg.to_string());
            } else {
                v.push("--workspace".to_string());
            }
            v.push("--".to_string());
            v.push("-D".to_string());
            v.push("warnings".to_string());
            ("cargo", v)
        }
        _ => return Err(anyhow!("task_id '{}' not in allowlist", task_id)),
    };

    // Spawn the child process with captured stdout/stderr.
    let mut child = Command::new(cmd)
        .args(&cmd_args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("failed to spawn '{}': {}", cmd, e))?;

    // Use a background thread + channel for cross-platform timeout.
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });

    let output = match rx.recv_timeout(Duration::from_secs(TASK_TIMEOUT_SECS)) {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return Err(anyhow!("task '{}' I/O error: {}", task_id, e)),
        Err(_) => return Err(anyhow!("task '{}' timed out after {}s", task_id, TASK_TIMEOUT_SECS)),
    };

    let raw = String::from_utf8_lossy(&output.stdout).to_string();
    let redacted = redact_output(&raw);
    let exit_code = output.status.code().unwrap_or(1);

    Ok(TaskResult {
        status: if output.status.success() { "completed" } else { "failed" }.to_string(),
        exit_code,
        summary: if output.status.success() {
            format!("{task_id} completed")
        } else {
            format!("{task_id} failed (exit {exit_code})")
        },
        redacted_output: redacted,
    })
}

fn redact_output(input: &str) -> String {
    input
        .replace("AWS_SECRET_ACCESS_KEY", "[REDACTED]")
        .replace("PRIVATE KEY", "[REDACTED]")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_task_is_rejected() {
        let result = run_task("rm_everything", &serde_json::json!({}), ".");
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("allowlist"), "error should mention allowlist: {msg}");
    }

    #[test]
    fn redact_output_masks_secrets() {
        let output = "token AWS_SECRET_ACCESS_KEY=XYZ PRIVATE KEY data";
        let redacted = redact_output(output);
        assert!(!redacted.contains("XYZ"));
        assert!(!redacted.contains("PRIVATE KEY"));
    }
}
