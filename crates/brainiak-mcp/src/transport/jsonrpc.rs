//! JSON-RPC 2.0 message handling.

use std::sync::Arc;

use crate::{detect_workspace_from_cwd_explicit, handle_tool};
use anyhow::{Result, anyhow};

/// Write a JSON-RPC message to the given writer, appending a newline for framing.
pub fn write_jsonrpc_message(out: &mut impl std::io::Write, msg: &serde_json::Value) -> Result<()> {
    let bytes = serde_json::to_vec(msg)?;
    out.write_all(&bytes)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

/// Build a JSON-RPC 2.0 error response.
pub fn jsonrpc_error(id: Option<serde_json::Value>, code: i32, message: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

/// Dispatch a single JSON-RPC message and return a response (if any).
///
/// Notifications (requests without an `id`) return `Ok(None)`.
pub async fn handle_jsonrpc_message(
    msg: &serde_json::Value,
    base_dir: &str,
) -> Result<Option<serde_json::Value>> {
    let method = msg
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let id = msg.get("id").cloned();
    let params = msg.get("params");

    // Notifications (no "id") — process but do NOT reply.
    if id.is_none() {
        return Ok(None);
    }

    let result: serde_json::Value = match method {
        "initialize" => {
            serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "brainiak-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })
        }
        "ping" => serde_json::json!({}),
        "tools/list" => serde_json::json!({ "tools": crate::mcp_tools_manifest() }),
        "tools/call" => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing tool name in tools/call"))?;

            let arguments = params
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or(serde_json::json!({}));

            // ── Resolve workspace_id ─────────────────────────────────
            let proxy_cwd = arguments.get("_proxy_cwd").and_then(|v| v.as_str());
            let workspace_id = arguments
                .get("workspace_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| detect_workspace_from_cwd_explicit(base_dir, proxy_cwd))
                .unwrap_or_else(|| "default".to_string());

            // ── Resolve project_id ───────────────────────────────────
            let explicit_project_id = arguments
                .get("project_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let index = crate::cache::get_or_load_index(base_dir, &workspace_id)
                .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));

            // Inject default cross-platform file paths
            let mut augmented_args = arguments.clone();
            if let Some(obj) = augmented_args.as_object_mut() {
                let mem = std::path::Path::new(base_dir)
                    .join("workspaces")
                    .join(&workspace_id)
                    .join("memory.json")
                    .to_string_lossy()
                    .into_owned();
                let global_mem = std::path::Path::new(base_dir)
                    .join("global")
                    .join("memory.json")
                    .to_string_lossy()
                    .into_owned();
                let audit = std::path::Path::new(base_dir)
                    .join("audit")
                    .join("audit.log")
                    .to_string_lossy()
                    .into_owned();
                obj.entry("memory_path")
                    .or_insert_with(|| serde_json::Value::String(mem));
                obj.entry("global_memory_path")
                    .or_insert_with(|| serde_json::Value::String(global_mem));
                obj.entry("audit_path")
                    .or_insert_with(|| serde_json::Value::String(audit));
                let db = std::path::Path::new(base_dir)
                    .join("auth.db")
                    .to_string_lossy()
                    .into_owned();
                obj.entry("db_path")
                    .or_insert_with(|| serde_json::Value::String(db));
            }

            let req = brainiak_core::ToolRequest {
                workspace_id: workspace_id.clone(),
                project_id: explicit_project_id,
                tool: name.to_string(),
                args: augmented_args,
                request_id: id
                    .as_ref()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "stdio".to_string()),
            };

            let resp = handle_tool(&req, index).await?;
            let text = serde_json::to_string_pretty(&resp.output)
                .unwrap_or_else(|_| resp.output.to_string());

            serde_json::json!({
                "content": [{ "type": "text", "text": text }],
                "isError": !resp.ok
            })
        }
        _ => return Ok(Some(jsonrpc_error(id, -32601, "Method not found"))),
    };

    Ok(Some(serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })))
}
