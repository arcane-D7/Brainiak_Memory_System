# Sprint 50: Brainiak Terminal Shell — MCP-Native Terminal Tools

> **Date:** 2026-06-21
> **Sprint:** 50
> **Theme:** Build `brainiak-terminal` binary and replace MCP/gateway terminal tools with shell-based architecture
> **Duration:** 3 weeks
> **Dependencies:** Sprint 49 (Documentation, Polish & Final Hardening)
> **Status:** ✅ Complete — commit `d4cf51b`
> **Audit Reference:** Tool Audit Report — C-1, H-2, P-14, §10 Missing Tools

---

## 1. Executive Summary

The current terminal tools have fundamental limitations: the gateway `run_command` has no timeout, no allowlist, and blocks indefinitely; the MCP `run_task` is restricted to predefined task IDs and cannot run arbitrary commands; neither supports long-running processes (dev servers, watchers) or structured output search.

This sprint builds `brainiak-terminal` — a standalone Rust binary registered in the OS PATH that wraps the native shell (pwsh, bash, zsh) and adds: real-time mirror log files with timestamps and stdout/stderr separation, background process management with PID tracking, structured output search (filter, lines, stream, since), and process lifecycle control (list, stop, attach).

The MCP layer replaces `run_task` and `list_allowed_tasks` with four new tools (`terminal_run`, `terminal_output`, `terminal_list`, `terminal_stop`) that are thin wrappers around the `brainiak-terminal` binary. The gateway replaces `run_command` with `terminal_run` delegation. The old `brainiak-sandbox` crate is deprecated but kept for backward compatibility.

---

## 2. Goals & Objectives

| #   | Goal                                                 | KPI                                       | Audit Gap Addressed |
| --- | ---------------------------------------------------- | ----------------------------------------- | ------------------- |
| G1  | Build `brainiak-terminal` binary                     | `brainiak-terminal --version` works       | New architecture    |
| G2  | Implement `run` subcommand with mirror logs          | Mirror log written in real-time           | C-1, P-14           |
| G3  | Implement `output` subcommand with structured search | Filter by text, stream, lines, since      | §10                 |
| G4  | Implement `list` and `stop` subcommands              | Background processes manageable           | §10                 |
| G5  | Implement `shell` interactive mode                   | Interactive shell with built-in commands  | New feature         |
| G6  | Register 4 MCP tools replacing `run_task`            | LLM can run arbitrary commands via MCP    | C-1, H-2            |
| G7  | Replace gateway `run_command` with `terminal_run`    | Gateway delegates to brainiak-terminal    | C-1, H-2            |
| G8  | Install script and PATH registration                 | `brainiak-terminal` in PATH after install | Deployment          |
| G9  | Mark BYOK Bridge as blocked                          | BYOK Bridge README has warning            | Safety              |

---

## 3. Tickets

### UX-5001: Create `brainiak-terminal` Crate Skeleton

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-terminal/Cargo.toml` (new)
- `crates/brainiak-terminal/src/main.rs` (new)
- `crates/brainiak-terminal/src/cli.rs` (new)
- `crates/brainiak-terminal/src/native.rs` (new)
- `Cargo.toml` (add to workspace members)

**Description:**

Create the crate skeleton with CLI structure using clap:

```toml
# crates/brainiak-terminal/Cargo.toml
[package]
name = "brainiak-terminal"
version = "0.1.0"
edition = "2024"
license = "Apache-2.0"

[[bin]]
name = "brainiak-terminal"
path = "src/main.rs"

