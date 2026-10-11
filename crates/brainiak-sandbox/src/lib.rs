use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Default maximum wall-clock time for any sandboxed task.
const TASK_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskResult {
    pub status: String,
    pub exit_code: i32,
    pub summary: String,
    /// Combined stdout + stderr, redacted.
    pub redacted_output: String,
}

/// A user-defined task that extends the built-in allowlist.
///
/// Callers (MCP, CLI, API) load custom tasks from storage and pass them to
/// `run_task_with_custom`. The sandbox crate stays decoupled from storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomTask {
    /// Unique identifier used to invoke the task (e.g. "pnpm_build").
    pub id: String,
    /// The program to run (e.g. "pnpm", "node", "python").
    /// Must not be an absolute path and must not contain shell meta-characters.
    pub command: String,
    /// Fixed arguments (appended before any runtime args).
    pub args: Vec<String>,
    /// Per-task timeout override. Falls back to `TASK_TIMEOUT_SECS` if None.
    pub timeout_secs: Option<u64>,
}

pub fn run_task(task_id: &str, args: &serde_json::Value, cwd: &str) -> Result<TaskResult> {
    run_task_with_custom(task_id, args, cwd, &[])
}

/// Run a task. Custom tasks in `custom` are tried before the built-in list.
pub fn run_task_with_custom(
    task_id: &str,
    args: &serde_json::Value,
    cwd: &str,
    custom: &[CustomTask],
) -> Result<TaskResult> {
    // Check custom tasks first so users can override built-ins if needed.
    if let Some(ct) = custom.iter().find(|t| t.id == task_id) {
        // Validate command: no absolute paths, no shell operators.
        validate_command(&ct.command)?;
        // Validate args: no shell metacharacters, no path escapes.
        validate_task_args(ct)?;
        let timeout = ct.timeout_secs.unwrap_or(TASK_TIMEOUT_SECS);
        return spawn_task(task_id, &ct.command, &ct.args, cwd, timeout);
    }

    // Resolve git root for git tasks: search up to 2 levels deep from cwd.
    let effective_cwd = if task_id.starts_with("git_") {
        find_git_root(cwd)
    } else {
        cwd.to_string()
    };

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
        // General aliases — same behaviour, shorter names.
        "lint" => {
            let mut v = vec!["clippy".to_string(), "--workspace".to_string()];
            v.push("--".to_string());
            v.push("-D".to_string());
            v.push("warnings".to_string());
            ("cargo", v)
        }
        "build" => (
            "cargo",
            vec!["build".to_string(), "--workspace".to_string()],
        ),
        "test" => ("cargo", vec!["test".to_string(), "--workspace".to_string()]),
        _ => {
            return Err(anyhow!(
                "unknown task_id '{}': no built-in or custom task matches",
                task_id
            ));
        }
    };

    spawn_task(task_id, cmd, &cmd_args, &effective_cwd, TASK_TIMEOUT_SECS)
}

/// Search up to 2 directory levels below `base` for a `.git` directory.
/// Returns the path of the directory that contains `.git`, or `base` unchanged.
///
/// This handles repos nested inside project roots, e.g.
/// `miPC/` (project root) → `miPC/miControl/.git` (1 level deep).
pub fn find_git_root(base: &str) -> String {
    let base_path = Path::new(base);

    // Level 0: base itself
    if base_path.join(".git").exists() {
        return base.to_string();
    }

    // Level 1: base/*/  .git
    if let Ok(entries) = fs::read_dir(base_path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join(".git").exists() {
                return p.to_string_lossy().to_string();
            }
        }
    }

    // Level 2: base/*/*/.git
    if let Ok(entries) = fs::read_dir(base_path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir()
                && let Ok(sub_entries) = fs::read_dir(&p)
            {
                for sub in sub_entries.flatten() {
                    let sp = sub.path();
                    if sp.is_dir() && sp.join(".git").exists() {
                        return sp.to_string_lossy().to_string();
                    }
                }
            }
        }
    }

    // Fallback: original cwd
    base.to_string()
}

/// Forbidden shell meta-characters for command arguments.
const SHELL_META: &[char] = &['|', ';', '&', '`', '$', '(', ')', '<', '>', '\n', '\r'];

