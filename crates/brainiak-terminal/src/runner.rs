//! Command runner for terminal sessions.

use crate::log::{MirrorLog, Stream};
use crate::native;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

/// Result of running a command.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RunResult {
    pub session_id: String,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub log_path: String,
}

/// Run a command in the native shell.
///
/// - `command`: The command string to execute
/// - `cwd`: Working directory (None = current dir)
/// - `timeout_secs`: Timeout in seconds (0 = no timeout)
/// - `background`: If true, spawn and return immediately with session ID
pub fn run(
    command: &str,
    cwd: Option<&str>,
    timeout_secs: u64,
    background: bool,
) -> anyhow::Result<RunResult> {
    let session_id = format!("term-{}", uuid::Uuid::new_v4().simple());
    let mut log = MirrorLog::new(&session_id)?;
    log.write_marker(&format!("SESSION STARTED: {}", command))?;

    let shell = native::detect_shell();
    let shell_name = shell.file_name().and_then(|n| n.to_str()).unwrap_or("sh");

    let mut cmd = Command::new(&shell);

    // Set shell-specific args
    if shell_name.contains("pwsh") || shell_name.contains("powershell") {
        cmd.args(["-NoProfile", "-Command", command]);
    } else if shell_name == "cmd" {
        cmd.args(["/C", command]);
    } else {
        // bash/zsh/sh
        cmd.args(["-c", command]);
    }

    // Set working directory
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }

    // Set up pipes
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    if background {
        // Background mode: spawn and return immediately
        let child = cmd.spawn()?;

        // Write PID file
        let pid = child.id();
        std::fs::write(crate::log::pid_path(&session_id), pid.to_string())?;

        log.write_marker(&format!("BACKGROUND PID: {}", pid))?;

        return Ok(RunResult {
            session_id: session_id.clone(),
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: false,
            log_path: crate::log::log_path(&session_id)
                .to_string_lossy()
                .to_string(),
        });
    }

    // Foreground mode: spawn and wait with timeout
    let mut child = cmd.spawn()?;

    // Write PID file for process tracking
    let pid = child.id();
    std::fs::write(crate::log::pid_path(&session_id), pid.to_string())?;

    let stdout = child.stdout.take().expect("stdout piped");
    let stderr = child.stderr.take().expect("stderr piped");

    // Read stdout and stderr in separate threads
    let stdout_session_id = session_id.clone();
    let stdout_handle = std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut log = MirrorLog::new(&stdout_session_id).unwrap();
        for line in reader.lines().map_while(Result::ok) {
            log.write_line(Stream::Stdout, &line).unwrap();
        }
    });

    let stderr_session_id = session_id.clone();
    let stderr_handle = std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        let mut log = MirrorLog::new(&stderr_session_id).unwrap();
        for line in reader.lines().map_while(Result::ok) {
            log.write_line(Stream::Stderr, &line).unwrap();
        }
    });

    // Wait with timeout
    let timeout = if timeout_secs > 0 {
        Some(Duration::from_secs(timeout_secs))
    } else {
        None
    };

    let (exit_code, timed_out) = match timeout {
        Some(t) => match child.wait_timeout(t) {
            Ok(Some(status)) => (status.code(), false),
            Ok(None) => {
                // Timed out
                let _ = child.kill();
                let _ = child.wait();
                (None, true)
            }
            Err(_) => (None, false),
        },
        None => {
            let status = child.wait()?;
            (status.code(), false)
        }
    };

    // Wait for log threads to finish
    let _ = stdout_handle.join();
    let _ = stderr_handle.join();

    log.write_marker(&format!(
        "SESSION ENDED: exit_code={:?}, timed_out={}",
        exit_code, timed_out
    ))?;

    // Read the log file for output
    let log_content = std::fs::read_to_string(log.path()).unwrap_or_default();
    let (stdout_output, stderr_output) = parse_log_output(&log_content);

    Ok(RunResult {
        session_id,
        exit_code,
        stdout: stdout_output,
        stderr: stderr_output,
        timed_out,
        log_path: log.path().to_string_lossy().to_string(),
    })
}

/// Parse the mirror log and extract stdout/stderr content.
fn parse_log_output(log_content: &str) -> (String, String) {
    let mut stdout = String::new();
    let mut stderr = String::new();

    for line in log_content.lines() {
        if line.contains("stdout | ")
            && let Some(content) = line.split("stdout | ").nth(1)
        {
            stdout.push_str(content);
            stdout.push('\n');
        } else if line.contains("stderr | ")
            && let Some(content) = line.split("stderr | ").nth(1)
        {
            stderr.push_str(content);
            stderr.push('\n');
        }
    }

    (stdout, stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_run_echo() {
        let result = run("echo hello", None, 0, false).unwrap();
        assert!(result.stdout.contains("hello") || result.stderr.contains("hello"));
        assert!(!result.timed_out);

        // Clean up
        let _ = std::fs::remove_file(&result.log_path);
    }

    #[test]
    fn test_run_with_timeout() {
        // On Unix, `sleep 10` will timeout.
        // On Windows, `timeout` reads stdin and can exit immediately when
        // stdin is not a console (flaky under test harnesses); `ping -n`
        // sleeps without touching stdin, so it is the reliable sleep.
        // No output redirection: `>nul` is a cmd-only device path and fails
        // outright under PowerShell hosts.
        let cmd = if cfg!(windows) {
            "ping -n 11 127.0.0.1"
        } else {
            "sleep 10"
        };
        let result = run(cmd, None, 1, false).unwrap();
        assert!(result.timed_out);

        let _ = std::fs::remove_file(&result.log_path);
    }

    #[test]
    fn test_run_background() {
        let result = run("echo hello", None, 0, true).unwrap();
        assert!(result.exit_code.is_none());
        assert!(!result.session_id.is_empty());

        // Clean up
        let _ = std::fs::remove_file(&result.log_path);
        let _ = std::fs::remove_file(crate::log::pid_path(&result.session_id));
    }
}
