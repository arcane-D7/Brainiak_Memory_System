//! Host function wrappers (docs/plugin-abi.md §3.1).
//!
//! On wasm32-wasip1 these call the extism host functions the runtime grants
//! per manifest permission. On native (host tests) they are unavailable —
//! tests compile against a stub so the pdk is testable without the runtime.

use crate::ToolContext;
use crate::context::Permission;

#[derive(Debug, thiserror::Error)]
pub enum HostCallError {
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("host call failed: {0}")]
    CallFailed(String),
    #[error("host call unavailable outside wasm: {0}")]
    NotAvailable(String),
}

/// Raw extism host ABI: call a host function by symbol with a JSON payload.
/// The host functions are declared as `extism:host/user` imports matching
/// the extism runtime calling convention (docs/plugin-abi.md §3.1).
#[cfg(target_arch = "wasm32")]
mod raw {
    #[link(wasm_import_module = "extism:host/user")]
    unsafe extern "C" {
        pub fn host_fs_read(offset: u64, len: u64) -> i64;
        pub fn host_fs_write(offset: u64, len: u64) -> i64;
        pub fn host_http_fetch(offset: u64, len: u64) -> i64;
        pub fn host_exec(offset: u64, len: u64) -> i64;
        pub fn host_storage_query(offset: u64, len: u64) -> i64;
    }

    /// Call a host fn with a payload, decode the reply from guest memory.
    pub unsafe fn call(
        symbol: unsafe extern "C" fn(u64, u64) -> i64,
        payload: &[u8],
    ) -> anyhow::Result<Vec<u8>> {
        use extism_pdk::memory::Memory;
        let input = Memory::from_bytes(payload)?;
        #[allow(unused_unsafe)]
        let ptr = unsafe { symbol(input.offset(), payload.len() as u64) };
        let out = Memory::from(ptr);
        let bytes = out.to_vec();
        out.free();
        Ok(bytes)
    }
}

/// Shared JSON envelope call used by every host function wrapper.
fn json_call(
    ctx: &ToolContext,
    permission: Permission,
    symbol_name: &str,
    payload: serde_json::Value,
) -> Result<Vec<u8>, HostCallError> {
    ctx.require(permission)?;
    let payload = serde_json::to_vec(&payload)
        .map_err(|e| HostCallError::CallFailed(format!("{symbol_name}: serialize: {e}")))?;
    #[cfg(not(target_arch = "wasm32"))]
    let _ = payload; // host calls are stubbed in native test builds
    #[cfg(target_arch = "wasm32")]
    {
        let symbol = match symbol_name {
            "host_fs_read" => raw::host_fs_read,
            "host_fs_write" => raw::host_fs_write,
            "host_http_fetch" => raw::host_http_fetch,
            "host_exec" => raw::host_exec,
            "host_storage_query" => raw::host_storage_query,
            other => {
                return Err(HostCallError::CallFailed(format!(
                    "unknown host fn {other}"
                )));
            }
        };
        unsafe { raw::call(symbol, &payload) }
            .map_err(|e| HostCallError::CallFailed(format!("{symbol_name}: {e}")))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Err(HostCallError::NotAvailable(format!(
            "{symbol_name} in native test context (request {})",
            ctx.request_id
        )))
    }
}

/// Read a file via `host_fs_read`.
pub fn fs_read(ctx: &ToolContext, path: &str) -> Result<Vec<u8>, HostCallError> {
    let bytes = json_call(
        ctx,
        Permission::FsRead,
        "host_fs_read",
        serde_json::json!({ "path": path }),
    )?;
    Ok(bytes)
}

/// Write a file via `host_fs_write`.
pub fn fs_write(ctx: &ToolContext, path: &str, bytes: &[u8]) -> Result<(), HostCallError> {
    json_call(
        ctx,
        Permission::FsWrite,
        "host_fs_write",
        serde_json::json!({ "path": path, "content": bytes }),
    )
    .map(|_| ())
}

/// HTTP request via `host_http_fetch` (policy-filtered egress).
pub fn http_fetch(ctx: &ToolContext, url: &str, body: &str) -> Result<String, HostCallError> {
    let resp = json_call(
        ctx,
        Permission::Net,
        "host_http_fetch",
        serde_json::json!({ "url": url, "body": body }),
    )?;
    String::from_utf8(resp).map_err(|e| HostCallError::CallFailed(format!("utf8: {e}")))
}

/// Execute a subprocess via `host_exec` — the host validates argv against
/// the workspace policy allowlist (S83-004) inside the host function.
pub fn exec(ctx: &ToolContext, argv: &[String]) -> Result<(i32, String), HostCallError> {
    let resp = json_call(
        ctx,
        Permission::Exec,
        "host_exec",
        serde_json::json!({ "argv": argv }),
    )?;
    let v: serde_json::Value = serde_json::from_slice(&resp)
        .map_err(|e| HostCallError::CallFailed(format!("exec response: {e}")))?;
    Ok((
        v.get("exit").and_then(|x| x.as_i64()).unwrap_or(1) as i32,
        v.get("stdout")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    ))
}

/// Parameterized read-only SQL via `host_storage_query`.
pub fn storage_query(
    ctx: &ToolContext,
    sql: &str,
    params: &[serde_json::Value],
) -> Result<serde_json::Value, HostCallError> {
    let resp = json_call(
        ctx,
        Permission::Storage,
        "host_storage_query",
        serde_json::json!({ "sql": sql, "params": params }),
    )?;
    serde_json::from_slice(&resp)
        .map_err(|e| HostCallError::CallFailed(format!("storage_query response: {e}")))
}
