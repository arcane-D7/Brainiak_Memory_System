//! Opt-in crash reporting to the Brainiak backend.
//!
//! Design goals:
//! * **Off by default** — nothing is collected or sent until the user opts in
//!   (`brainiak telemetry config --enabled true` or the init prompt).
//! * **Own backend, no hardcoded URL** — the ingestion endpoint is injected at
//!   startup (config / `BRAINIAK_CRASH_ENDPOINT` env var). Without an endpoint
//!   configured, reports are silently dropped.
//! * **Minimal payload** — OS name/version, CPU model, core/RAM counts,
//!   Brainiak version, and the error itself. Never file contents, memory text,
//!   API keys, or workspace data.
//!
//! The payload is a plain JSON body (not vendor-specific), so the backend can
//! forward to Sentry/GlitchTip or store directly — the client stays agnostic.

use serde_json::{Value, json};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static CRASH_REPORTING_ENABLED: AtomicBool = AtomicBool::new(false);
static ENDPOINT: OnceLock<String> = OnceLock::new();

/// Enable or disable crash reporting at runtime.
pub fn set_crash_reporting_enabled(enabled: bool) {
    CRASH_REPORTING_ENABLED.store(enabled, Ordering::SeqCst);
}

pub fn is_crash_reporting_enabled() -> bool {
    CRASH_REPORTING_ENABLED.load(Ordering::SeqCst)
}

/// Configure the ingestion endpoint of the Brainiak backend.
/// No default is embedded — calls with an empty string are ignored so the
/// configured value is never accidentally cleared.
pub fn set_crash_reporting_endpoint(endpoint: &str) {
    let endpoint = endpoint.trim().trim_end_matches('/').to_string();
    if endpoint.is_empty() {
        return;
    }
    let _ = ENDPOINT.set(endpoint);
}

/// Resolve the active endpoint: env var wins, then the runtime-injected value.
fn resolved_endpoint() -> Option<String> {
    if !is_crash_reporting_enabled() {
        return None;
    }
    if let Ok(env_url) = std::env::var("BRAINIAK_CRASH_ENDPOINT") {
        let url = env_url.trim().trim_end_matches('/').to_string();
        if !url.is_empty() {
            return Some(url);
        }
    }
    let endpoint = ENDPOINT.get()?.trim().to_string();
    if endpoint.is_empty() {
        None
    } else {
        Some(endpoint)
    }
}

/// Static hardware/OS context — captured once per process.
/// Contains only hardware identifiers the OS exposes publicly:
/// OS name/version/arch, CPU brand, core count, total RAM. No serials, no MACs.
pub fn hardware_context() -> Value {
    static CACHE: OnceLock<Value> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut value = json!({
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "brainiak_version": env!("CARGO_PKG_VERSION"),
            });
            #[cfg(feature = "sysinfo-hw")]
            {
                use sysinfo::System;
                let mut sys = System::new();
                sys.refresh_cpu_all();
                sys.refresh_memory();
                let os_name = System::name().unwrap_or_default();
                let os_version = System::os_version().unwrap_or_default();
                let cpus = sys.cpus();
                let cpu_brand = cpus
                    .first()
                    .map(|c| c.brand().trim().to_string())
                    .unwrap_or_default();
                value["os_name"] = json!(os_name);
                value["os_version"] = json!(os_version);
                value["cpu_model"] = json!(cpu_brand);
                value["cpu_cores"] = json!(cpus.len());
                value["total_ram_gb"] = json!(sys.total_memory() / (1024 * 1024 * 1024));
            }
            value
        })
        .clone()
}

/// Build the JSON report body. Kept separate from transport so tests can
/// assert on the payload without network access.
fn build_report(kind: &str, detail: &str) -> Value {
    let hw = hardware_context();
    json!({
        "event_id": uuid::Uuid::new_v4(),
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "kind": kind,
        "detail": detail,
        "client": {
            "brainiak_version": hw["brainiak_version"],
            "os": {
                "family": hw["os"],
                "name": hw["os_name"],
                "version": hw["os_version"],
            },
            "hardware": {
                "arch": hw["arch"],
                "cpu_model": hw["cpu_model"],
                "cpu_cores": hw["cpu_cores"],
                "total_ram_gb": hw["total_ram_gb"],
            },
        },
    })
}

/// Report an error to the configured Brainiak backend endpoint.
/// Fire-and-forget: never panics, never returns errors to the caller —
/// crash reporting must not turn a crash into another crash.
pub fn report_error(kind: &str, detail: &str) {
    let Some(url) = resolved_endpoint() else {
        return;
    };
    let body = build_report(kind, detail);
    // Background thread with a short timeout; failure is logged and dropped.
    std::thread::spawn(move || {
        let result = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .build()
            .and_then(|client| {
                client
                    .post(&url)
                    .json(&body)
                    .send()
                    .and_then(|resp| resp.error_for_status())
            });
        if let Err(e) = result {
            tracing::debug!(error = %e, "crash report delivery failed (ignored)");
        }
    });
}

/// Install a panic hook that forwards panics to the crash reporter while
/// preserving the default console behaviour (message + location).
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let detail = match info.payload().downcast_ref::<&str>() {
            Some(s) => (*s).to_string(),
            None => match info.payload().downcast_ref::<String>() {
                Some(s) => s.clone(),
                None => "unknown panic payload".to_string(),
            },
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        report_error("panic", &format!("{detail} ({location})"));
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default_drops_reports() {
        // Fresh static state: no opt-in, no endpoint — report must be a no-op
        // (does not panic, does not send).
        report_error("panic", "should be dropped");
    }

    #[test]
    fn report_payload_is_minimal_and_structured() {
        let body = build_report("panic", "test crash");
        assert!(body["kind"].as_str().is_some());
        assert!(body["detail"].as_str().is_some());
        assert!(body["client"]["brainiak_version"].is_string());
        assert!(body["client"]["os"]["family"].is_string());
        assert!(body["client"]["hardware"]["arch"].is_string());
        // Privacy: no raw memory/workspace fields ever included.
        let serialized = body.to_string();
        assert!(!serialized.contains("workspace"));
        assert!(!serialized.contains("api_key"));
    }

    #[test]
    fn hardware_context_has_core_fields() {
        let hw = hardware_context();
        assert!(hw["os"].is_string());
        assert!(hw["arch"].is_string());
        assert!(hw["brainiak_version"].is_string());
    }
}
