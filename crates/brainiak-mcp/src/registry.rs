//! Brainiak MCP — Tool Registry
//!
//! Provides `ToolRegistry`, a single source of truth for:
//!   * tool metadata (name, description, schema, public flag)
//!   * handler dispatch (async fn -> Result<ToolResponse>)
//!
//! Design goals:
//!   * Tools are declared ONCE — both `mcp_tools_manifest()` and
//!     `handle_tool()` are derived from the registry.
//!   * Adding a new tool is a single `registry.register()` call.
//!   * Private tools (internal/audit/backup) can be hidden from `tools/list`
//!     by setting `public: false`.
//!
//! This module is intentionally self-contained so it can be extracted into
//! `tools/` directory during the upcoming modularization sprint.

use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::IndexOutput;
use serde_json::json;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Metadata describing one MCP tool.
///
/// `public` controls whether the tool appears in the `tools/list` endpoint.
/// Private tools (e.g., internal audit/backup) are still callable via
/// JSON-RPC but are not advertised to generic MCP clients.
#[derive(Debug, Clone)]
pub struct ToolMeta {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub public: bool,
}

/// A boxed async handler for an MCP tool.
///
/// The handler receives the parsed `ToolRequest` and the workspace `IndexOutput`,
/// and must produce a `ToolResponse` or an error.
///
/// The `'static` bound on the returned Future allows the registry to store
/// handlers without lifetime coupling to the call site.
pub type ToolHandler = Box<
    dyn Fn(
            &ToolRequest,
            &IndexOutput,
        ) -> Pin<Box<dyn Future<Output = Result<ToolResponse>> + Send>>
        + Send
        + Sync,
>;

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Central registry for all MCP tools.
///
/// `manifest()` returns the JSON array of public tools (for `tools/list`).
/// `dispatch()` looks up a handler by name and executes it.
#[derive(Default)]
pub struct ToolRegistry {
    tools: HashMap<String, (ToolMeta, ToolHandler)>,
}

impl ToolRegistry {
    /// Register a new tool.
    ///
    /// # Panics
    /// Panics if a tool with the same name is already registered (prevents
    /// accidental shadowing during startup).
    pub fn register<F, Fut>(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: serde_json::Value,
        public: bool,
        handler: F,
    ) where
        F: Fn(&'static ToolRequest, &'static IndexOutput) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<ToolResponse>> + Send + 'static,
    {
        let n = name.into();
        if self.tools.contains_key(&n) {
            panic!("tool '{}' already registered", n);
        }
        let meta = ToolMeta {
            name: n.clone(),
            description: description.into(),
            input_schema,
            public,
        };
        let boxed: ToolHandler = Box::new(
            move |req: &ToolRequest, idx: &IndexOutput| {
                // SAFETY: we clone the references into owned data before handing
                // to the async block, avoiding lifetime issues.
                let req_owned = ToolRequest {
                    workspace_id: req.workspace_id.clone(),
                    project_id: req.project_id.clone(),
                    tool: req.tool.clone(),
                    args: req.args.clone(),
                    request_id: req.request_id.clone(),
                };
                let idx_owned = IndexOutput::clone(idx);
                let fut = handler(
                    Box::leak(Box::new(req_owned)),
                    Box::leak(Box::new(idx_owned)),
                );
                Box::pin(fut) as Pin<Box<dyn Future<Output = Result<ToolResponse>> + Send>>
            },
        );
        self.tools.insert(n, (meta, boxed));
    }

    /// Returns the manifest of **public** tools as a JSON array.
    ///
    /// This is the payload returned by `tools/list`.
    pub fn manifest(&self) -> serde_json::Value {
        let mut arr: Vec<serde_json::Value> = Vec::new();
        for (meta, _) in self.tools.values() {
            if meta.public {
                arr.push(json!({
                    "name": meta.name,
                    "description": meta.description,
                    "inputSchema": meta.input_schema,
                }));
            }
        }
        json!(arr)
    }