[dependencies]
clap = { workspace = true, features = ["derive"] }
serde = { workspace = true }
serde_json = { workspace = true }
tokio = { workspace = true }
chrono = { workspace = true }
uuid = { workspace = true }
anyhow = { workspace = true }
regex = { workspace = true }
```

CLI structure:

```rust
// crates/brainiak-terminal/src/cli.rs
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "brainiak-terminal", version, about = "Brainiak Terminal Shell")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Run a command in the native shell with mirror logging
    Run {
        /// The shell command to execute
        command: String,
        /// Working directory
        #[arg(long)]
        cwd: Option<String>,
        /// Run in background (return immediately with terminal id)
        #[arg(long)]
        background: bool,
        /// Terminal session id (auto-generated if omitted)
        #[arg(long)]
        id: Option<String>,
        /// Timeout in seconds (foreground only, default: 120)
        #[arg(long, default_value = "120")]
        timeout: u64,
        /// Output format: json or text
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Read output from a terminal's mirror log
    Output {
        /// Terminal session id
        id: String,
        /// Maximum number of lines to return (default: 100)
        #[arg(long, default_value = "100")]
        lines: usize,
        /// Filter lines containing this text
        #[arg(long)]
        filter: Option<String>,
        /// Filter by stream: stdout, stderr, or all
        #[arg(long, default_value = "all")]
        stream: String,
        /// Only lines since this ISO timestamp
        #[arg(long)]
        since: Option<String>,
        /// Output format: json or text
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// List all terminal sessions
    List {
        /// Show only running sessions
        #[arg(long)]
        running_only: bool,
        /// Output format: json or text
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Stop a running terminal session
    Stop {
        /// Terminal session id
        id: String,
        /// Signal: SIGTERM or SIGKILL (default: SIGTERM)
        #[arg(long, default_value = "SIGTERM")]
        signal: String,
        /// Output format: json or text
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Start interactive shell
    Shell {
        /// Working directory
        #[arg(long)]
        cwd: Option<String>,
    },
}
```

Native shell detection:

```rust
// crates/brainiak-terminal/src/native.rs

/// Detect the native shell for the current platform.
/// Priority: BRAINIAK_SHELL env > SHELL env (Unix) > platform default.
pub fn detect_shell() -> String {
    if let Ok(shell) = std::env::var("BRAINIAK_SHELL") {
        return shell;
    }
    #[cfg(unix)]
    {
        if let Ok(shell) = std::env::var("SHELL") {
            return shell;
        }
        "bash".to_string()
    }
    #[cfg(windows)]
    {
        // Check if pwsh is available, fall back to powershell, then cmd
        if which::which("pwsh").is_ok() {
            "pwsh".to_string()
        } else if which::which("powershell").is_ok() {
            "powershell".to_string()
        } else {
            "cmd".to_string()
        }
    }
}

/// Build the shell invocation arguments for a command.
pub fn build_shell_args(shell: &str, command: &str) -> Vec<String> {
    if shell.contains("pwsh") || shell.contains("powershell") {
        vec!["-NoProfile".into(), "-Command".into(), command.into()]
    } else if shell.contains("cmd") {
        vec!["/C".into(), command.into()]
    } else {
        // bash, zsh, sh
        vec!["-c".into(), command.into()]
    }
}
```

**Acceptance Criteria:**

- `brainiak-terminal --version` prints version
- `brainiak-terminal --help` shows all subcommands
- `brainiak-terminal run "echo hello"` executes and prints output
- Native shell detection works on Windows (pwsh) and Unix (bash/zsh)
- Crate is in workspace members
- `cargo check -p brainiak-terminal` passes

---

### UX-5002: Implement `run` Subcommand with Mirror Logs

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-terminal/src/runner.rs` (new)
- `crates/brainiak-terminal/src/log.rs` (new)

**Description:**

Implement the `run` subcommand that spawns the native shell, captures stdout/stderr in real-time, and writes a mirror log file:

```rust
// crates/brainiak-terminal/src/log.rs

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use chrono::Utc;

pub struct MirrorLog {
    file: File,
    path: PathBuf,
    line_count: u64,
}

impl MirrorLog {
    pub fn create(id: &str) -> anyhow::Result<Self> {
        let dir = mirror_dir();
        std::fs::create_dir_all(&dir)?;

        let path = dir.join(format!("{id}.log"));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;

        Ok(Self { file, path, line_count: 0 })
    }

    /// Write a line with timestamp and stream tag.
    /// Format: [2026-06-21T10:30:00.123Z] STDOUT | content
    pub fn write_line(&mut self, stream: &str, content: &str) -> anyhow::Result<()> {
        let ts = Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ");
        writeln!(self.file, "[{ts}] {stream} | {content}")?;
        self.file.flush()?;
        self.line_count += 1;
        Ok(())
    }

    /// Write an exit marker.
    pub fn write_exit(&mut self, exit_code: i32) -> anyhow::Result<()> {
        let ts = Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ");
        writeln!(self.file, "[{ts}] EXIT   | {exit_code}")?;
        self.file.flush()?;
        Ok(())
    }

    pub fn path(&self) -> &PathBuf { &self.path }
    pub fn line_count(&self) -> u64 { self.line_count }
}

fn mirror_dir() -> PathBuf {
    std::env::temp_dir().join("brainiak-terminals")
}
```

```rust
// crates/brainiak-terminal/src/runner.rs

use std::process::{Command, Stdio};
use std::thread;
use std::sync::mpsc;
use std::time::Duration;
use crate::log::MirrorLog;
use crate::native;

pub struct RunResult {
    pub id: String,
    pub pid: u32,
    pub exit_code: Option<i32>,
    pub completed: bool,
    pub log_file: String,
    pub line_count: u64,
    pub output: String,
}

pub fn run(
    command: &str,
    cwd: Option<&str>,
    background: bool,
    id: Option<String>,
    timeout_secs: u64,
) -> anyhow::Result<RunResult> {
    let id = id.unwrap_or_else(|| format!("term-{}", uuid::Uuid::new_v4().simple()));
    let shell = native::detect_shell();
    let shell_args = native::build_shell_args(&shell, command);

    let mut log = MirrorLog::create(&id)?;

    let working_dir = cwd
        .map(|s| s.to_string())
        .unwrap_or_else(|| std::env::current_dir()?.to_string_lossy().to_string());

    // Spawn the native shell
    let mut child = Command::new(&shell)
        .args(&shell_args)
        .current_dir(&working_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let pid = child.id();

    // Save PID file
    let pid_path = std::env::temp_dir()
        .join("brainiak-terminals")
        .join(format!("{id}.pid"));
    std::fs::write(&pid_path, pid.to_string())?;

    // Clone stdout/stderr handles for the reader threads
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    // Reader threads: pipe to mirror log
    let log_path = log.path().clone();
    let (tx, rx) = mpsc::channel();

    // stdout reader
    let tx1 = tx.clone();
    let log_path1 = log_path.clone();
    thread::spawn(move || {
        use std::io::BufRead;
        let reader = std::io::BufReader::new(stdout);
        for line in reader.lines().flatten() {
            let mut log = MirrorLog::open(&log_path1);
            let _ = log.write_line("STDOUT", &line);
            let _ = tx1.send(line);
        }
    });

    // stderr reader
    let tx2 = tx.clone();
    let log_path2 = log_path.clone();
    thread::spawn(move || {
        use std::io::BufRead;
        let reader = std::io::BufReader::new(stderr);
        for line in reader.lines().flatten() {
            let mut log = MirrorLog::open(&log_path2);
            let _ = log.write_line("STDERR", &line);
            let _ = tx2.send(line);
        }
    });

    if background {
        // Return immediately — process keeps running
        return Ok(RunResult {
            id,
            pid,
            exit_code: None,
            completed: false,
            log_file: log_path.to_string_lossy().to_string(),
            line_count: 0,
            output: String::new(),
        });
    }

    // Foreground: wait with timeout
    let (wait_tx, wait_rx) = mpsc::channel();
    thread::spawn(move || {
        let status = child.wait();
        let _ = wait_tx.send(status);
    });

    match wait_rx.recv_timeout(Duration::from_secs(timeout_secs)) {
        Ok(Ok(status)) => {
            let exit_code = status.code().unwrap_or(-1);
            log.write_exit(exit_code)?;

            // Collect output from mirror log
            let content = std::fs::read_to_string(&log_path)?;
            let output = format_output(&content);

            // Cleanup PID file
            let _ = std::fs::remove_file(&pid_path);

            Ok(RunResult {
                id,
                pid,
                exit_code: Some(exit_code),
                completed: true,
                log_file: log_path.to_string_lossy().to_string(),
                line_count: log.line_count(),
                output,
            })
        }
        Ok(Err(e)) => Err(anyhow::anyhow!("process error: {e}")),
        Err(_) => {
            // Timeout — leave process running, mark as timed out
            log.write_line("SYSTEM", &format!("TIMEOUT after {timeout_secs}s"))?;
            Ok(RunResult {
                id,
                pid,
                exit_code: None,
                completed: false,
                log_file: log_path.to_string_lossy().to_string(),
                line_count: log.line_count(),
                output: format!("Command timed out after {timeout_secs}s. Use 'brainiak-terminal output {id}' to read accumulated output."),
            })
        }
    }
}

fn format_output(log_content: &str) -> String {
    // Strip the timestamp/stream prefix for plain output
    log_content
        .lines()
        .filter(|l| !l.contains("EXIT"))
        .map(|l| {
            // [2026-06-21T10:30:00.123Z] STDOUT | content → content
            if let Some(idx) = l.find(" | ") {
                &l[idx + 3..]
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
```

**Acceptance Criteria:**

- `brainiak-terminal run "echo hello"` prints "hello" and exits
- Mirror log file is created at `%TEMP%/brainiak-terminals/{id}.log`
- Mirror log has format: `[timestamp] STDOUT | content`
- `--background` returns immediately with id and log file path
- `--timeout 5` kills the wait after 5 seconds (process keeps running)
- `--format json` returns JSON with id, pid, exit_code, log_file, line_count
- `--cwd` sets the working directory
- stdout and stderr are written to the mirror log with correct stream tags
- New test: run a simple command and verify mirror log exists with correct content
- New test: background mode returns immediately
- New test: timeout returns partial output

---

### UX-5003: Implement `output` Subcommand with Structured Search

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-terminal/src/output.rs` (new)

**Description:**

Implement the `output` subcommand that reads the mirror log file and applies filters:

```rust
// crates/brainiak-terminal/src/output.rs

use serde::Serialize;

#[derive(Serialize)]
pub struct OutputResult {
    pub id: String,
    pub lines: Vec<String>,
    pub line_count: usize,
    pub completed: bool,
    pub exit_code: Option<i32>,
    pub log_file: String,
}

pub fn read_output(
    id: &str,
    lines: usize,
    filter: Option<&str>,
    stream: &str,
    since: Option<&str>,
) -> anyhow::Result<OutputResult> {
    let log_path = mirror_dir().join(format!("{id}.log"));

    if !log_path.exists() {
        return Err(anyhow::anyhow!("no mirror log found for terminal '{id}'"));
    }

    let content = std::fs::read_to_string(&log_path)?;
    let mut all_lines: Vec<&str> = content.lines().collect();

    // Filter by stream (STDOUT, STDERR, all)
    if stream != "all" {
        let stream_upper = stream.to_uppercase();
        all_lines = all_lines
            .into_iter()
            .filter(|l| l.contains(&format!(" {stream_upper} | ")))
            .collect();
    }

    // Filter by text (grep)
    if let Some(f) = filter {
        all_lines = all_lines
            .into_iter()
            .filter(|l| l.contains(f))
            .collect();
    }

    // Filter by timestamp (since)
    if let Some(s) = since {
        all_lines = all_lines
            .into_iter()
            .filter(|l| {
                // Extract timestamp from [2026-06-21T10:30:00.123Z]
                if let Some(end) = l.find(']') {
                    let ts = &l[1..end];
                    ts >= s
                } else {
                    false
                }
            })
            .collect();
    }

    // Take last N lines
    let start = all_lines.len().saturating_sub(lines);
    let selected: Vec<&str> = all_lines[start..].to_vec();

    // Detect completion (last line contains EXIT)
    let completed = content.lines().last().map(|l| l.contains("EXIT")).unwrap_or(false);
    let exit_code = if completed {
        content
            .lines()
            .last()
            .and_then(|l| l.split("EXIT").nth(1))
            .and_then(|s| s.trim().trim_start_matches('|').trim().parse::<i32>().ok())
    } else {
        None
    };

    Ok(OutputResult {
        id: id.to_string(),
        lines: selected.iter().map(|s| s.to_string()).collect(),
        line_count: selected.len(),
        completed,
        exit_code,
        log_file: log_path.to_string_lossy().to_string(),
    })
}

fn mirror_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("brainiak-terminals")
}
```

**Acceptance Criteria:**

- `brainiak-terminal output <id>` returns last 100 lines from mirror log
- `--lines 50` returns only last 50 lines
- `--filter "error"` returns only lines containing "error" (case-sensitive)
- `--stream stderr` returns only STDERR lines
- `--since "2026-06-21T10:30:00"` returns only lines after that timestamp
- `--format json` returns structured JSON with id, lines, line_count, completed, exit_code
- Completed processes are detected via EXIT marker in log
- Exit code is parsed from the EXIT marker line
- New test: write mirror log, read with various filters
- New test: filter by stream returns only matching lines
- New test: since filter returns only recent lines

---

### UX-5004: Implement `list` and `stop` Subcommands

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-terminal/src/manager.rs` (new)

**Description:**

Implement session listing and process stopping:

```rust
// crates/brainiak-terminal/src/manager.rs

use serde::Serialize;
use std::fs;

#[derive(Serialize)]
pub struct TerminalSession {
    pub id: String,
    pub pid: Option<u32>,
    pub status: String,      // "running" or "completed"
    pub line_count: usize,
    pub log_file: String,
    pub started_at: Option<String>,
    pub exit_code: Option<i32>,
}

pub fn list_sessions(running_only: bool) -> anyhow::Result<Vec<TerminalSession>> {
    let dir = mirror_dir();
    if !dir.exists() {
        return Ok(vec![]);
    }

    let mut sessions = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".log") {
            continue;
        }

        let id = name.trim_end_matches(".log").to_string();
        let content = fs::read_to_string(entry.path())?;
        let line_count = content.lines().count();
        let completed = content.lines().last().map(|l| l.contains("EXIT")).unwrap_or(false);

        let exit_code = if completed {
            content.lines().last()
                .and_then(|l| l.split("EXIT").nth(1))
                .and_then(|s| s.trim().trim_start_matches('|').trim().parse::<i32>().ok())
        } else {
            None
        };

        let started_at = content.lines().next()
            .and_then(|l| {
                let end = l.find(']')?;
                Some(l[1..end].to_string())
            });

        let status = if completed { "completed" } else { "running" };

        // Check if PID file exists and process is alive
        let pid_path = dir.join(format!("{id}.pid"));
        let pid = if pid_path.exists() {
            let pid_str = fs::read_to_string(&pid_path).ok()?;
            let pid: u32 = pid_str.trim().parse().ok()?;
            // Check if process is still alive
            if is_process_alive(pid) {
                Some(pid)
            } else {
                None
            }
        } else {
            None
        };

        if running_only && completed {
            continue;
        }

        sessions.push(TerminalSession {
            id,
            pid,
            status: status.to_string(),
            line_count,
            log_file: entry.path().to_string_lossy().to_string(),
            started_at,
            exit_code,
        });
    }

    // Sort by started_at descending (newest first)
    sessions.sort_by(|a, b| b.started_at.cmp(&a.started_at));

    Ok(sessions)
}

pub fn stop_session(id: &str, signal: &str) -> anyhow::Result<()> {
    let pid_path = mirror_dir().join(format!("{id}.pid"));
    if !pid_path.exists() {
        return Err(anyhow::anyhow!("no PID file found for terminal '{id}'"));
    }

    let pid_str = fs::read_to_string(&pid_path)?;
    let pid: u32 = pid_str.trim().parse()?;

    // Send signal
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        let sig = if signal == "SIGKILL" {
            libc::SIGKILL
        } else {
            libc::SIGTERM
        };
        unsafe { libc::kill(pid as i32, sig); }
    }
    #[cfg(windows)]
    {
        // On Windows, use taskkill
        std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()?;
    }

    // Write stop marker to log
    let log_path = mirror_dir().join(format!("{id}.log"));
    if log_path.exists() {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().append(true).open(&log_path)?;
        let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ");
        writeln!(file, "[{ts}] SYSTEM | STOPPED by brainiak-terminal")?;
    }

    // Remove PID file
    let _ = fs::remove_file(&pid_path);

    Ok(())
}

fn is_process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}")])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    }
}

fn mirror_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("brainiak-terminals")
}
```

**Acceptance Criteria:**

- `brainiak-terminal list` shows all sessions with id, status, line count
- `--running-only` filters out completed sessions
- `--format json` returns structured JSON array
- `brainiak-terminal stop <id>` sends SIGTERM to the process
- `--signal SIGKILL` forces kill
- PID file is removed after stop
- Stop marker is written to mirror log
- Dead processes (PID not alive) are detected and marked as completed
- New test: create session, list shows it as running
- New test: stop session, list shows it as completed
- New test: list with running_only filters completed

---

### UX-5005: Implement Interactive `shell` Mode

**Priority:** P1
**Type:** Feature
**Files:**

- `crates/brainiak-terminal/src/shell.rs` (new)

**Description:**

Implement an interactive shell that wraps the native shell and adds built-in commands:

```rust
// crates/brainiak-terminal/src/shell.rs

use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};

pub fn start_shell(cwd: Option<&str>) -> anyhow::Result<()> {
    let shell = crate::native::detect_shell();
    let working_dir = cwd.map(|s| s.to_string())
        .unwrap_or_else(|| std::env::current_dir()?.to_string_lossy().to_string());

    println!("Brainiak Terminal Shell (wrapping {shell})");
    println!("Type :help for built-in commands");
    println!();

    let stdin = io::stdin();
    let mut current_dir = working_dir.clone();

    loop {
        // Prompt
        print!("brainiak [{current_dir}]> ");
        io::stdout().flush()?;

        let mut line = String::new();
        if stdin.lock().read_line(&mut line)? == 0 {
            break; // EOF
        }
        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        // Built-in commands (start with :)
        if line.starts_with(':') {
            match handle_builtin(line, &current_dir) {
                BuiltinResult::Continue => continue,
                BuiltinResult::Exit => break,
            }
        }

        // Execute via native shell
        let output = Command::new(&shell)
            .args(crate::native::build_shell_args(&shell, line))
            .current_dir(&current_dir)
            .output();

        match output {
            Ok(o) => {
                io::stdout().write_all(&o.stdout)?;
                io::stderr().write_all(&o.stderr)?;
            }
            Err(e) => eprintln!("Error: {e}"),
        }
    }

    Ok(())
}

enum BuiltinResult {
    Continue,
    Exit,
}

fn handle_builtin(line: &str, cwd: &str) -> BuiltinResult {
    let parts: Vec<&str> = line.splitn(2, ' ').collect();
    let cmd = parts[0];

    match cmd {
        ":help" => {
            println!("Built-in commands:");
            println!("  :list              List terminal sessions");
            println!("  :output <id>       Read output from a session");
            println!("  :stop <id>         Stop a running session");
            println!("  :cd <dir>          Change directory");
            println!("  :exit              Exit shell");
            BuiltinResult::Continue
        }
        ":list" => {
            match crate::manager::list_sessions(false) {
                Ok(sessions) => {
                    for s in sessions {
                        println!("{:<20} {:<10} {} lines", s.id, s.status, s.line_count);
                    }
                }
                Err(e) => eprintln!("Error: {e}"),
            }
            BuiltinResult::Continue
        }
        ":output" => {
            if let Some(id) = parts.get(1) {
                match crate::output::read_output(id, 50, None, "all", None) {
                    Ok(result) => {
                        for line in &result.lines {
                            println!("{line}");
                        }
                    }
                    Err(e) => eprintln!("Error: {e}"),
                }
            }
            BuiltinResult::Continue
        }
        ":stop" => {
            if let Some(id) = parts.get(1) {
                match crate::manager::stop_session(id, "SIGTERM") {
                    Ok(()) => println!("Stopped {id}"),
                    Err(e) => eprintln!("Error: {e}"),
                }
            }
            BuiltinResult::Continue
        }
        ":exit" | ":quit" => BuiltinResult::Exit,
        _ => {
            eprintln!("Unknown command: {cmd}. Type :help for available commands.");
            BuiltinResult::Continue
        }
    }
}
```

**Acceptance Criteria:**

- `brainiak-terminal shell` starts interactive shell
- Shell prompt shows current directory
- Commands are executed via native shell
- `:list` shows terminal sessions
- `:output <id>` reads output from a session
- `:stop <id>` stops a running session
- `:help` shows available commands
- `:exit` exits the shell
- `--cwd` sets initial working directory

---

### UX-5006: Register MCP Terminal Tools (Replace `run_task`)

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-mcp/src/tools/terminal.rs` (new)
- `crates/brainiak-mcp/src/lib.rs` (register new tools, deprecate old ones)
- `crates/brainiak-mcp/src/tools/mod.rs` (add terminal module)

**Description:**

Create 4 MCP tools that are thin wrappers around the `brainiak-terminal` binary:

```rust
// crates/brainiak-mcp/src/tools/terminal.rs

use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use tokio::process::Command;

/// terminal_run — Run a command via brainiak-terminal with mirror logging.
pub async fn terminal_run_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let command = crate::get_str_param(request, "command")?;
    let cwd = request.args.get("cwd").and_then(|v| v.as_str());
    let background = request.args.get("background")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let timeout = request.args.get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(120);
    let id = request.args.get("id").and_then(|v| v.as_str());

    let mut cmd = Command::new("brainiak-terminal");
    cmd.arg("run")
       .arg(command)
       .arg("--format").arg("json")
       .arg("--timeout").arg(timeout.to_string());

    if let Some(cwd) = cwd {
        cmd.arg("--cwd").arg(cwd);
    }
    if background {
        cmd.arg("--background");
    }
    if let Some(id) = id {
        cmd.arg("--id").arg(id);
    }

    let output = cmd.output().await
        .map_err(|e| anyhow::anyhow!("failed to execute brainiak-terminal: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "brainiak-terminal failed",
                "stderr": stderr.to_string(),
            }),
        });
    }

    let result: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| anyhow::anyhow!("failed to parse brainiak-terminal output: {e}"))?;

    Ok(ToolResponse::ok(result))
}

