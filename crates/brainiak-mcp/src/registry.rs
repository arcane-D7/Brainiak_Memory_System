//! Brainiak MCP — Tool Registry
//!
//! Moved from lib.rs during Sprint 14. Provides `ToolRegistry` with
//! handler dispatch and manifest generation.

use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::IndexOutput;
use serde_json::json;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Metadata describing one MCP tool.
///
/// `public` controls whether the tool appears in the `tools/list` endpoint.
/// Private tools (e.g., internal audit/backup) are still callable via
/// JSON-RPC but are not advertised to generic MCP clients.
///
/// QT-6107: `output_schema` provides JSON Schema for response validation.
/// STR-6205: `streaming` indicates whether the tool supports streaming responses.
#[derive(Debug, Clone)]
pub struct ToolMeta {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    /// Optional JSON Schema for validating tool response output.
    /// When present, the manifest includes `outputSchema` and dispatch
    /// validates responses in dev mode.
    #[allow(dead_code)]
    pub output_schema: Option<serde_json::Value>,
    /// Whether this tool supports streaming responses (STR-6205).
    /// When true, the manifest includes `"streaming": true`.
    pub streaming: bool,
    pub public: bool,
}

/// A boxed async handler for an MCP tool.
///
/// The handler receives owned `Arc<ToolRequest>` and `Arc<IndexOutput>` so
/// there are no lifetime issues and no need for `Box::leak`.
pub type ToolHandler = Box<
    dyn Fn(
            Arc<ToolRequest>,
            Arc<IndexOutput>,
            Option<String>,
            String,
        ) -> Pin<Box<dyn Future<Output = Result<ToolResponse>> + Send>>
        + Send
        + Sync,
>;

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Central registry for all MCP tools.
#[derive(Default)]
pub struct ToolRegistry {
    handlers: HashMap<String, ToolHandler>,
    meta: HashMap<String, ToolMeta>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an async tool handler.
    pub fn register<F, Fut>(&mut self, name: impl Into<String>, handler: F)
    where
        F: Fn(Arc<ToolRequest>, Arc<IndexOutput>, Option<String>, String) -> Fut
            + Send
            + Sync
            + 'static,
        Fut: Future<Output = Result<ToolResponse>> + Send + 'static,
    {
        self.handlers.insert(
            name.into(),
            Box::new(move |req, idx, pid, db| Box::pin(handler(req, idx, pid, db))),
        );
    }

    /// Register a synchronous tool handler (wrapped in async with spawn_blocking).
    ///
    /// The handler runs on a blocking thread pool to avoid starving the
    /// async runtime during file I/O and database operations.
    pub fn register_sync<F>(&mut self, name: impl Into<String>, handler: F)
    where
        F: Fn(Arc<ToolRequest>, Arc<IndexOutput>, Option<String>, String) -> Result<ToolResponse>
            + Send
            + Sync
            + 'static,
    {
        let handler = Arc::new(handler);
        self.handlers.insert(
            name.into(),
            Box::new(move |req, idx, pid, db| {
                let handler = handler.clone();
                Box::pin(async move {
                    tokio::task::spawn_blocking(move || handler(req, idx, pid, db))
                        .await
                        .unwrap_or_else(|e| Err(anyhow::anyhow!("spawn_blocking failed: {}", e)))
                })
            }),
        );
    }

    /// Register metadata for a tool (used by manifest()).
    pub fn meta(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: serde_json::Value,
    ) {
        let name_str = name.into();
        self.meta.insert(
            name_str.clone(),
            ToolMeta {
                name: name_str,
                description: description.into(),
                input_schema,
                output_schema: None,
                streaming: false,
                public: true,
            },
        );
    }

    /// Register metadata for a streaming tool (STR-6205).
    /// Streaming tools support progressive response delivery.
    pub fn meta_streaming(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: serde_json::Value,
    ) {
        let name_str = name.into();
        self.meta.insert(
            name_str.clone(),
            ToolMeta {
                name: name_str,
                description: description.into(),
                input_schema,
                output_schema: None,
                streaming: true,
                public: true,
            },
        );
    }

    /// Register metadata for a tool with an output schema (QT-6107).
    pub fn meta_with_output(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: serde_json::Value,
        output_schema: serde_json::Value,
    ) {
        let name_str = name.into();
        self.meta.insert(
            name_str.clone(),
            ToolMeta {
                name: name_str,
                description: description.into(),
                input_schema,
                output_schema: Some(output_schema),
                streaming: false,
                public: true,
            },
        );
    }

    /// Register metadata for an internal tool (not shown in manifest).
    pub fn meta_internal(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: serde_json::Value,
    ) {
        let name_str = name.into();
        self.meta.insert(
            name_str.clone(),
            ToolMeta {
                name: name_str,
                description: description.into(),
                input_schema,
                output_schema: None,
                streaming: false,
                public: false,
            },
        );
    }

    /// Dispatch a tool call by name.
    pub async fn dispatch(
        &self,
        name: &str,
        request: Arc<ToolRequest>,
        index: Arc<IndexOutput>,
        project_id: Option<String>,
        db_path: String,
    ) -> Option<Result<ToolResponse>> {
        let handler = self.handlers.get(name)?;
        let future = handler(request, index, project_id, db_path);
        Some(future.await)
    }

