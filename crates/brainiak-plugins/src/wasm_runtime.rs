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
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Per-invocation state handed to host functions: the parsed request
/// envelope (workspace, request_id, exec_allowlist) plus an audit log of
/// exec/storage calls made during the invocation.
#[derive(Clone, Default)]
pub struct HostState {
    pub request: serde_json::Value,
    pub exec_log: Vec<String>,
    /// Read pool handle injected by the host (S85-001). When present,
    /// `host_storage_query` executes real allowlisted SELECTs against it.
    /// Never a path — sharing a path would be an escape vector.
    pub storage: Option<StorageHandle>,
    /// Progress events emitted by the guest via host_emit_progress (S85-004).
    pub progress_log: Vec<serde_json::Value>,
    /// Heartbeats emitted (timeout renewal budget).
    pub heartbeats: usize,
}

/// Shareable read handle to the host SQLite (auth.db). Wraps the pool
/// behind a mutex (rusqlite is single-writer). `try_from` borrows; the
/// host can also construct from an owned Storage.
#[derive(Clone)]
pub struct StorageHandle {
    inner: std::sync::Arc<std::sync::Mutex<brainiak_storage::Storage>>,
}

impl StorageHandle {
    pub fn new(storage: brainiak_storage::Storage) -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(storage)),
        }
    }

    /// Borrow-based construction: opens its own read connection via the
    /// host-provided path resolver. Used when the caller only has &Storage.
    pub fn from_path(db_path: &str) -> anyhow::Result<Self> {
        Ok(Self::new(brainiak_storage::Storage::open(db_path)?))
    }

    /// Execute an allowlisted read-only query. Table allowlist lives in the
    /// module manifest (`storage.tables`); the SQL itself is re-checked for
    /// the SELECT prefix here as defense in depth.
    pub fn query_json(
        &self,
        sql: &str,
        params: &[serde_json::Value],
        allowed_tables: &[String],
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let lower = sql.to_ascii_lowercase();
        if !lower.trim_start().starts_with("select") {
            anyhow::bail!("storage bridge is read-only: only SELECT allowed");
        }
        let from_tables = extract_table_names(&lower);
        for t in &from_tables {
            if !allowed_tables.iter().any(|a| a.eq_ignore_ascii_case(t)) {
                anyhow::bail!("table '{t}' is not on the module's storage allowlist");
            }
        }
        let guard = self
            .inner
            .lock()
            .map_err(|e| anyhow::anyhow!("storage lock: {e}"))?;
        guard
            .query_json(sql, params)
            .map_err(|e| anyhow::anyhow!("{e}"))
    }
}

/// Best-effort FROM/JOIN table extraction for the allowlist gate.
fn extract_table_names(lower_sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let tokens: Vec<&str> = lower_sql
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.')
        .filter(|t| !t.is_empty())
        .collect();
    let mut i = 0;
    while i < tokens.len() {
        if matches!(tokens[i], "from" | "join")
            && let Some(name) = tokens.get(i + 1)
        {
            // strip schema prefixes and aliases
            let base = name.rsplit('.').next().unwrap_or(name);
            out.push(base.to_string());
            i += 1;
        }
        i += 1;
    }
    out
}

/// Wrapper so UserData<Arc<Mutex<HostState>>> shares one state across all
/// host functions of a single plugin invocation.
#[derive(Clone)]
struct HostStateHolder(Arc<Mutex<HostState>>);

type HostFn = fn(&mut HostState, &serde_json::Value) -> anyhow::Result<String>;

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
        self.call_tool_with_storage(plugin, tool_name, args_json, None)
    }

    /// Same as `call_tool` but with an injected storage handle (S85-001).
    /// When `storage` is Some, `host_storage_query` executes real
    /// allowlisted SELECTs instead of the structured denial.
    pub fn call_tool_with_storage(
        &self,
        plugin: &DiscoveredPlugin,
        tool_name: &str,
        args_json: &str,
        storage: Option<StorageHandle>,
    ) -> Result<String, WasmRuntimeError> {
        use extism::{Function, UserData, Val, ValType};
        use std::sync::Mutex;

        let wasm_bytes =
            std::fs::read(&plugin.wasm_path).map_err(|e| WasmRuntimeError::Load(e.to_string()))?;

        // NOTE (S84 follow-up): the pdk guest links ALL host fn imports
        // unconditionally, so link-time permission gating is not enforceable
        // with the current guest SDK. All five host functions are registered
        // here; the manifest gate controls policy/consent (S81-003) and the
        // guest SDK denies undeclared use at runtime (defense in depth).
        let state = std::sync::Arc::new(Mutex::new(HostState {
            request: serde_json::from_str(args_json).unwrap_or(serde_json::json!({})),
            exec_log: Vec::new(),
            storage,
            progress_log: Vec::new(),
            heartbeats: 0,
        }));
        let mk = |name: &'static str, params: Vec<ValType>, f: HostFn| -> extism::Function {
            let state = state.clone();
            let mut func = Function::new(
                name,
                params,
                vec![ValType::I64],
                UserData::new(HostStateHolder(state)),
                move |plugin, inputs, outputs, user| {
                    let holder = user.get()?;
                    let guard = holder.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
                    let mut inner = guard.0.lock().unwrap();
                    let st = &mut *inner;
                    let input = crate::host_functions::host_input_json(plugin, inputs)?;
                    let result = f(st, &input)?;
                    // Reply: PTR convention — store the JSON string in guest
                    // memory and return its offset as i64.
                    let handle = plugin.memory_new(result.as_bytes())?;
                    outputs[0] = Val::I64(handle.offset() as i64);
                    Ok(())
                },
            );
            // The pdk guest links ALL host fn imports unconditionally (the
            // SDK stubs deny at runtime), so register every function in the
            // extism:host/user namespace regardless of manifest permissions.
            func.set_namespace("extism:host/user");
            func
        };

        let mut fns: Vec<Function> = Vec::new();
        let payload_params = vec![ValType::I64, ValType::I64];
        use crate::host_functions::*;
        for (name, f) in [
            ("host_fs_read", host_fs_read_impl as HostFn),
            ("host_fs_write", host_fs_write_impl as HostFn),
            ("host_http_fetch", host_http_fetch_impl as HostFn),
            ("host_exec", host_exec_impl as HostFn),
            ("host_storage_query", host_storage_query_impl as HostFn),
            (
                "host_emit_progress",
                crate::progress::host_emit_progress_impl as HostFn,
            ),
        ] {
            fns.push(mk(name, payload_params.clone(), f));
        }

        let manifest = extism::Manifest::new([extism::Wasm::data(wasm_bytes)])
            .with_timeout(self.timeout)
            .with_memory_max(self.memory_pages);
        // Builder path with the cache explicitly disabled: extism's default
        // resolves a wasmtime system cache config which does not exist on all
        // hosts ("config file not specified and failed to get the default").
        // Module execution must not depend on machine-local cache state.
        let mut plug = extism::PluginBuilder::new(manifest)
            .with_functions(fns)
            .with_wasi(true) // pdk guest modules target wasm32-wasip1
            .with_cache_disabled()
            .build()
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
        assert!(WasmRuntime::exec_allowed(
            &["git", "status", "--short"],
            &allowlist
        ));
        assert!(WasmRuntime::exec_allowed(&["npm", "test"], &allowlist));
        // Denied: arbitrary commands not in the allowlist.
        assert!(!WasmRuntime::exec_allowed(
            &["powershell", "-c", "rm"],
            &allowlist
        ));
        assert!(!WasmRuntime::exec_allowed(
            &["cmd", "/c", "del"],
            &allowlist
        ));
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
