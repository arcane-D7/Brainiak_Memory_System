//! Session manager for terminal sessions.
//!
//! Lists all terminal sessions and stops running sessions.

use crate::log::{log_dir, log_path, pid_path};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;

/// Information about a terminal session.
#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub pid: Option<u32>,
    pub running: bool,
    pub log_path: String,
    pub created_at: Option<String>,
    pub completed: bool,
    pub exit_code: Option<i32>,
}

/// List all terminal sessions.
///
/// If `running_only` is true, only returns sessions with a running process.
pub fn list_sessions(running_only: bool) -> anyhow::Result<Vec<SessionInfo>> {
    let dir = log_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut sessions = Vec::new();

    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();

        // Only process .log files
        if path.extension().and_then(|e| e.to_str()) != Some("log") {
            continue;
        }

        let session_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();

        if session_id.is_empty() {
            continue;
        }

        let info = get_session_info(&session_id)?;

        if running_only && !info.running {
            continue;
        }

        sessions.push(info);
    }

    // Sort by created_at descending (newest first)
    sessions.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    Ok(sessions)
}

/// Get information about a specific session.
pub fn get_session_info(session_id: &str) -> anyhow::Result<SessionInfo> {
    let log_path_buf = log_path(session_id);
    let pid_path_buf = pid_path(session_id);

    // Read PID from PID file
    let pid = if pid_path_buf.exists() {
        fs::read_to_string(&pid_path_buf)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
    } else {
        None
    };

    // Check if process is running
    let running = if let Some(pid) = pid {
        is_process_running(pid)
    } else {
        false
    };

    // Parse log file for metadata
    let (created_at, completed, exit_code) = if log_path_buf.exists() {
        parse_session_metadata(&log_path_buf)
    } else {
        (None, false, None)
    };

    Ok(SessionInfo {
        session_id: session_id.to_string(),
        pid,
        running,
        log_path: log_path_buf.to_string_lossy().to_string(),
        created_at,
        completed,
        exit_code,
    })
}

/// Stop a terminal session.
///
/// Sends the specified signal to the process.
pub fn stop_session(session_id: &str, signal: &str) -> anyhow::Result<bool> {
    let pid_file = pid_path(session_id);

    if !pid_file.exists() {
        anyhow::bail!("session PID file not found: {}", session_id);
    }

    let pid: u32 = fs::read_to_string(&pid_file)?
        .trim()
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid PID: {}", e))?;

    if !is_process_running(pid) {
        // Process already dead — clean up PID file
        let _ = fs::remove_file(&pid_file);

        // Write stop marker to log
        let log_path_buf = log_path(session_id);
        if log_path_buf.exists()
            && let Ok(mut log) = crate::log::MirrorLog::new(session_id)
        {
            let _ = log.write_marker("SESSION STOPPED: process already dead");
        }

        return Ok(false);
    }

    // Send signal
    let killed = kill_process(pid, signal)?;

    if killed {
        // Write stop marker to log
        let log_path_buf = log_path(session_id);
        if log_path_buf.exists()
            && let Ok(mut log) = crate::log::MirrorLog::new(session_id)
        {
            let _ = log.write_marker(&format!("SESSION STOPPED: signal={}", signal));
        }

        // Clean up PID file
        let _ = fs::remove_file(&pid_file);
    }

    Ok(killed)
}

/// Check if a process is running.
fn is_process_running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // Send signal 0 (check if process exists)
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }
    #[cfg(windows)]
    {
        // On Windows, use tasklist to check
        let output = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {}", pid), "/NH"])
            .output();

        match output {
            Ok(o) => {
                let stdout = String::from_utf8_lossy(&o.stdout);
                stdout.contains(&pid.to_string())
            }
            Err(_) => false,
        }
    }
}

/// Kill a process with the specified signal.
fn kill_process(pid: u32, signal: &str) -> anyhow::Result<bool> {
    #[cfg(unix)]
    {
        let sig = match signal {
            "SIGKILL" | "9" => 9,
            "SIGTERM" | "15" => 15,
            "SIGINT" | "2" => 2,
            _ => 15, // Default to SIGTERM
        };

        unsafe {
            let result = libc::kill(pid as i32, sig);
            if result == 0 {
                Ok(true)
            } else {
                anyhow::bail!("failed to kill process {}", pid);
            }
        }
    }
    #[cfg(windows)]
    {
        // On Windows, use taskkill
        let force = signal == "SIGKILL";
        let mut cmd = Command::new("taskkill");
        cmd.arg("/PID").arg(pid.to_string());
        if force {
            cmd.arg("/F");
        }

        let output = cmd.output()?;
        Ok(output.status.success())
    }
}

/// Parse session metadata from the log file.
fn parse_session_metadata(log_path: &PathBuf) -> (Option<String>, bool, Option<i32>) {
    let content = match fs::read_to_string(log_path) {
        Ok(c) => c,
        Err(_) => return (None, false, None),
    };

    let mut created_at = None;
    let mut completed = false;
    let mut exit_code = None;

    for line in content.lines() {
        if line.starts_with('[') {
            // Extract timestamp
            if let Some(close) = line.find(']') {
                let timestamp = &line[1..close];
                if created_at.is_none() {
                    created_at = Some(timestamp.to_string());
                }
            }

            // Check for SESSION ENDED marker
            if line.contains("MARKER | SESSION ENDED") {
                completed = true;
                // Extract exit code
                if let Some(code_part) = line.split("exit_code=").nth(1) {
                    let code_str = code_part.split(',').next().unwrap_or("");
                    if let Ok(code) = code_str.parse::<i32>() {
                        exit_code = Some(code);
                    }
                }
            }
        }
    }

    (created_at, completed, exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner;

    #[test]
    fn test_list_sessions_empty() {
        // Should not error even when no sessions exist
        let result = list_sessions(false);
        assert!(result.is_ok());
    }

    #[test]
    fn test_list_sessions_after_run() {
        let result = runner::run("echo test_list_sessions", None, 0, false).unwrap();

        let sessions = list_sessions(false).unwrap();
        assert!(sessions.iter().any(|s| s.session_id == result.session_id));

        let _ = fs::remove_file(&result.log_path);
    }

    #[test]
    fn test_get_session_info() {
        let result = runner::run("echo test_get_info", None, 0, false).unwrap();

        let info = get_session_info(&result.session_id).unwrap();
        assert_eq!(info.session_id, result.session_id);
        assert!(info.completed);

        let _ = fs::remove_file(&result.log_path);
    }

    #[test]
    fn test_stop_nonexistent_session() {
        let result = stop_session("nonexistent-session-id", "SIGTERM");
        assert!(result.is_err());
    }

    #[test]
    fn test_stop_dead_session() {
        // Run a quick command that completes
        let result = runner::run("echo test_stop_dead", None, 0, false).unwrap();

        // The process should already be dead (command completed)
        // Try to stop it — should return false (already dead)
        let stopped = stop_session(&result.session_id, "SIGTERM").unwrap();
        assert!(!stopped); // false = process already dead

        let _ = fs::remove_file(&result.log_path);
    }
}
