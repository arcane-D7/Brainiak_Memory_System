//! Server-side plugin dispatch (S106-003).
//!
//! Routes tool calls through the WASM module registry (extism in-process)
//! with host functions per the frozen ABI v1. Native fallback remains as
//! an explicit, gated transition state (`BRAINIAK_NATIVE_TOOLS=1`).

use anyhow::{Result, anyhow};
use brainiak_plugins::{
    StorageHandle, WasmRuntime, discover_plugins, discovery::default_plugins_dir, is_plugin_enabled,
};
use serde_json::Value;
use std::path::Path;
use uuid::Uuid;

/// Dispatch mode for tool execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchMode {
    /// Execute via WASM module (default). Falls back to native if module
    /// is not installed or fails.
    ModuleFirst,
    /// Force native execution (transition state, gated by env var).
    NativeOnly,
}

impl DispatchMode {
    /// Resolve from environment. `BRAINIAK_NATIVE_TOOLS=1` forces native.
    pub fn from_env() -> Self {
        if std::env::var("BRAINIAK_NATIVE_TOOLS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            DispatchMode::NativeOnly
        } else {
            DispatchMode::ModuleFirst
        }
    }
}

/// Provenance-carrying dispatch result (S106-005).
///
/// `source` is `"module"` when a WASM plugin executed the tool and `"native"`
/// when the caller's native fallback did. `module` is `None` on the native
/// path, so a consumer can never mistake a fallback for module execution.
#[derive(Debug, Clone, PartialEq)]
pub struct DispatchOutcome {
    pub output: Value,
    pub module: Option<String>,
    pub source: &'static str,
}

impl DispatchOutcome {
    /// Outcome produced by a WASM module.
    pub fn from_module(output: Value, module: impl Into<String>) -> Self {
        Self {
            output,
            module: Some(module.into()),
            source: "module",
        }
    }

    /// Outcome produced by the native fallback.
    pub fn from_native(output: Value) -> Self {
        Self {
            output,
            module: None,
            source: "native",
        }
    }
}

/// Dispatch a tool call through the plugin registry.
///
/// Returns the parsed JSON response from the WASM module. Falls back to
/// `native_fallback` when mode is `ModuleFirst` and no plugin provides
/// the tool or execution fails.
pub fn dispatch_tool(
    db_path: &Path,
    base_dir: &Path,
    workspace_id: &str,
    tool_name: &str,
    args: Value,
    mode: DispatchMode,
    get_config: &dyn Fn(&str) -> Option<String>,
) -> Result<Value> {
    dispatch_tool_outcome(
        db_path,
        base_dir,
        workspace_id,
        tool_name,
        args,
        mode,
        get_config,
        None,
    )
    .map(|outcome| outcome.output)
}