/// terminal_output — Read output from a terminal's mirror log with filters.
pub async fn terminal_output_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let id = crate::get_str_param(request, "id")?;
    let lines = request.args.get("lines").and_then(|v| v.as_u64()).unwrap_or(100);
    let filter = request.args.get("filter").and_then(|v| v.as_str());
    let stream = request.args.get("stream").and_then(|v| v.as_str()).unwrap_or("all");
    let since = request.args.get("since").and_then(|v| v.as_str());

    let mut cmd = Command::new("brainiak-terminal");
    cmd.arg("output")
       .arg(&id)
       .arg("--lines").arg(lines.to_string())
       .arg("--stream").arg(stream)
       .arg("--format").arg("json");

    if let Some(f) = filter {
        cmd.arg("--filter").arg(f);
    }
    if let Some(s) = since {
        cmd.arg("--since").arg(s);
    }

    let output = cmd.output().await
        .map_err(|e| anyhow::anyhow!("failed to execute brainiak-terminal: {e}"))?;

    let result: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| serde_json::json!({
            "error": "failed to parse output",
            "raw": String::from_utf8_lossy(&output.stdout).to_string(),
        }));

    Ok(ToolResponse::ok(result))
}

/// terminal_list — List all terminal sessions.
pub async fn terminal_list_tool(_request: &ToolRequest) -> Result<ToolResponse> {
    let output = Command::new("brainiak-terminal")
        .args(["list", "--format", "json"])
        .output()
        .await
        .map_err(|e| anyhow::anyhow!("failed to execute brainiak-terminal: {e}"))?;

    let result: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| serde_json::json!({ "terminals": [] }));

    Ok(ToolResponse::ok(result))
}

