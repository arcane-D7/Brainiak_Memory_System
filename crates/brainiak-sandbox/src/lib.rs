use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::process::Command;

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
        _ => return Err(anyhow!("task_id not supported")),
    };

    let output = Command::new(cmd).args(&cmd_args).current_dir(cwd).output()?;
    let raw = String::from_utf8_lossy(&output.stdout).to_string();
    let redacted = redact_output(&raw);
    let exit_code = output.status.code().unwrap_or(1);

    Ok(TaskResult {
        status: if output.status.success() { "completed" } else { "failed" }.to_string(),
        exit_code,
        summary: if output.status.success() {
            format!("{task_id} completed")
        } else {
            format!("{task_id} failed")
        },
        redacted_output: redacted,
    })
}

fn redact_output(input: &str) -> String {
    input
        .replace("AWS_SECRET_ACCESS_KEY", "[REDACTED]")
        .replace("PRIVATE KEY", "[REDACTED]")
}
