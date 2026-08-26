//! Stdio transport — primary MCP server.
//!
//! `serve_stdio` reads JSON-RPC messages from stdin and writes responses to stdout.

use crate::transport::{handle_jsonrpc_message, jsonrpc_error, write_jsonrpc_message};
use anyhow::Result;

/// Default port for the shared MCP HTTP server that proxy instances connect to.
pub const MCP_HTTP_PORT: u16 = 7748;

/// Only one MCP server can own the lock file at `base_dir/mcp.lock`.
/// If another instance is already running, this one enters proxy mode.
pub fn serve_stdio(base_dir: &str) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    // ── Singleton lock ──────────────────────────────────────────────────
    let lock_path = std::path::Path::new(base_dir).join("mcp.lock");
    let my_pid = std::process::id();
    let lock_str = format!("{my_pid}\n");

    if let Ok(existing) = std::fs::read_to_string(&lock_path) {
        let existing_pid: u32 = existing.trim().parse().unwrap_or(0);
        if existing_pid != 0 {
            let primary_ready = pid_is_brainiak(existing_pid) && http_backend_ready();
            if primary_ready {
                eprintln!("brainiak-mcp: primary instance already running (PID {existing_pid}).");
                eprintln!(
                    "brainiak-mcp: entering proxy mode — forwarding to http://127.0.0.1:{MCP_HTTP_PORT}/mcp/rpc"
                );
                return crate::transport::serve_stdio_proxy(base_dir, existing_pid);
            }
            eprintln!(
                "brainiak-mcp: stale or mismatched lock found (PID {existing_pid} is not a ready Brainiak primary). Taking over."
            );
        }
    }

    // Write the lock file
    if let Ok(mut f) = std::fs::File::create(&lock_path) {
        let _ = f.write_all(lock_str.as_bytes());
    }

    // Clean up lock on exit
    let _guard = LockGuard { path: lock_path };

    // ── Start shared HTTP backend for proxy instances ───────────────────
    let base_owned = base_dir.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime for MCP HTTP");
        eprintln!("brainiak-mcp: starting shared HTTP backend on port {MCP_HTTP_PORT}");
        if let Err(e) = rt.block_on(crate::transport::http::serve_http(
            MCP_HTTP_PORT,
            None,
            base_owned,
        )) {
            eprintln!("brainiak-mcp: HTTP backend error: {e}");
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(300));

    // ── Stdio loop ──────────────────────────────────────────────────────
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut out = stdout.lock();

    eprintln!("brainiak-mcp: stdio server ready (base_dir={base_dir}, PID={my_pid})");
    eprintln!("brainiak-mcp: transport=newline-delimited JSON (MCP stdio spec)");

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            eprintln!("brainiak-mcp: stdin closed, shutting down");
            return Ok(());
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        eprintln!("brainiak-mcp: received {} bytes", trimmed.len());

        let msg: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("brainiak-mcp: JSON parse error: {e}");
                continue;
            }
        };

        eprintln!(
            "brainiak-mcp: dispatching method={:?}",
            msg.get("method").and_then(|v| v.as_str()).unwrap_or("?")
        );

        let rt = tokio::runtime::Runtime::new()?;
        match rt.block_on(handle_jsonrpc_message(&msg, base_dir)) {
            Ok(Some(resp)) => {
                eprintln!("brainiak-mcp: writing response");
                write_jsonrpc_message(&mut out, &resp)?;
                eprintln!("brainiak-mcp: response sent");
            }
            Ok(None) => {
                eprintln!("brainiak-mcp: notification, no reply");
            }
            Err(e) => {
                eprintln!("brainiak-mcp: handler error: {e}");
                let id = msg.get("id").cloned();
                let err_resp = jsonrpc_error(id, -32603, &e.to_string());
                write_jsonrpc_message(&mut out, &err_resp)?;
            }
        }
    }

    #[allow(unreachable_code)]
    Ok(())
}

/// Confirm the lock PID belongs to a Brainiak process, not merely a reused PID.
#[cfg(windows)]
fn pid_is_brainiak(pid: u32) -> bool {
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output();
    let Ok(output) = output else {
        return false;
    };
    let row = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    (row.contains("brainiak.exe") || row.contains("brainiak-mcp.exe"))
        && row.contains(&format!("\"{pid}\""))
}

#[cfg(not(windows))]
fn pid_is_brainiak(pid: u32) -> bool {
    pid_is_alive(pid)
}

/// Proxy only when the primary's shared HTTP backend is actually reachable.
fn http_backend_ready() -> bool {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_millis(500))
        .build()
        .ok()
        .and_then(|client| client.get(format!("http://127.0.0.1:{MCP_HTTP_PORT}/health")).send().ok())
        .is_some_and(|response| response.status().is_success())
}

/// RAII guard that removes the lock file on drop.
struct LockGuard {
    path: std::path::PathBuf,
}
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Check whether a process with the given PID is still alive.
#[cfg(windows)]
fn pid_is_alive(pid: u32) -> bool {
    unsafe extern "system" {
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn CloseHandle(hObject: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h != 0 {
            CloseHandle(h);
            true
        } else {
            false
        }
    }
}

#[cfg(not(windows))]
fn pid_is_alive(pid: u32) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}