/// terminal_stop — Stop a running terminal session.
pub async fn terminal_stop_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let id = crate::get_str_param(request, "id")?;
    let signal = request.args.get("signal").and_then(|v| v.as_str()).unwrap_or("SIGTERM");

    let output = Command::new("brainiak-terminal")
        .args(["stop", &id, "--signal", signal, "--format", "json"])
        .output()
        .await
        .map_err(|e| anyhow::anyhow!("failed to execute brainiak-terminal: {e}"))?;

    let result: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| serde_json::json!({ "id": id, "status": "stopped" }));

    Ok(ToolResponse::ok(result))
}
```

Register in `build_registry()`:

```rust
// In lib.rs build_registry()

// ── Terminal (replaces run_task) ────────────────────────────────────
registry.register(
    "terminal_run",
    |request: Arc<ToolRequest>, _index, _pid, _db| async move {
        crate::tools::terminal::terminal_run_tool(&request).await
    },
);

registry.register(
    "terminal_output",
    |request: Arc<ToolRequest>, _index, _pid, _db| async move {
        crate::tools::terminal::terminal_output_tool(&request).await
    },
);

registry.register(
    "terminal_list",
    |request: Arc<ToolRequest>, _index, _pid, _db| async move {
        crate::tools::terminal::terminal_list_tool(&request).await
    },
);