/// Same routing as [`dispatch_tool`], but reports which path executed the
/// tool (S106-005).
///
/// `native_fallback`, when supplied, is executed for `NativeOnly` mode and for
/// every module failure (no plugin installed, execution error, invalid
/// response). The returned `source` is then `"native"` with `module = None`,
/// which is exactly what the proof harness must be able to see.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_tool_outcome(
    db_path: &Path,
    base_dir: &Path,
    workspace_id: &str,
    tool_name: &str,
    args: Value,
    mode: DispatchMode,
    get_config: &dyn Fn(&str) -> Option<String>,
    native_fallback: Option<&dyn Fn() -> Result<Value>>,
) -> Result<DispatchOutcome> {
    if mode == DispatchMode::NativeOnly {
        return match native_fallback {
            Some(fallback) => Ok(DispatchOutcome::from_native(fallback()?)),
            None => Err(anyhow!(
                "native-only mode: caller must handle fallback for '{tool_name}'"
            )),
        };
    }

    let dir = default_plugins_dir();
    let (plugins, _errors) = discover_plugins(&dir);

    // Find enabled plugin providing this tool (consent via the injected
    // config getter — the S89-003 consent gate must see real config).
    let plugin = plugins.iter().find(|p| {
        is_plugin_enabled(&get_config, &p.manifest.name)
            && p.manifest.tools.iter().any(|t| t.name == tool_name)
    });

    let Some(plugin) = plugin else {
        return match native_fallback {
            Some(fallback) => Ok(DispatchOutcome::from_native(fallback()?)),
            None => Err(anyhow!(
                "tool '{tool_name}' not available as a plugin — install its module or enable native fallback"
            )),
        };
    };

    // Parse raw manifest for storage/net scope declarations.
    let manifest_json: Value = plugin
        .wasm_path
        .parent()
        .map(|dir| dir.join("manifest.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    let request = serde_json::json!({
        "workspace_id": workspace_id,
        "request_id": format!("api-{}", Uuid::new_v4()),
        "granted": plugin.manifest.permissions.iter().map(|p| {
            serde_json::to_value(p).unwrap_or_default()
        }).collect::<Vec<_>>(),
        "storage_tables": manifest_json
            .get("storage")
            .and_then(|s| s.get("tables"))
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        "net_hosts": manifest_json
            .get("net")
            .and_then(|s| s.get("hosts"))
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        "root": base_dir.to_string_lossy(),
        "args": args,
    });

    let db_path = db_path.to_str().ok_or_else(|| anyhow!("invalid db path"))?;

    let module_result = (|| -> Result<Value> {
        let storage_handle = StorageHandle::from_path(db_path)?;
        let out = WasmRuntime::new()
            .call_tool_with_storage(
                plugin,
                tool_name,
                &request.to_string(),
                Some(storage_handle),
            )
            .map_err(|e| anyhow!("plugin tool '{tool_name}' failed: {e}"))?;
        serde_json::from_str(&out).map_err(|e| anyhow!("invalid plugin response: {e}"))
    })();

    match module_result {
        Ok(value) => Ok(DispatchOutcome::from_module(
            value,
            plugin.manifest.name.clone(),
        )),
        Err(module_err) => match native_fallback {
            Some(fallback) => match fallback() {
                Ok(value) => Ok(DispatchOutcome::from_native(value)),
                Err(fallback_err) => Err(fallback_err.context(format!(
                    "native fallback failed after module error: {module_err}"
                ))),
            },
            None => Err(module_err),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_mode_native_only_returns_error() {
        // Verify NativeOnly mode signals caller to handle fallback.
        let result = dispatch_tool(
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "ws",
            "search_workspace_memory",
            serde_json::json!({"query": "test"}),
            DispatchMode::NativeOnly,
            &|_k: &str| None,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("native-only"));
    }

    #[test]
    fn dispatch_mode_module_first_falls_back_when_no_plugin() {
        // ModuleFirst with no installed plugin returns error (caller handles fallback).
        let result = dispatch_tool(
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "ws",
            "nonexistent_tool_xyz",
            serde_json::json!({}),
            DispatchMode::ModuleFirst,
            &|_k: &str| None,
        );
        assert!(result.is_err());
    }

    /// S106-005: when no plugin provides the tool and a native fallback is
    /// supplied, the outcome must say so: source = "native", module = None.
    /// No real WASM module is installed or invented here.
    #[test]
    fn outcome_reports_native_when_no_plugin_and_fallback_runs() {
        let fallback = || Ok(serde_json::json!({ "results": [{ "id": "e1" }] }));
        let outcome = dispatch_tool_outcome(
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "ws",
            "nonexistent_tool_xyz",
            serde_json::json!({}),
            DispatchMode::ModuleFirst,
            &|_k: &str| None,
            Some(&fallback),
        )
        .expect("fallback must be used when no plugin provides the tool");

        assert_eq!(outcome.source, "native");
        assert_eq!(outcome.module, None);
        assert_eq!(outcome.output["results"][0]["id"], "e1");
    }

    /// NativeOnly mode with a fallback resolves to the native outcome rather
    /// than an error, and still carries native provenance.
    #[test]
    fn outcome_reports_native_for_native_only_mode() {
        let fallback = || Ok(serde_json::json!({ "ok": true }));
        let outcome = dispatch_tool_outcome(
            std::path::Path::new("/nonexistent"),
            std::path::Path::new("/nonexistent"),
            "ws",
            "any_tool",
            serde_json::json!({}),
            DispatchMode::NativeOnly,
            &|_k: &str| None,
            Some(&fallback),
        )
        .expect("native-only mode must execute the supplied fallback");

        assert_eq!(outcome.source, "native");
        assert_eq!(outcome.module, None);
    }

    /// A module outcome is always labelled "module" and names the plugin, so
    /// the two paths can never be confused.
    #[test]
    fn outcome_from_module_names_the_module() {
        let outcome =
            DispatchOutcome::from_module(serde_json::json!({ "results": [] }), "core-search");
        assert_eq!(outcome.source, "module");
        assert_eq!(outcome.module.as_deref(), Some("core-search"));
    }
}
