//! WASM runtime via extism (S81-002).
//!
//! Each plugin is an extism module. Tool entry functions are named
//! `tool_<name>`: they receive the ToolRequest args as JSON and return the
//! ToolResponse output as JSON. `WasmToolAdapter` bridges this into the
//! ToolRegistry shape — harness loop and MCP transport call plugin tools
//! exactly like native ones.
//!
//! Isolation: memory cap 64 MiB, execution timeout 30s, host functions
//! (fs/net/exec) granted only per manifest permissions (S81-003 wiring
//! point: `allowed_host_functions`).

use crate::discovery::DiscoveredPlugin;
use crate::manifest::PluginPermission;
use anyhow::Result;
use std::collections::HashSet;
use std::time::Duration;

/// WASM runtime errors.
#[derive(Debug, thiserror::Error)]
pub enum WasmRuntimeError {
    #[error("plugin load failed: {0}")]
    Load(String),
    #[error("plugin call failed: {0}")]
    Call(String),
    #[error("plugin timed out after {0:?}")]
    Timeout(Duration),
    #[error("plugin response invalid: {0}")]
    InvalidResponse(String),
}

/// The WASM runtime: loads plugins, executes tool entry functions.
pub struct WasmRuntime {
    /// Max WASM linear memory pages (extism takes u32 pages).
    memory_pages: u32,
    timeout: Duration,
}

impl WasmRuntime {
    pub fn new() -> Self {
        Self {
            memory_pages: 1024, // 1024 × 64 KiB = 64 MiB
            timeout: Duration::from_secs(30),
        }
    }

    pub fn with_limits(mut self, memory_pages: u32, timeout: Duration) -> Self {
        self.memory_pages = memory_pages;
        self.timeout = timeout;
        self
    }

    /// Host functions granted to a plugin from its manifest permissions.
    pub fn allowed_host_functions(permissions: &HashSet<PluginPermission>) -> Vec<&'static str> {
        let mut out = Vec::new();
        if permissions.contains(&PluginPermission::FsRead) {
            out.push("host_fs_read");
        }
        if permissions.contains(&PluginPermission::FsWrite) {
            out.push("host_fs_write");
        }
        if permissions.contains(&PluginPermission::Net) {
            out.push("host_http_fetch");
        }
        if permissions.contains(&PluginPermission::Exec) {
            out.push("host_exec");
        }
        if permissions.contains(&PluginPermission::Storage) {
            out.push("host_storage_query");
        }
        out
    }

    /// Validate an exec argv against the host policy allowlist (S83-004).
    ///
    /// This runs INSIDE the host function boundary: even a compromised wasm
    /// module cannot escape because the check happens after the guest hands
    /// off control. Allowed: `git` (read-only subcommands), plus workspace
    /// policy allowlist entries. Everything else is denied.
    pub fn exec_allowed(argv: &[&str], allowlist: &[String]) -> bool {
        let Some(cmd) = argv.first() else {
            return false;
        };
        if *cmd == "git" {
            let sub = argv.get(1).copied().unwrap_or("");
            return matches!(sub, "status" | "log" | "branch" | "diff" | "show");
        }
        allowlist.iter().any(|a| a == cmd)
    }

    /// Execute a tool entry function in the plugin's WASM module.
    ///
    /// Plugin crash/timeout → Err (the caller converts to a ToolResponse
    /// error; the host loop continues).
    pub fn call_tool(
        &self,
        plugin: &DiscoveredPlugin,
        tool_name: &str,
        args_json: &str,
    ) -> Result<String, WasmRuntimeError> {
        let wasm_bytes =
            std::fs::read(&plugin.wasm_path).map_err(|e| WasmRuntimeError::Load(e.to_string()))?;

        let manifest = extism::Manifest::new([extism::Wasm::data(wasm_bytes)])
            .with_timeout(self.timeout)
            .with_memory_max(self.memory_pages);

        let mut plug = extism::Plugin::new(&manifest, [], true)
            .map_err(|e| WasmRuntimeError::Load(e.to_string()))?;

        let entry = format!("tool_{tool_name}");
        let output = plug
            .call::<&str, &str>(&entry, args_json)
            .map_err(|e| WasmRuntimeError::Call(e.to_string()))?;
        Ok(output.to_string())
    }
}

impl Default for WasmRuntime {
    fn default() -> Self {
        Self::new()
    }
}

/// Adapter: a discovered plugin as ToolRegistry-compatible tool definitions.
pub struct WasmToolAdapter {
    runtime: WasmRuntime,
    plugin: DiscoveredPlugin,
}

impl WasmToolAdapter {
    pub fn new(runtime: WasmRuntime, plugin: DiscoveredPlugin) -> Self {
        Self { runtime, plugin }
    }