    /// Returns the manifest of **all** tools (public + private).
    ///
    /// Useful for internal diagnostics and the MCP_UNSTABLE docs page.
    pub fn manifest_all(&self) -> serde_json::Value {
        let arr: Vec<serde_json::Value> = self
            .tools
            .values()
            .map(|(meta, _)| {
                json!({
                    "name": meta.name,
                    "description": meta.description,
                    "inputSchema": meta.input_schema,
                    "public": meta.public,
                })
            })
            .collect();
        json!(arr)
    }

    /// Dispatch a tool call.
    ///
    /// Returns `Err` if the tool name is unknown.
    pub async fn dispatch(
        &self,
        name: &str,
        request: &ToolRequest,
        index: &IndexOutput,
    ) -> Result<ToolResponse> {
        match self.tools.get(name) {
            Some((_, handler)) => handler(request, index).await,
            None => Err(anyhow::anyhow!(
                "{}",
                serde_json::to_string(&json!({
                    "error": "unknown_tool",
                    "message": format!("tool '{}' is not registered", name),
                    "hint": "Check the tool name or run 'tools/list' to see available tools.",
                }))
                .unwrap_or_default()
            )),
        }
    }

    /// List all tool names (for diagnostics / autocompletion).
    pub fn names(&self) -> Vec<&str> {
        self.tools.keys().map(|s| s.as_str()).collect()
    }

    /// Number of registered tools.
    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;

    fn make_test_registry() -> ToolRegistry {
        let mut reg = ToolRegistry::default();
        reg.register(
            "echo",
            "Echoes back the input text.",
            json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
            true,
            |req: &ToolRequest, _idx: &IndexOutput| async move {
                let text = req.args.get("text").and_then(|v| v.as_str()).unwrap_or("");
                Ok(ToolResponse {
                    ok: true,
                    output: json!({ "echo": text }),
                })
            },
        );
        reg.register(
            "secret",
            "Internal diagnostic tool.",
            json!({ "type": "object" }),
            false,
            |_req: &ToolRequest, _idx: &IndexOutput| async move {
                Ok(ToolResponse {
                    ok: true,
                    output: json!({ "status": "ok" }),
                })
            },
        );
        reg
    }

    #[tokio::test]
    async fn registry_manifest_hides_private_tools() {
        let reg = make_test_registry();
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["name"].as_str().unwrap(), "echo");
    }

    #[tokio::test]
    async fn registry_manifest_all_includes_private() {
        let reg = make_test_registry();
        let manifest = reg.manifest_all();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 2);
    }

    #[tokio::test]
    async fn registry_dispatch_public_tool() {
        let reg = make_test_registry();
        let req = ToolRequest {
            workspace_id: "ws".to_string(),
            project_id: None,
            tool: "echo".to_string(),
            args: json!({ "text": "hello" }),
            request_id: "r1".to_string(),
        };
        let resp = reg.dispatch("echo", &req, &IndexOutput::default()).await.unwrap();
        assert!(resp.ok);
        assert_eq!(resp.output["echo"].as_str().unwrap(), "hello");
    }

    #[tokio::test]
    async fn registry_dispatch_unknown_tool() {
        let reg = make_test_registry();
        let req = ToolRequest {
            workspace_id: "ws".to_string(),
            project_id: None,
            tool: "nope".to_string(),
            args: json!({}),
            request_id: "r1".to_string(),
        };
        let err = reg
            .dispatch("nope", &req, &IndexOutput::default())
            .await
            .unwrap_err();
        let msg = format!("{}", err);
        assert!(msg.contains("unknown_tool"), "expected structured error: {}", msg);
    }

    #[test]
    fn registry_duplicate_panics() {
        let mut reg = ToolRegistry::default();
        reg.register(
            "x",
            "x",
            json!({}),
            true,
            |_req: &ToolRequest, _idx: &IndexOutput| async move {
                Ok(ToolResponse {
                    ok: true,
                    output: json!({}),
                })
            },
        );
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            reg.register(
                "x",
                "x",
                json!({}),
                true,
                |_req: &ToolRequest, _idx: &IndexOutput| async move {
                    Ok(ToolResponse {
                        ok: true,
                        output: json!({}),
                    })
                },
            );
        }));
        assert!(result.is_err(), "duplicate registration should panic");
    }
}