/// Reject commands that look like shell injection attempts.
fn validate_command(cmd: &str) -> Result<()> {
    if cmd.contains('/') || cmd.contains('\\') {
        return Err(anyhow!("custom task command must not be an absolute path"));
    }
    if cmd.chars().any(|c| SHELL_META.contains(&c)) {
        return Err(anyhow!(
            "custom task command contains forbidden shell characters"
        ));
    }
    Ok(())
}

/// Validate that `args` from JSON don't contain shell metacharacters or path escapes.
///
/// Checks:
/// - No shell metacharacters (`|`, `;`, `&`, `$`, backticks, `()`, `<>`, newlines)
/// - No `..` path traversal in argument values that look like file paths
/// - No absolute paths in argument values that look like file paths
pub fn validate_task_args(task: &CustomTask) -> Result<()> {
    for arg in &task.args {
        if arg.chars().any(|c| SHELL_META.contains(&c)) {
            return Err(anyhow!(
                "task '{}' arg contains forbidden shell characters: {}",
                task.id,
                arg
            ));
        }
        // Path traversal / absolute path check for args that look like paths
        if arg.contains("..") {
            return Err(anyhow!(
                "task '{}' arg contains path traversal: {}",
                task.id,
                arg
            ));
        }
        if arg.starts_with('/') || (arg.len() > 1 && arg.as_bytes()[1] == b':') {
            // Unix absolute path or Windows "C:\" style
            return Err(anyhow!(
                "task '{}' arg is an absolute path: {}",
                task.id,
                arg
            ));
        }
    }
    Ok(())
}

fn spawn_task(
    task_id: &str,
    cmd: &str,
    cmd_args: &[String],
    cwd: &str,
    timeout_secs: u64,
) -> Result<TaskResult> {
    // Spawn the child process with captured stdout/stderr.
    let mut child = Command::new(cmd)
        .args(cmd_args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("failed to spawn '{}': {}", cmd, e))?;

    // Poll with try_wait so the deadline always terminates the child. The
    // previous channel+wait_with_output approach leaked the child process on
    // timeout: it returned an error but never killed the orphan.
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|e| anyhow!("task '{}' I/O error: {}", task_id, e))?;
                return finish_task(task_id, status, output.stdout, output.stderr);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    // Cancel: kill the runaway child instead of orphaning it.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(anyhow!(
                        "task '{}' timed out after {}s and was cancelled",
                        task_id,
                        timeout_secs
                    ));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(anyhow!("task '{}' I/O error: {}", task_id, e)),
        }
    }
}

/// Build the final TaskResult from an exited child's status and captured streams.
fn finish_task(
    task_id: &str,
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
) -> Result<TaskResult> {
    let stdout_raw = String::from_utf8_lossy(&stdout).to_string();
    let stderr_raw = String::from_utf8_lossy(&stderr).to_string();

    // Build a complete report: stdout first, then stderr if non-empty.
    let mut report = stdout_raw.trim().to_string();
    let stderr_trimmed = stderr_raw.trim().to_string();
    if !stderr_trimmed.is_empty() {
        if !report.is_empty() {
            report.push('\n');
        }
        report.push_str("[stderr]\n");
        report.push_str(&stderr_trimmed);
    }
    let redacted = redact_output(&report);
    let exit_code = status.code().unwrap_or(1);

    Ok(TaskResult {
        status: if status.success() {
            "completed"
        } else {
            "failed"
        }
        .to_string(),
        exit_code,
        summary: if status.success() {
            format!("{task_id} completed")
        } else {
            format!("{task_id} failed (exit {exit_code})")
        },
        redacted_output: redacted,
    })
}

