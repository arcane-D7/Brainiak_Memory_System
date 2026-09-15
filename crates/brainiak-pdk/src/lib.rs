//! Brainiak Plugin Development Kit (S83-001).
//!
//! Guest-side SDK for WASM tool modules targeting `wasm32-wasip1` on the
//! extism runtime (docs/plugin-abi.md §3.1). A module defines tools with
//! [`define_tool!`]; each tool is exported as `tool_<name>` and receives the
//! `ToolRequest.args` JSON, returning the `ToolResponse.output` JSON.
//!
//! Host functions are permission-scoped at the SDK level: calling a helper
//! whose permission the module did not declare fails at runtime with a clear
//! error (the host enforces the same boundary independently — defense in
//! depth).

pub mod context;
pub mod hostfn;

pub use context::ToolContext;
pub use hostfn::HostCallError;

/// Tool output envelope returned to the host.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct ToolOutput {
    pub ok: bool,
    pub output: serde_json::Value,
}

impl ToolOutput {
    pub fn success(output: serde_json::Value) -> String {
        serde_json::to_string(&ToolOutput { ok: true, output }).unwrap_or_default()
    }
    pub fn failure(message: &str) -> String {
        serde_json::to_string(&ToolOutput {
            ok: false,
            output: serde_json::json!({ "error": message }),
        })
        .unwrap_or_default()
    }
}

/// Define a tool entry: exports `tool_<name>` and wraps the handler with
/// JSON (de)serialization and error mapping.
///
/// ```ignore
/// brainiak_pdk::define_tool!(echo, |ctx: &ToolContext, args: serde_json::Value| {
///     Ok(serde_json::json!({ "echoed": args }))
/// });
/// ```
#[macro_export]
macro_rules! define_tool {
    ($name:ident, $handler:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $name() -> i32 {
            extism_pdk::block_on(async {
                use $crate::context::ToolContext;
                let input = match extism_pdk::input::<serde_json::Value>() {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = extism_pdk::output($crate::ToolOutput::failure(&format!(
                            "invalid input: {e}"
                        )));
                        return;
                    }
                };
                let ctx = ToolContext::from_request(&input);
                let handler = $handler;
                match handler(&ctx, input.get("args").cloned().unwrap_or_default()) {
                    Ok(out) => {
                        let _ = extism_pdk::output($crate::ToolOutput::success(out));
                    }
                    Err(e) => {
                        let _ = extism_pdk::output($crate::ToolOutput::failure(&e.to_string()));
                    }
                }
            });
        }
    };
}