    pub fn plugin_name(&self) -> &str {
        &self.plugin.manifest.name
    }

    /// Tool specs in the harness ToolSpec shape (name/description/parameters).
    pub fn tool_specs(&self) -> Vec<(String, String, serde_json::Value)> {
        self.plugin
            .manifest
            .tools
            .iter()
            .map(|t| (t.name.clone(), t.description.clone(), t.parameters.clone()))
            .collect()
    }

    /// Execute one plugin tool: args in, output JSON out.
    pub fn execute(&self, tool_name: &str, args: &serde_json::Value) -> Result<serde_json::Value> {
        let args_json = args.to_string();
        let out = self
            .runtime
            .call_tool(&self.plugin, tool_name, &args_json)
            .map_err(|e| anyhow::anyhow!("plugin tool failed: {e}"))?;
        serde_json::from_str(&out).map_err(|e| anyhow::anyhow!("plugin returned invalid JSON: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::PluginManifest;

    #[test]
    fn host_functions_follow_permissions() {
        let none = HashSet::new();
        assert!(WasmRuntime::allowed_host_functions(&none).is_empty());
        let mut perms = HashSet::new();
        perms.insert(PluginPermission::FsRead);
        perms.insert(PluginPermission::Net);
        let fns = WasmRuntime::allowed_host_functions(&perms);
        assert!(fns.contains(&"host_fs_read"));
        assert!(fns.contains(&"host_http_fetch"));
        assert!(!fns.contains(&"host_fs_write"));
        assert!(!fns.contains(&"host_exec"));
    }

    #[test]
    fn storage_permission_grants_storage_host_fn() {
        let mut perms = HashSet::new();
        perms.insert(PluginPermission::Storage);
        let fns = WasmRuntime::allowed_host_functions(&perms);
        assert!(fns.contains(&"host_storage_query"));
        assert!(!fns.contains(&"host_exec"));
    }

    #[test]
    fn exec_allowlist_blocks_denied_commands() {
        // S83-004: exec validation inside the host fn boundary.
        let allowlist: Vec<String> = vec!["npm".into(), "cargo".into()];
        assert!(WasmRuntime::exec_allowed(&["git", "status", "--short"], &allowlist));
        assert!(WasmRuntime::exec_allowed(&["npm", "test"], &allowlist));
        // Denied: arbitrary commands not in the allowlist.
        assert!(!WasmRuntime::exec_allowed(&["powershell", "-c", "rm"], &allowlist));
        assert!(!WasmRuntime::exec_allowed(&["cmd", "/c", "del"], &allowlist));
        // git read-only subcommands allowed; mutating denied.
        assert!(WasmRuntime::exec_allowed(&["git", "log"], &[]));
        assert!(!WasmRuntime::exec_allowed(&["git", "push", "origin"], &[]));
        assert!(!WasmRuntime::exec_allowed(&["git", "reset", "--hard"], &[]));
        // Empty argv denied.
        assert!(!WasmRuntime::exec_allowed(&[], &allowlist));
    }

    #[test]
    fn adapter_specs_from_manifest() {
        let manifest = PluginManifest {
            name: "echo".into(),
            version: "0.1.0".into(),
            abi_version: crate::manifest::HOST_ABI_VERSION,
            kind: crate::manifest::PluginKind::Tool,
            description: String::new(),
            tools: vec![crate::manifest::PluginToolDef {
                name: "plugin_echo".into(),
                description: "echo".into(),
                parameters: serde_json::json!({"type": "object"}),
            }],
            views: vec![],
            permissions: vec![],
            sha256: String::new(),
        };
        let adapter = WasmToolAdapter::new(
            WasmRuntime::new(),
            DiscoveredPlugin {
                manifest,
                wasm_path: "echo.wasm".into(),
            },
        );
        let specs = adapter.tool_specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].0, "plugin_echo");
    }

    #[test]
    fn missing_wasm_is_load_error() {
        let rt = WasmRuntime::new();
        let manifest = PluginManifest {
            name: "ghost".into(),
            version: "0.1.0".into(),
            abi_version: crate::manifest::HOST_ABI_VERSION,
            kind: crate::manifest::PluginKind::Tool,
            description: String::new(),
            tools: vec![],
            views: vec![],
            permissions: vec![],
            sha256: String::new(),
        };
        let plugin = DiscoveredPlugin {
            manifest,
            wasm_path: "/nonexistent/ghost.wasm".into(),
        };
        assert!(matches!(
            rt.call_tool(&plugin, "t", "{}"),
            Err(WasmRuntimeError::Load(_))
        ));
    }
}
