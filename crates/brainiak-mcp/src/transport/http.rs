//! HTTP server (JSON-RPC 2.0 over axum).

use crate::transport::{handle_jsonrpc_message, jsonrpc_error};
use anyhow::{Result, anyhow};

/// Start an HTTP MCP server on `port`.
///
/// Endpoints:
/// - `GET  /health` — liveness probe
/// - `GET  /tools`  — list available MCP tools (JSON)
/// - `POST /mcp/rpc` — JSON-RPC 2.0 dispatch (same protocol as stdio)
pub async fn serve_http(port: u16, api_key: Option<String>, base_dir: String) -> Result<()> {
    use axum::{
        Router,
        body::Bytes,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::Json,
        routing::{get, post},
    };
    use std::sync::Arc;

    #[derive(Clone)]
    struct AppState {
        api_key: Option<String>,
        base_dir: String,
    }

    let state = Arc::new(AppState {
        api_key: api_key.clone(),
        base_dir: base_dir.clone(),
    });

    async fn health() -> Json<serde_json::Value> {
        Json(serde_json::json!({ "ok": true, "server": "brainiak-mcp" }))
    }

    async fn list_tools() -> Json<serde_json::Value> {
        Json(serde_json::json!({ "tools": crate::mcp_tools_manifest() }))
    }

    async fn rpc(
        State(state): State<Arc<AppState>>,
        headers: HeaderMap,
        body: Bytes,
    ) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
        if let Some(ref expected_key) = state.api_key {
            let bearer = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .unwrap_or_default();
            if bearer != expected_key {
                return Err((StatusCode::UNAUTHORIZED, "invalid API key".to_string()));
            }
        }

        let msg: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid JSON: {e}")))?;

        match handle_jsonrpc_message(&msg, &state.base_dir).await {
            Ok(Some(resp)) => Ok(Json(resp)),
            Ok(None) => Ok(Json(serde_json::json!({}))),
            Err(e) => {
                let id = msg.get("id").cloned();
                Ok(Json(jsonrpc_error(id, -32603, &e.to_string())))
            }
        }
    }

    let router = Router::new()
        .route("/health", get(health))
        .route("/tools", get(list_tools))
        .route("/mcp/rpc", post(rpc))
        .with_state(state);

    let addr: std::net::SocketAddr = format!("0.0.0.0:{port}")
        .parse()
        .map_err(|e| anyhow!("invalid address: {e}"))?;

    eprintln!("brainiak-mcp: HTTP server listening on {addr}");
    if api_key.is_some() {
        eprintln!("brainiak-mcp: authentication enabled (Bearer token)");
    } else {
        eprintln!("brainiak-mcp: WARNING — no API key set; server is unauthenticated");
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router).await?;
    Ok(())
}
