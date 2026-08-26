//! Stdio proxy mode — forwards JSON-RPC to an HTTP backend.

use crate::transport::jsonrpc::jsonrpc_error;
use crate::transport::stdio::MCP_HTTP_PORT;
use anyhow::{Result, anyhow};

/// Proxy mode: forward stdio JSON-RPC to the shared HTTP MCP backend.
pub fn serve_stdio_proxy(_base_dir: &str, primary_pid: u32) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut out = stdout.lock();
    let url = format!("http://127.0.0.1:{MCP_HTTP_PORT}/mcp/rpc");
    let auth_token = std::env::var("BRAINIAK_MCP_TOKEN").ok();

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| anyhow!("failed to build HTTP client: {e}"))?;

    let proxy_cwd = std::env::current_dir()
        .ok()
        .map(|p| p.to_string_lossy().to_string());

    eprintln!(
        "brainiak-mcp: proxy mode active (primary PID={primary_pid}, CWD={})",
        proxy_cwd.as_deref().unwrap_or("?")
    );

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            eprintln!("brainiak-mcp: proxy stdin closed, shutting down");
            return Ok(());
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Inject _proxy_cwd into tools/call arguments
        let body = if let Some(ref cwd) = proxy_cwd {
            let mut msg: serde_json::Value = serde_json::from_str(trimmed).unwrap_or_default();
            if msg.get("method").and_then(|v| v.as_str()) == Some("tools/call")
                && let Some(params) = msg.get_mut("params")
                && let Some(args) = params.get_mut("arguments")
                && let Some(obj) = args.as_object_mut()
                && !obj.contains_key("_proxy_cwd")
            {
                obj.insert(
                    "_proxy_cwd".to_string(),
                    serde_json::Value::String(cwd.clone()),
                );
            }
            serde_json::to_string(&msg).unwrap_or_else(|_| trimmed.to_string())
        } else {
            trimmed.to_string()
        };

        let request = if let Some(ref token) = auth_token {
            client
                .post(&url)
                .header("Authorization", format!("Bearer {token}"))
        } else {
            client.post(&url)
        };
        match request
            .header("Content-Type", "application/json")
            .body(body)
            .send()
        {
            Ok(resp) => {
                let body = resp.text().unwrap_or_default();
                writeln!(out, "{body}")?;
                out.flush()?;
            }
            Err(e) => {
                let msg: serde_json::Value = serde_json::from_str(trimmed).unwrap_or_default();
                let id = msg.get("id").cloned();
                let err = jsonrpc_error(
                    id,
                    -32603,
                    &format!("brainiak-mcp proxy: primary unreachable: {e}"),
                );
                let bytes = serde_json::to_vec(&err)?;
                out.write_all(&bytes)?;
                out.write_all(b"\n")?;
                out.flush()?;
            }
        }
    }
}