fn redact_output(input: &str) -> String {
    // Redact KEY=VALUE pairs for known sensitive variable names
    let secret_keys = [
        "AWS_SECRET_ACCESS_KEY",
        "AWS_ACCESS_KEY_ID",
        "OPENAI_API_KEY",
        "BRAINIAK_API_KEY",
        "PASSWORD",
        "TOKEN",
        "SECRET",
    ];
    let mut out = input.to_string();
    for key in &secret_keys {
        // Match KEY=<non-whitespace> and replace the whole token
        let pattern = format!("{key}=[^\\s]*");
        if let Ok(re) = regex::Regex::new(&pattern) {
            out = re
                .replace_all(&out, format!("{key}=[REDACTED]"))
                .to_string();
        }
        // Also replace bare key occurrence (e.g. in log lines without "=")
        out = out.replace(key, "[REDACTED]");
    }
    // Redact PEM-style private key markers
    out = out.replace("PRIVATE KEY", "[REDACTED]");
    out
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
        assert!(
            msg.contains("unknown task_id"),
            "error should mention unknown task: {msg}"
        );
    }

    #[test]
    fn custom_task_runs_git_version() {
        let custom = vec![CustomTask {
            id: "git_version".to_string(),
            command: "git".to_string(),
            args: vec!["--version".to_string()],
            timeout_secs: Some(5),
        }];
        let result = run_task_with_custom("git_version", &serde_json::json!({}), ".", &custom);
        assert!(
            result.is_ok(),
            "custom git --version should succeed: {result:?}"
        );
        let tr = result.unwrap();
        assert!(
            tr.redacted_output.contains("git"),
            "output should contain 'git': {}",
            tr.redacted_output
        );
    }

    #[test]
    fn custom_task_absolute_path_rejected() {
        let custom = vec![CustomTask {
            id: "evil".to_string(),
            command: "/bin/rm".to_string(),
            args: vec![],
            timeout_secs: None,
        }];
        let result = run_task_with_custom("evil", &serde_json::json!({}), ".", &custom);
        assert!(result.is_err());
    }

    #[test]
    fn custom_task_shell_injection_rejected() {
        let custom = vec![CustomTask {
            id: "inject".to_string(),
            command: "echo; rm -rf /".to_string(),
            args: vec![],
            timeout_secs: None,
        }];
        let result = run_task_with_custom("inject", &serde_json::json!({}), ".", &custom);
        assert!(result.is_err());
    }

    #[test]
    fn redact_output_masks_secrets() {
        let output = "token AWS_SECRET_ACCESS_KEY=XYZ PRIVATE KEY data";
        let redacted = redact_output(output);
        assert!(!redacted.contains("XYZ"));
        assert!(!redacted.contains("PRIVATE KEY"));
    }

    // Sprint 17: Additional args validation tests

    #[test]
    fn path_traversal_in_args_rejected() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "cat".to_string(),
            args: vec!["../../../etc/passwd".to_string()],
            timeout_secs: None,
        };
        let result = validate_task_args(&task);
        assert!(result.is_err(), "path traversal should be rejected");
    }

    #[test]
    fn absolute_windows_path_rejected() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "notepad".to_string(),
            args: vec!["C:\\Windows\\System32\\calc.exe".to_string()],
            timeout_secs: None,
        };
        let result = validate_task_args(&task);
        assert!(result.is_err(), "absolute windows path should be rejected");
    }

    #[test]
    fn shell_meta_in_args_rejected() {
        for meta in &[";", "&", "|", "$", "`", "(", ")", "<", ">"] {
            let task = CustomTask {
                id: "bad".to_string(),
                command: "echo".to_string(),
                args: vec![format!("hello{meta}rm -rf /")],
                timeout_secs: None,
            };
            let result = validate_task_args(&task);
            assert!(
                result.is_err(),
                "shell meta '{meta}' should be rejected in args"
            );
        }
    }

    #[test]
    fn valid_args_accepted() {
        let task = CustomTask {
            id: "good".to_string(),
            command: "echo".to_string(),
            args: vec!["hello".to_string(), "world".to_string()],
            timeout_secs: None,
        };
        let result = validate_task_args(&task);
        assert!(result.is_ok(), "valid args should be accepted");
    }

    #[test]
    fn custom_task_timeout_override() {
        let custom = vec![CustomTask {
            id: "fast".to_string(),
            command: "git".to_string(),
            args: vec!["--version".to_string()],
            timeout_secs: Some(1),
        }];
        let result = run_task_with_custom("fast", &serde_json::json!({}), ".", &custom);
        assert!(result.is_ok(), "fast custom task should succeed");
    }

    #[test]
    fn timeout_cancels_runaway_task() {
        // Cross-platform "sleep forever" task. The child must be killed at the
        // deadline instead of leaking as an orphan (S101-004 cancellation).
        let (command, args) = if cfg!(windows) {
            (
                "ping",
                vec!["-n".to_string(), "60".to_string(), "127.0.0.1".to_string()],
            )
        } else {
            ("sleep", vec!["60".to_string()])
        };
        let custom = vec![CustomTask {
            id: "runaway".to_string(),
            command: command.to_string(),
            args,
            timeout_secs: Some(1),
        }];
        let started = std::time::Instant::now();
        let error = run_task_with_custom("runaway", &serde_json::json!({}), ".", &custom)
            .expect_err("runaway task must hit the deadline");
        let elapsed = started.elapsed();
        assert!(
            error.to_string().contains("timed out"),
            "error should report cancellation: {error}"
        );
        // Well under the 60s child sleep; proves we did not wait for the child.
        assert!(
            elapsed < Duration::from_secs(10),
            "timeout must cancel promptly, took {elapsed:?}"
        );
    }

    #[test]
    fn validate_command_rejects_absolute_paths() {
        assert!(
            validate_command("/bin/ls").is_err(),
            "absolute unix path should be rejected"
        );
        assert!(
            validate_command("C:\\Windows\\notepad").is_err(),
            "absolute windows path should be rejected"
        );
    }

    #[test]
    fn validate_command_rejects_shell_meta() {
        assert!(
            validate_command("echo; rm -rf /").is_err(),
            "shell meta in command should be rejected"
        );
    }

    // Sprint 17.8: Additional sandbox tests (target 5+)

    #[test]
    fn args_validation_rejects_pipe() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "echo".to_string(),
            args: vec!["hello | cat /etc/passwd".to_string()],
            timeout_secs: None,
        };
        assert!(validate_task_args(&task).is_err());
    }

    #[test]
    fn args_validation_rejects_backtick() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "echo".to_string(),
            args: vec!["hello `whoami`".to_string()],
            timeout_secs: None,
        };
        assert!(validate_task_args(&task).is_err());
    }

    #[test]
    fn args_validation_rejects_dollar() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "echo".to_string(),
            args: vec!["hello $HOME".to_string()],
            timeout_secs: None,
        };
        assert!(validate_task_args(&task).is_err());
    }

    #[test]
    fn args_validation_rejects_path_traversal_parents() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "cat".to_string(),
            args: vec!["..\\..\\Windows\\System32\\calc.exe".to_string()],
            timeout_secs: None,
        };
        assert!(validate_task_args(&task).is_err());
    }

    #[test]
    fn args_validation_rejects_unix_absolute_path() {
        let task = CustomTask {
            id: "bad".to_string(),
            command: "cat".to_string(),
            args: vec!["/etc/passwd".to_string()],
            timeout_secs: None,
        };
        assert!(validate_task_args(&task).is_err());
    }

    #[test]
    fn args_validation_accepts_safe_relative_path() {
        let task = CustomTask {
            id: "good".to_string(),
            command: "cat".to_string(),
            args: vec!["src/main.rs".to_string()],
            timeout_secs: None,
        };
        assert!(validate_task_args(&task).is_ok());
    }

    #[test]
    fn custom_task_shell_injection_semicolon_rejected() {
        let custom = vec![CustomTask {
            id: "evil".to_string(),
            command: "echo; cat /etc/shadow".to_string(),
            args: vec![],
            timeout_secs: None,
        }];
        let result = run_task_with_custom("evil", &serde_json::json!({}), ".", &custom);
        assert!(result.is_err());
    }

    #[test]
    fn custom_task_null_bytes_rejected() {
        let custom = vec![CustomTask {
            id: "bad".to_string(),
            command: "echo".to_string(),
            args: vec!["hello\x00evil".to_string()],
            timeout_secs: None,
        }];
        let result = run_task_with_custom("bad", &serde_json::json!({}), ".", &custom);
        assert!(result.is_err());
    }

    #[test]
    fn find_git_root_finds_self() {
        let root = find_git_root(".");
        assert!(!root.is_empty());
    }
}