registry.register(
    "terminal_stop",
    |request: Arc<ToolRequest>, _index, _pid, _db| async move {
        crate::tools::terminal::terminal_stop_tool(&request).await
    },
);

// Meta entries
registry.meta(
    "terminal_run",
    "Run a shell command via brainiak-terminal with real-time mirror logging. Returns a terminal id for polling output. Set background=true for long-running processes (dev servers, watchers). The command runs in the native shell (pwsh, bash, zsh) with stdout/stderr captured to a mirror log file.",
    serde_json::json!({
        "type": "object",
        "properties": {
            "command": {"type": "string", "description": "The shell command to execute"},
            "cwd": {"type": "string", "description": "Working directory (default: current)"},
            "background": {"type": "boolean", "description": "Run in background, return immediately with terminal id"},
            "timeout": {"type": "integer", "description": "Timeout in seconds (foreground only, default: 120)"},
            "id": {"type": "string", "description": "Custom terminal session id (auto-generated if omitted)"}
        },
        "required": ["command"]
    }),
);

registry.meta(
    "terminal_output",
    "Read output from a terminal's mirror log file with structured search. Supports filtering by text (filter), stream type (stdout/stderr), line count, and timestamp. Much more efficient than reading raw terminal output.",
    serde_json::json!({
        "type": "object",
        "properties": {
            "id": {"type": "string", "description": "Terminal session id"},
            "lines": {"type": "integer", "description": "Max lines to return (default: 100)"},
            "filter": {"type": "string", "description": "Only return lines containing this text"},
            "stream": {"type": "string", "enum": ["stdout", "stderr", "all"], "description": "Filter by stream (default: all)"},
            "since": {"type": "string", "description": "Only lines since this ISO timestamp"}
        },
        "required": ["id"]
    }),
);

