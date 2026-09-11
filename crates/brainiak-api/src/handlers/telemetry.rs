//! telemetry handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Telemetry (Sprint 26)
// ---------------------------------------------------------------------------

pub(crate) async fn telemetry_status(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let enabled = storage.get_telemetry_enabled()?;
    let count = storage.count_telemetry_events()?;
    Ok(Json(
        json!({ "enabled": enabled, "events_collected": count }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct TelemetryConfigBody {
    enabled: bool,
}

pub(crate) async fn telemetry_config(
    State(state): State<SharedState>,
    Json(body): Json<TelemetryConfigBody>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.set_telemetry_enabled(body.enabled)?;
    brainiak_telemetry::set_telemetry_enabled(body.enabled);
    Ok(Json(json!({ "enabled": body.enabled })))
}

pub(crate) async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

pub(crate) async fn api_version() -> Json<Value> {
    const RELEASE: &str = env!("BRAINIAK_RELEASE");
    const BUILD: &str = env!("BRAINIAK_BUILD");
    const BUILT_AT: &str = env!("BRAINIAK_BUILT_AT");
    let build_num: u64 = BUILD.parse().unwrap_or(0);
    Json(json!({
        "release":      RELEASE,
        "build":        build_num,
        "build_string": format!("{RELEASE}+dev.{BUILD}"),
        "built_at":     BUILT_AT,
    }))
}

/// Public endpoint — returns current auth mode, whether auth is enabled, and any warnings.
/// No auth required to check security state.
pub(crate) async fn auth_status(State(state): State<SharedState>) -> Json<Value> {
    let auth_enabled = !state.api_key.is_empty();
    let mode = std::env::var("BRAINIAK_MODE").unwrap_or_else(|_| "local".to_string());
    let mut warnings: Vec<String> = Vec::new();

    if !auth_enabled {
        warnings
            .push("No API key configured. Set BRAINIAK_MCP_TOKEN or pass --api-key.".to_string());
    }
    if mode == "online" && !auth_enabled {
        warnings.push("CRITICAL: running in online mode without authentication.".to_string());
    }

    Json(json!({
        "mode": mode,
        "auth_enabled": auth_enabled,
        "warnings": warnings,
    }))
}

// ---------------------------------------------------------------------------