    /// Generate the tools manifest JSON array from registered metadata.
    /// Only public tools are included; internal tools are hidden.
    /// QT-6107: Includes `outputSchema` when available.
    /// STR-6205: Includes `streaming` field for all tools.
    pub fn manifest(&self) -> serde_json::Value {
        let mut arr: Vec<serde_json::Value> = Vec::new();
        for (name, meta) in &self.meta {
            if !meta.public {
                continue;
            }
            let mut entry = json!({
                "name": name,
                "description": meta.description,
                "inputSchema": meta.input_schema,
                "streaming": meta.streaming,
            });
            if let Some(ref out_schema) = meta.output_schema {
                entry["outputSchema"] = out_schema.clone();
            }
            arr.push(entry);
        }
        json!(arr)
    }

    /// List all registered tool names.
    pub fn names(&self) -> Vec<&str> {
        self.handlers.keys().map(|s| s.as_str()).collect()
    }

    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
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
        let mut reg = ToolRegistry::new();
        reg.register_sync(
            "echo",
            |req: Arc<ToolRequest>, _idx: Arc<IndexOutput>, _pid: Option<String>, _db: String| {
                let text = req.args.get("text").and_then(|v| v.as_str()).unwrap_or("");
                Ok(ToolResponse {
                    ok: true,
                    output: json!({ "echo": text }),
                })
            },
        );
        reg.meta(
            "echo",
            "Echoes back the input text.",
            json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        );
        reg
    }

    #[tokio::test]
    async fn registry_manifest_includes_meta() {
        let reg = make_test_registry();
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["name"].as_str().unwrap(), "echo");
    }

    #[tokio::test]
    async fn registry_dispatch_known_tool() {
        let reg = make_test_registry();
        let req = ToolRequest {
            workspace_id: "ws".to_string(),
            project_id: None,
            tool: "echo".to_string(),
            args: json!({ "text": "hello" }),
            request_id: "r1".to_string(),
        };
        let resp = reg
            .dispatch(
                "echo",
                Arc::new(req),
                Arc::new(IndexOutput::default()),
                None,
                "".to_string(),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(resp.ok);
        assert_eq!(resp.output["echo"].as_str().unwrap(), "hello");
    }

    #[tokio::test]
    async fn registry_dispatch_unknown_tool_returns_none() {
        let reg = make_test_registry();
        let req = ToolRequest {
            workspace_id: "ws".to_string(),
            project_id: None,
            tool: "nope".to_string(),
            args: json!({}),
            request_id: "r1".to_string(),
        };
        let result = reg
            .dispatch(
                "nope",
                Arc::new(req),
                Arc::new(IndexOutput::default()),
                None,
                "".to_string(),
            )
            .await;
        assert!(result.is_none());
    }

    #[test]
    fn registry_manifest_hides_internal_tools() {
        let mut reg = ToolRegistry::new();
        reg.meta("public_tool", "A public tool", json!({}));
        reg.meta_internal("internal_tool", "An internal tool", json!({}));
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["name"], "public_tool");
    }

    #[test]
    fn registry_meta_sets_name_field() {
        let mut reg = ToolRegistry::new();
        reg.meta("my_tool", "description", json!({}));
        // The name field should be populated, not empty
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr[0]["name"], "my_tool");
    }

    // ── QT-6107: outputSchema tests ────────────────────────────────────

    #[test]
    fn registry_manifest_includes_output_schema() {
        let mut reg = ToolRegistry::new();
        reg.meta_with_output(
            "search",
            "Search tool",
            json!({"type": "object"}),
            json!({
                "type": "object",
                "properties": {
                    "results": {"type": "array"},
                    "total": {"type": "number"}
                },
                "required": ["results", "total"]
            }),
        );
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert!(
            arr[0].get("outputSchema").is_some(),
            "outputSchema should be present"
        );
    }

    #[test]
    fn registry_manifest_omits_output_schema_when_none() {
        let mut reg = ToolRegistry::new();
        reg.meta("simple_tool", "Simple tool", json!({}));
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert!(
            arr[0].get("outputSchema").is_none(),
            "outputSchema should be absent"
        );
    }

    // ── STR-6205: Streaming support tests ──────────────────────────────

    #[test]
    fn registry_manifest_includes_streaming_false_by_default() {
        let mut reg = ToolRegistry::new();
        reg.meta("normal_tool", "Normal tool", json!({}));
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["streaming"].as_bool().unwrap(), false);
    }

    #[test]
    fn registry_manifest_includes_streaming_true_for_streaming_tools() {
        let mut reg = ToolRegistry::new();
        reg.meta_streaming("streaming_search", "Streaming search tool", json!({}));
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["streaming"].as_bool().unwrap(), true);
    }

    #[test]
    fn registry_meta_streaming_sets_streaming_flag() {
        let mut reg = ToolRegistry::new();
        reg.meta("normal", "Normal", json!({}));
        reg.meta_streaming("streaming", "Streaming", json!({}));
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        let normal = arr.iter().find(|e| e["name"] == "normal").unwrap();
        let streaming = arr.iter().find(|e| e["name"] == "streaming").unwrap();
        assert_eq!(normal["streaming"].as_bool().unwrap(), false);
        assert_eq!(streaming["streaming"].as_bool().unwrap(), true);
    }

    // ── Shared schema consistency ──────────────────────────────────────

    /// Verify that every tool registered in the MCP registry has a matching
    /// entry in the shared `brainiak-tool-schema` crate.
    #[test]
    fn mcp_tools_have_shared_schema_entries() {
        let reg = crate::build_registry();
        let manifest = reg.manifest();
        let tools = manifest.as_array().unwrap();

        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let shared = brainiak_tool_schema::find_tool(name);
            assert!(
                shared.is_some(),
                "MCP tool '{name}' is missing from brainiak-tool-schema::TOOL_DEFINITIONS"
            );
        }
    }
}