registry.meta(
    "terminal_list",
    "List all terminal sessions with their status (running/completed), line count, and log file paths.",
    serde_json::json!({
        "type": "object",
        "properties": {},
        "required": []
    }),
);

registry.meta(
    "terminal_stop",
    "Stop a running terminal session by sending a signal to its process.",
    serde_json::json!({
        "type": "object",
        "properties": {
            "id": {"type": "string", "description": "Terminal session id to stop"},
            "signal": {"type": "string", "enum": ["SIGTERM", "SIGKILL"], "description": "Signal to send (default: SIGTERM)"}
        },
        "required": ["id"]
    }),
);
```

Deprecate old tools — keep `run_task` and `list_allowed_tasks` registered but add deprecation note to their meta descriptions:

```rust
// Update existing meta entries
registry.meta(
    "run_task",
    "(deprecated, use terminal_run) Run a sandboxed task after policy evaluation. ...",
    ...
);
registry.meta(
    "list_allowed_tasks",
    "(deprecated, use terminal_list) Lists built-in and custom sandboxed tasks. ...",
    ...
);
```

**Acceptance Criteria:**

- 4 new MCP tools registered: `terminal_run`, `terminal_output`, `terminal_list`, `terminal_stop`
- `terminal_run` executes commands via `brainiak-terminal` binary
- `terminal_output` reads mirror logs with filters
- `terminal_list` lists all sessions
- `terminal_stop` stops running processes
- `run_task` and `list_allowed_tasks` are marked as deprecated in descriptions
- All 4 tools appear in `tools/list` manifest (public)
- New test: `terminal_run` with simple command returns output
- New test: `terminal_output` with filter returns filtered lines
- New test: `terminal_list` returns session list
- Existing tests pass

---

### UX-5007: Replace Gateway `run_command` with `terminal_run` Delegation

**Priority:** P1
**Type:** Refactor
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/production_registry.rs`

**Description:**

Replace the gateway's `exec_run_command` (which has no timeout, no allowlist, blocks indefinitely) with delegation to `brainiak-terminal`:

```rust
// In executor.rs — replace exec_run_command

fn exec_run_command(
    &self,
    call: &ToolCall,
    workspace_root: &std::path::Path,
) -> Result<String, ExecutionError> {
    if let serde_json::Value::Object(args) = &call.arguments
        && let Some(serde_json::Value::String(cmd)) = args.get("command")
    {
        // Delegate to brainiak-terminal
        let output = std::process::Command::new("brainiak-terminal")
            .args(["run", cmd, "--format", "json", "--cwd"])
            .arg(workspace_root)
            .arg("--timeout")
            .arg(self.policy.timeout_ms.to_string())
            .output()
            .map_err(|e| ExecutionError::ExecutionError(
                format!("failed to execute brainiak-terminal: {e}")
            ))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ExecutionError::ExecutionError(
                format!("brainiak-terminal error: {stderr}")
            ));
        }

        // Parse JSON result
        let result: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| ExecutionError::ExecutionError(
                format!("failed to parse brainiak-terminal output: {e}")
            ))?;

        let output_text = result.get("output")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let exit_code = result.get("exit_code")
            .and_then(|v| v.as_i64())
            .unwrap_or(-1);

        Ok(format!("{output_text}\nExit code: {exit_code}"))
    } else {
        Err(ExecutionError::ExecutionError(
            "run_command: missing 'command' argument".to_string(),
        ))
    }
}
```

Also update the tool definition in `production_registry.rs`:

```rust
registry.register(ToolDefinition {
    name: "run_command".to_string(),
    description: "Run a shell command via brainiak-terminal with timeout enforcement and mirror logging. Requires approval.".to_string(),
    parameters_schema: json!({
        "type": "object",
        "properties": {
            "command": {
                "type": "string",
                "description": "The shell command to execute"
            },
            "background": {
                "type": "boolean",
                "description": "Run in background (default: false)"
            }
        },
        "required": ["command"]
    }),
    category: ToolCategory::Command,
    requires_approval: true,
    destructive: true,
});
```

**Acceptance Criteria:**

- Gateway `run_command` delegates to `brainiak-terminal`
- Timeout is enforced (via `brainiak-terminal --timeout`)
- Mirror log is created for gateway commands
- `--background` parameter is supported
- Existing gateway tests pass (update if needed)
- New test: gateway run_command with timeout returns within timeout

