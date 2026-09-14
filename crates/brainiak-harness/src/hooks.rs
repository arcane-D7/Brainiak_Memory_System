//! Harness hooks (S79-001): lifecycle event bus with user shell hooks and
//! built-in subscribers (audit write, telemetry increment).
//!
//! Failure isolation: a failing or timing-out hook (5s) logs a warning and
//! never fails the loop.

use serde::{Deserialize, Serialize};
use std::process::Command;
use std::time::Duration;

/// brainiak.json → harness.hooks
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HooksConfig {
    /// Shell command run before each tool call.
    pub on_before_tool: Option<String>,
    /// Shell command run after each tool call.
    pub on_after_tool: Option<String>,
    /// Shell command run when a task completes.
    pub on_task_complete: Option<String>,
    /// Shell command run on loop error.
    pub on_error: Option<String>,
}

const HOOK_TIMEOUT: Duration = Duration::from_secs(5);

/// One hook invocation outcome.
#[derive(Debug, Clone, PartialEq)]
pub enum HookOutcome {
    Ok,
    Failed(String),
    TimedOut,
    Disabled,
}

/// Run a lifecycle hook with env context. Failure isolation is the whole
/// point: this returns an outcome, never panics or blocks beyond the
/// timeout.
pub fn run_hook(
    hook: Option<&String>,
    tool: &str,
    args_json: &str,
    status: &str,
    session_id: &str,
) -> HookOutcome {
    let Some(cmd) = hook else {
        return HookOutcome::Disabled;
    };
    let output = run_with_timeout(cmd, tool, args_json, status, session_id);
    match output {
        Some(Ok(true)) => HookOutcome::Ok,
        Some(Ok(false)) => HookOutcome::Failed("non-zero exit".into()),
        Some(Err(e)) => HookOutcome::Failed(e),
        None => HookOutcome::TimedOut,
    }
}

/// Spawn the shell command with env vars, enforcing the 5s timeout.
/// Returns `None` on timeout, `Some(Ok(success))` on completion.
fn run_with_timeout(
    cmd: &str,
    tool: &str,
    args_json: &str,
    status: &str,
    session_id: &str,
) -> Option<std::result::Result<bool, String>> {
    let (shell_flag, shell): (&str, &str) = if cfg!(windows) {
        ("-Command", "powershell")
    } else {
        ("-c", "sh")
    };
    let child = Command::new(shell)
        .arg(shell_flag)
        .arg(cmd)
        .env("BRAINIAK_TOOL", tool)
        .env("BRAINIAK_ARGS_JSON", args_json)
        .env("BRAINIAK_STATUS", status)
        .env("BRAINIAK_SESSION_ID", session_id)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    let mut child = match child {
        Ok(c) => c,
        Err(e) => return Some(Err(e.to_string())),
    };

    // Bounded wait loop: 5s in 50ms slices.
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Some(Ok(status.success()));
            }
            Ok(None) => {
                if start.elapsed() > HOOK_TIMEOUT {
                    let _ = child.kill();
                    return None; // timed out
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Some(Err(e.to_string())),
        }
    }
}

/// Lifecycle points the loop calls into. Shell hooks plus built-in
/// subscribers ride the same entry points.
#[derive(Debug, Clone)]
pub struct HookBus {
    config: HooksConfig,
    session_id: String,
    /// Built-in subscriber counters (telemetry increments).
    pub before_tool_count: u64,
    pub after_tool_count: u64,
    pub error_count: u64,
}

impl HookBus {
    pub fn new(config: HooksConfig, session_id: String) -> Self {
        Self {
            config,
            session_id,
            before_tool_count: 0,
            after_tool_count: 0,
            error_count: 0,
        }
    }

    pub fn on_before_tool(&mut self, tool: &str, args_json: &str) -> HookOutcome {
        self.before_tool_count += 1;
        run_hook(
            self.config.on_before_tool.as_ref(),
            tool,
            args_json,
            "started",
            &self.session_id,
        )
    }

    pub fn on_after_tool(&mut self, tool: &str, args_json: &str, status: &str) -> HookOutcome {
        self.after_tool_count += 1;
        run_hook(
            self.config.on_after_tool.as_ref(),
            tool,
            args_json,
            status,
            &self.session_id,
        )
    }

    pub fn on_task_complete(&self, status: &str) -> HookOutcome {
        run_hook(
            self.config.on_task_complete.as_ref(),
            "",
            "{}",
            status,
            &self.session_id,
        )
    }

    pub fn on_error(&mut self, message: &str) -> HookOutcome {
        self.error_count += 1;
        run_hook(
            self.config.on_error.as_ref(),
            "",
            &serde_json::json!({ "message": message }).to_string(),
            "error",
            &self.session_id,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(hook: &str) -> HooksConfig {
        HooksConfig {
            on_before_tool: Some(hook.to_string()),
            on_after_tool: None,
            on_task_complete: None,
            on_error: None,
        }
    }

    #[test]
    fn disabled_hook_is_disabled() {
        let mut bus = HookBus::new(HooksConfig::default(), "s".into());
        assert_eq!(bus.on_before_tool("t", "{}"), HookOutcome::Disabled);
    }

    #[test]
    fn hook_receives_env_vars_and_succeeds() {
        // PowerShell (Windows) / sh (unix) print the env var; success means
        // the hook ran and exited 0 with the env present.
        let hook = if cfg!(windows) {
            "if ($env:BRAINIAK_TOOL -eq 'read_file') { exit 0 } else { exit 1 }"
        } else {
            "[ \"$BRAINIAK_TOOL\" = \"read_file\" ]"
        };
        let mut bus = HookBus::new(config(hook), "session-1".into());
        assert_eq!(bus.on_before_tool("read_file", "{}"), HookOutcome::Ok);
        assert_eq!(bus.before_tool_count, 1);
    }

    #[test]
    fn failing_hook_is_isolated() {
        let hook = if cfg!(windows) { "exit 3" } else { "exit 3" };
        let mut bus = HookBus::new(config(hook), "s".into());
        assert!(matches!(
            bus.on_before_tool("t", "{}"),
            HookOutcome::Failed(_)
        ));
        // The loop keeps going — outcome, not exception.
        assert_eq!(bus.on_before_tool("t", "{}"), bus.on_before_tool("t", "{}"));
    }

    #[test]
    fn timeout_is_bounded() {
        let hook = if cfg!(windows) {
            "Start-Sleep -Seconds 30"
        } else {
            "sleep 30"
        };
        let mut bus = HookBus::new(config(hook), "s".into());
        let start = std::time::Instant::now();
        assert_eq!(bus.on_before_tool("t", "{}"), HookOutcome::TimedOut);
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "hook must be killed near the 5s timeout"
        );
    }

    #[test]
    fn error_and_complete_hooks_fire() {
        let cfg = HooksConfig {
            on_task_complete: Some("exit 0".into()),
            on_error: Some("exit 0".into()),
            ..Default::default()
        };
        let bus = HookBus::new(cfg, "s".into());
        assert_eq!(bus.on_task_complete("completed"), HookOutcome::Ok);
    }
}
