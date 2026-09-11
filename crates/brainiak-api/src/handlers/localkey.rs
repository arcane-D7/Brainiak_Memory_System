//! localkey handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Local-key bootstrap (no auth required — server only binds to 127.0.0.1
// so every caller is already a local process with equivalent access)
//
// SEC hardening: cross-origin browser requests are rejected unless the Origin
// is a loopback HTTP origin — this blocks DNS-rebinding pages and remote sites
// from silently reading the key. Same-origin/no-Origin (Tauri, curl) passes.
// ---------------------------------------------------------------------------

pub(crate) async fn local_key(
    State(state): State<SharedState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Value>, ApiError> {
    // Reject browser cross-origin calls: an Origin header that is present but
    // not a loopback HTTP(S) origin means a foreign site is attempting to read
    // the key (DNS rebinding / drive-by). Local dashboards either omit Origin
    // (Tauri/curl) or send http://localhost:*/http://127.0.0.1:*.
    if let Some(origin) = headers.get(axum::http::header::ORIGIN) {
        let origin = origin
            .to_str()
            .map_err(|_| ApiError(anyhow::anyhow!("invalid origin")))?;
        let loopback = origin.starts_with("http://localhost:")
            || origin.starts_with("http://127.0.0.1:")
            || origin.starts_with("https://localhost:")
            || origin.starts_with("https://127.0.0.1:");
        if !loopback {
            return Err(ApiError(anyhow::anyhow!(
                "cross-origin local-key access is not allowed"
            )));
        }
    }
    let key = state.api_key.clone();
    Ok(Json(json!({ "key": key })))
}

// ---------------------------------------------------------------------------