---

### UX-5008: Install Script and PATH Registration

**Priority:** P1
**Type:** Build
**Files:**

- `scripts/install-terminal.ps1` (new)
- `scripts/install-terminal.sh` (new)

**Description:**

Create install scripts that build and register `brainiak-terminal` in the PATH:

```powershell
# scripts/install-terminal.ps1
#!/usr/bin/env pwsh
$ErrorActionPreference = "Stop"

Write-Host "Building brainiak-terminal..." -ForegroundColor Cyan
cargo build --release -p brainiak-terminal

$binPath = "$env:USERPROFILE\.brainiak\bin"
if (!(Test-Path $binPath)) {
    New-Item -ItemType Directory -Path $binPath -Force | Out-Null
}

$exePath = "target\release\brainiak-terminal.exe"
if (!(Test-Path $exePath)) {
    Write-Error "brainiak-terminal.exe not found. Run from repo root."
    exit 1
}

Copy-Item $exePath "$binPath\brainiak-terminal.exe" -Force

# Add to PATH if not already there
$userPath = [Environment]::GetEnvironmentVariable("PATH", "User")
if ($userPath -notlike "*$binPath*") {
    [Environment]::SetEnvironmentVariable("PATH", "$userPath;$binPath", "User")
    Write-Host "Added $binPath to user PATH" -ForegroundColor Green
} else {
    Write-Host "$binPath already in PATH" -ForegroundColor Yellow
}

Write-Host "brainiak-terminal installed to $binPath\brainiak-terminal.exe" -ForegroundColor Green
Write-Host "Verify: brainiak-terminal --version" -ForegroundColor Cyan
```

```bash
#!/usr/bin/env bash
# scripts/install-terminal.sh
set -euo pipefail

echo "Building brainiak-terminal..."
cargo build --release -p brainiak-terminal

BIN_DIR="$HOME/.brainiak/bin"
mkdir -p "$BIN_DIR"

cp target/release/brainiak-terminal "$BIN_DIR/brainiak-terminal"

# Add to PATH if not already there
case ":$PATH:" in
    *":$BIN_DIR:"*) echo "$BIN_DIR already in PATH" ;;
    *)
        SHELL_NAME=$(basename "$SHELL")
        if [[ "$SHELL_NAME" == "bash" ]]; then
            echo "export PATH=\"\$PATH:$BIN_DIR\"" >> ~/.bashrc
        elif [[ "$SHELL_NAME" == "zsh" ]]; then
            echo "export PATH=\"\$PATH:$BIN_DIR\"" >> ~/.zshrc
        fi
        echo "Added $BIN_DIR to PATH (restart shell or source rc file)"
        ;;
esac

echo "brainiak-terminal installed to $BIN_DIR/brainiak-terminal"
echo "Verify: brainiak-terminal --version"
```

**Acceptance Criteria:**

- `scripts/install-terminal.ps1` builds and installs on Windows
- `scripts/install-terminal.sh` builds and installs on Linux/macOS
- Binary is copied to `~/.brainiak/bin/`
- PATH is updated (user PATH on Windows, .bashrc/.zshrc on Unix)
- `brainiak-terminal --version` works after install
- Script can be re-run safely (idempotent)

---

### UX-5009: Mark BYOK Bridge as Blocked + Update Sprint README

**Priority:** P1
**Type:** Documentation
**Files:**

- `vscode-byok-bridge/README.md` (update)
- `sprint-planning/README.md` (update)

**Description:**

Add a prominent warning to the BYOK Bridge README:

```markdown
# ⚠️ BYOK Bridge — DO NOT USE

> **Status: BLOCKED — Not for production use**

This extension uses unstable VS Code proposed APIs that break the editor.
**Do not install or activate this extension.**

The terminal functionality has been moved to:

- **MCP tools**: `terminal_run`, `terminal_output`, `terminal_list`, `terminal_stop`
- **Binary**: `brainiak-terminal` (see `crates/brainiak-terminal/`)

## Why it's blocked

- Uses 5 proposed APIs (`chatProvider`, `languageModelSystem`, etc.)
- Breaks VS Code stability when activated
- Terminal tools are replaced by `brainiak-terminal` binary

## What to use instead

- Install: `pwsh -File scripts/install-terminal.ps1`
- MCP tools: `terminal_run`, `terminal_output`, `terminal_list`, `terminal_stop`
```

Update sprint planning README to include sprint 50:

```markdown
| 50 | [Brainiak Terminal Shell](./sprint-50/plan.md) | ⏳ Planned | Sprint 49 | 3 weeks |
```

Add section:

```markdown
## Sprint 50: Brainiak Terminal Shell (2026-06-21)

Builds `brainiak-terminal` — a standalone Rust binary that wraps the native OS shell
(pwsh, bash, zsh) with real-time mirror logging, background process management, and
structured output search. Replaces `run_task` and `run_command` with 4 new MCP tools.

| Tool              | Replaces                  | Description                       |
| ----------------- | ------------------------- | --------------------------------- |
| `terminal_run`    | `run_task`, `run_command` | Run command via brainiak-terminal |
| `terminal_output` | —                         | Read mirror log with filters      |
| `terminal_list`   | `list_allowed_tasks`      | List terminal sessions            |
| `terminal_stop`   | —                         | Stop running process              |
```

**Acceptance Criteria:**

- BYOK Bridge README has prominent "DO NOT USE" warning
- Sprint planning README includes sprint 50
- Sprint 50 section explains the terminal shell architecture

---

## 4. Architecture Diagram

