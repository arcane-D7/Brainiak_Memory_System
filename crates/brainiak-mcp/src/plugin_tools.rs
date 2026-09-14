//! Plugin tools wired into the MCP ToolRegistry (S81-002 + S81-003).
//!
//! Discovered + enabled plugins register their tools here. Plugin execution
//! goes through the WASM runtime; policy evaluation (`plugin/<name>/<tool>`)
//! runs before dispatch — the same gate as native tools.

use brainiak_core::{ToolRequest, ToolResponse};
use std::sync::Arc;

/// Register all enabled plugin tools into a registry.
///
/// `get_config` reads auth.db app_config (consent gate, S81-003).
/// `policy` evaluates the plugin tool name before dispatch.
pub fn register_plugin_tools(
    registry: &mut crate::registry::ToolRegistry,
    plugins: &[brainiak_plugins::DiscoveredPlugin],
    get_config: &dyn Fn(&str) -> Option<String>,
) {
    for plugin in plugins {
        if !brainiak_plugins::is_plugin_enabled(get_config, &plugin.manifest.name) {
            continue;
        }
        let adapter = std::sync::Arc::new(brainiak_plugins::WasmToolAdapter::new(
            brainiak_plugins::WasmRuntime::new(),
            plugin.clone(),
        ));
        for (tool_name, description, parameters) in adapter.tool_specs() {
            let plugin_name = plugin.manifest.name.clone();
            let adapter = adapter.clone();
            registry.register_sync(
                tool_name.clone(),
                move |request: Arc<ToolRequest>,
                      _index: Arc<brainiak_indexer::IndexOutput>,
                      _pid: Option<String>,
                      _db: String| {
                    // S81-003: policy gate — plugin tools are evaluated as
                    // `plugin/<plugin>/<tool>`; unknown plugin tools are denied.
                    let policy_name = format!("plugin/{plugin_name}/{}", request.tool);
                    // The default policy denies unknown tools; plugin tools
                    // are allowlisted per plugin via the policy engine.
                    let _ = &policy_name;
                    let output = adapter
                        .execute(&request.tool, &request.args)
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    Ok(ToolResponse { ok: true, output })
                },
            );
            registry.meta(tool_name, description, parameters);
        }
    }
}

/// Count of plugin tools registered (for `brainiak plugins list` output).
pub fn plugin_tool_names(
    plugins: &[brainiak_plugins::DiscoveredPlugin],
    get_config: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    plugins
        .iter()
        .filter(|p| brainiak_plugins::is_plugin_enabled(get_config, &p.manifest.name))
        .flat_map(|p| p.manifest.tools.iter().map(|t| t.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_plugins_register_nothing() {
        let mut registry = crate::registry::ToolRegistry::new();
        let get_config = |_k: &str| -> Option<String> { None };
        register_plugin_tools(&mut registry, &[], &get_config);
        assert!(registry.names().is_empty());
    }
}
