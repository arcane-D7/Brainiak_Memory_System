//! Health check endpoint.

use axum::response::Json;
use serde_json::{Value, json};

/// `GET /health` — liveness probe.
///
/// Returns a simple JSON status indicating the gateway is running.
/// This endpoint is public (no auth required).
pub async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "brainiak-gateway",
        "version": env!("CARGO_PKG_VERSION")
    }))
}