```
┌──────────────────────────────────────────────────────────────┐
│  VS Code                                                     │
│  ┌──────────────┐    ┌──────────────────────────────────┐    │
│  │  Copilot     │    │  MCP Server (brainiak-mcp)       │    │
│  │  LLM         │───→│                                  │    │
│  │              │    │  terminal_run()  ──┐             │    │
│  │              │    │  terminal_output()│             │    │
│  │              │    │  terminal_list() │             │    │
│  │              │    │  terminal_stop() │             │    │
│  └──────────────┘    └──────────────────┼──────────────┘    │
│                                        │                     │
│                            spawn       ↓                     │
│                     ┌──────────────────────────────────┐    │
│                     │  brainiak-terminal (binary)      │    │
│                     │                                  │    │
│                     │  brainiak-terminal run "cmd"     │    │
│                     │    ├── detect native shell       │    │
│                     │    ├── spawn pwsh/bash/zsh       │    │
│                     │    ├── pipe stdout → mirror log  │    │
│                     │    ├── pipe stderr → mirror log  │    │
│                     │    ├── save PID                  │    │
│                     │    └── return JSON result        │    │
│                     │                                  │    │
│                     │  brainiak-terminal output <id>   │    │
│                     │    ├── read mirror log file      │    │
│                     │    ├── filter by text/stream     │    │
│                     │    └── return structured JSON    │    │
│                     │                                  │    │
│                     │  brainiak-terminal list          │    │
│                     │  brainiak-terminal stop <id>     │    │
│                     │  brainiak-terminal shell         │    │
│                     └──────────────────────────────────┘    │
│                                        │                     │
│                                        ↓                     │
│                     ┌──────────────────────────────────┐    │
│                     │  Native Shell (pwsh/bash/zsh)    │    │
│                     │  ┌────────────────────────────┐  │    │
│                     │  │  npm run dev                │  │    │
│                     │  │  cargo test                 │  │    │
│                     │  │  git status                 │  │    │
│                     │  └────────────────────────────┘  │    │
│                     └──────────────────────────────────┘    │
│                                                              │
│                     ┌──────────────────────────────────┐    │
│                     │  Mirror Log Files                │    │
│                     │  /tmp/brainiak-terminals/        │    │
│                     │  ├── term-abc.log                │    │
│                     │  ├── term-abc.pid                │    │
│                     │  └── term-def.log                │    │
│                     └──────────────────────────────────┘    │
└──────────────────────────────────────────────────────────────┘
```

---

## 5. Mirror Log Format

```
# /tmp/brainiak-terminals/term-abc.log

[2026-06-21T10:30:00.123Z] STDOUT | $ npm run dev
[2026-06-21T10:30:00.456Z] STDOUT |
[2026-06-21T10:30:01.123Z] STDOUT | > my-app@0.1.0 dev
[2026-06-21T10:30:01.124Z] STDOUT | > vite
[2026-06-21T10:30:01.567Z] STDOUT |   VITE v7.0.0  ready in 312 ms
[2026-06-21T10:30:01.568Z] STDOUT |   ➜  Local:   http://localhost:5173/
[2026-06-21T10:30:05.123Z] STDERR | [vite] page reload src/App.tsx
[2026-06-21T10:30:05.124Z] STDOUT | [vite] hmr update /src/App.tsx
[2026-06-21T10:35:00.000Z] EXIT   | 0
```

Each line: `[ISO timestamp] STREAM | content`

- STREAM: `STDOUT`, `STDERR`, `SYSTEM`, or `EXIT`
- EXIT line contains the exit code as the last field

---

## 6. Tool Comparison: Before vs After

| Aspect                | Before (run_task / run_command)   | After (terminal_run)                            |
| --------------------- | --------------------------------- | ----------------------------------------------- |
| **Command input**     | Task ID (`"test"`) or raw command | Raw command (`"npm run dev"`)                   |
| **Shell**             | Direct spawn (no shell)           | Native shell (pwsh/bash/zsh)                    |
| **Timeout**           | 60s (doesn't kill process)        | Configurable (default 120s)                     |
| **Background**        | ❌ Not supported                  | ✅ `--background` returns immediately           |
| **Mirror log**        | ❌ None                           | ✅ Real-time with timestamps                    |
| **Output search**     | ❌ None                           | ✅ `--filter`, `--stream`, `--since`, `--lines` |
| **Process list**      | ❌ None                           | ✅ `brainiak-terminal list`                     |
| **Process stop**      | ❌ None                           | ✅ `brainiak-terminal stop <id>`                |
| **Interactive shell** | ❌ None                           | ✅ `brainiak-terminal shell`                    |
| **Platform**          | Same                              | Windows, Linux, macOS                           |
| **MCP integration**   | Direct handler                    | Thin wrapper around binary                      |

---

## 7. Acceptance Criteria

```
brainiak-terminal binary builds and runs on Windows and Linux.
brainiak-terminal run executes commands via native shell.
Mirror log files are written in real-time with timestamps and stream tags.
brainiak-terminal output reads mirror logs with filter/lines/stream/since.
brainiak-terminal list shows all sessions with status.
brainiak-terminal stop kills processes by PID.
brainiak-terminal shell provides interactive mode with built-in commands.
4 MCP tools registered: terminal_run, terminal_output, terminal_list, terminal_stop.
Gateway run_command delegates to brainiak-terminal.
run_task and list_allowed_tasks marked as deprecated.
Install scripts work on Windows and Linux.
BYOK Bridge marked as blocked.
All 1000+ existing tests still pass.
Health check: 7/7 gates pass.
```

---

## 8. Definition of Done

- [ ] UX-5001: Crate skeleton with CLI structure
- [ ] UX-5002: `run` subcommand with mirror logs
- [ ] UX-5003: `output` subcommand with structured search
- [ ] UX-5004: `list` and `stop` subcommands
- [ ] UX-5005: Interactive `shell` mode
- [ ] UX-5006: 4 MCP tools registered (replacing run_task)
- [ ] UX-5007: Gateway run_command delegates to brainiak-terminal
- [ ] UX-5008: Install scripts for Windows and Linux
- [ ] UX-5009: BYOK Bridge blocked, sprint README updated
- [ ] All tests pass
- [ ] Health check: 7/7 gates pass
- [ ] `brainiak-terminal --version` works after install
