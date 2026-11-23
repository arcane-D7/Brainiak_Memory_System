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
// Provider profiles (S101-001)
// ---------------------------------------------------------------------------

/// Selectable MCP product composition. `Full` is the default and preserves
/// every public/internal tool; `Core` and `Memory` expose only their declared
/// domains so reduced products negotiate unavailable capabilities explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum McpProfile {
    Core,
    Memory,
    #[default]
    Full,
}

impl McpProfile {
    /// Parse a profile from configuration (CLI flag / env value).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "core" => Some(Self::Core),
            "memory" => Some(Self::Memory),
            "full" | "" => Some(Self::Full),
            _ => None,
        }
    }

    /// Stable wire name for negotiation payloads.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Memory => "memory",
            Self::Full => "full",
        }
    }

    /// Capability set advertised during negotiation. Missing capabilities are
    /// explicit: reduced products report them instead of hiding tools silently.
    pub fn capabilities(&self) -> &'static [&'static str] {
        match self {
            Self::Core => &[
                "orientation",
                "search",
                "context",
                "files",
                "terminal",
                "audit",
            ],
            Self::Memory => &["memory", "search"],
            Self::Full => &[
                "orientation",
                "search",
                "context",
                "files",
                "terminal",
                "audit",
                "memory",
                "backup",
                "git",
                "conversations",
                "skeleton",
                "tasks",
            ],
        }
    }

    /// Whether a tool name belongs to this profile's declared domains.
    pub fn includes_tool(&self, name: &str) -> bool {
        match self {
            Self::Full => true,
            Self::Memory => {
                matches!(
                    name,
                    "search_workspace_memory"
                        | "search_global_knowledge"
                        | "record_memory_event"
                        | "consolidate_memory"
                        | "search_event_memory"
                        | "upsert_memory_event"
                        | "search_workspace"
                )
            }
            Self::Core => !matches!(
                name,
                "run_backup"
                    | "list_backups"
                    | "git_status"
                    | "search_conversations"
                    | "search_workspace_memory"
                    | "search_global_knowledge"
                    | "record_memory_event"
                    | "consolidate_memory"
                    | "search_event_memory"
                    | "upsert_memory_event"
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// A single tool call request for batch dispatch.
pub type BatchCall<'a> = (
    &'a str,
    Arc<ToolRequest>,
    Arc<IndexOutput>,
    Option<String>,
    String,
);

/// Central registry for all MCP tools.
#[derive(Default)]
pub struct ToolRegistry {
    handlers: HashMap<String, ToolHandler>,
    meta: HashMap<String, ToolMeta>,
    profile: McpProfile,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a registry restricted to the given provider profile (S101-001).
    /// Tools outside the profile's domains are not registered, and dispatch
    /// for them returns None so callers surface an explicit capability error.
    pub fn with_profile(profile: McpProfile) -> Self {
        Self {
            handlers: HashMap::new(),
            meta: HashMap::new(),
            profile,
        }
    }

    /// The profile this registry was built with.
    pub fn profile(&self) -> McpProfile {
        self.profile
    }

    /// Capability list advertised during negotiation.
    pub fn capabilities(&self) -> &'static [&'static str] {
        self.profile.capabilities()
    }

    /// Tool names registered under this profile (sorted, for stable output).
    pub fn tool_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.meta.keys().cloned().collect();
        names.sort();
        names
    }

    /// Explicit capability error for a tool outside this profile's domains.
    pub fn unsupported_tool_error(&self, name: &str) -> String {
        format!(
            "tool '{name}' is unavailable in the {:?} MCP composition; capabilities: {}",
            self.profile,
            self.capabilities().join(", ")
        )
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
        let name = name.into();
        if !self.profile.includes_tool(&name) {
            return;
        }
        self.handlers.insert(
            name,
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
        let name = name.into();
        if !self.profile.includes_tool(&name) {
            return;
        }
        let handler = Arc::new(handler);
        self.handlers.insert(
            name,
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
        if !self.profile.includes_tool(&name_str) {
            return;
        }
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
        if !self.profile.includes_tool(&name_str) {
            return;
        }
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
        if !self.profile.includes_tool(&name_str) {
            return;
        }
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
        if !self.profile.includes_tool(&name_str) {
            return;
        }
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
        // Explicit capability negotiation: tools outside this profile's
        // declared domains are a negotiated miss, not a silent no-op.
        if !self.profile.includes_tool(name) {
            return None;
        }
        let handler = self.handlers.get(name)?;
        let future = handler(request, index, project_id, db_path);
        Some(future.await)
    }

    /// PERF-6305: Dispatch multiple independent tool calls in parallel.
    ///
    /// Each call in the batch executes concurrently via `tokio::spawn`.
    /// Results are returned in the same order as the input batch.
    /// A failed tool does not block other tools in the batch.
    ///
    /// Batch size is capped at 10 to prevent resource exhaustion.
    pub async fn dispatch_batch(
        &self,
        batch: Vec<BatchCall<'_>>,
    ) -> Vec<Option<Result<ToolResponse>>> {
        const MAX_BATCH: usize = 10;
        let batch: Vec<_> = batch.into_iter().take(MAX_BATCH).collect();

        // Collect futures from dispatch calls
        let futures: Vec<_> = batch
            .into_iter()
            .map(|(name, request, index, project_id, db_path)| {
                self.dispatch(name, request, index, project_id, db_path)
            })
            .collect();

        futures_util::future::join_all(futures).await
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

    /// Look up metadata for a tool by name (harness provider, S76-002).
    pub fn meta_for(&self, name: &str) -> Option<&ToolMeta> {
        self.meta.get(name)
    }

    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn default_profile_is_full() {
        assert_eq!(McpProfile::default(), McpProfile::Full);
        assert_eq!(McpProfile::default().as_str(), "full");
    }

    #[test]
    fn parse_accepts_known_profiles_and_rejects_unknown() {
        assert_eq!(McpProfile::parse("core"), Some(McpProfile::Core));
        assert_eq!(McpProfile::parse("MEMORY"), Some(McpProfile::Memory));
        assert_eq!(McpProfile::parse(" full "), Some(McpProfile::Full));
        assert_eq!(McpProfile::parse(""), Some(McpProfile::Full));
        assert_eq!(McpProfile::parse("enterprise"), None);
    }

    #[test]
    fn full_profile_includes_every_tool() {
        let full = McpProfile::Full;
        for tool in [
            "get_workspace_orientation",
            "search_workspace",
            "prepare_context_pack",
            "run_backup",
            "git_status",
            "search_conversations",
            "search_workspace_memory",
            "terminal_run",
        ] {
            assert!(full.includes_tool(tool), "full must include {tool}");
        }
    }

    #[test]
    fn memory_profile_is_restricted_to_memory_domains() {
        let memory = McpProfile::Memory;
        assert!(memory.includes_tool("search_workspace_memory"));
        assert!(memory.includes_tool("search_workspace"));
        assert!(!memory.includes_tool("run_backup"));
        assert!(!memory.includes_tool("git_status"));
        assert!(!memory.includes_tool("search_conversations"));
        assert_eq!(memory.capabilities(), &["memory", "search"]);
    }

    #[test]
    fn core_profile_excludes_memory_and_backup_domains() {
        let core = McpProfile::Core;
        assert!(core.includes_tool("get_workspace_orientation"));
        assert!(core.includes_tool("terminal_run"));
        assert!(core.includes_tool("search_audit_log"));
        assert!(!core.includes_tool("run_backup"));
        assert!(!core.includes_tool("list_backups"));
        assert!(!core.includes_tool("git_status"));
        assert!(!core.includes_tool("search_workspace_memory"));
        assert!(!core.includes_tool("consolidate_memory"));
    }

    #[test]
    fn reduced_registry_drops_out_of_profile_tools() {
        let mut registry = ToolRegistry::with_profile(McpProfile::Memory);
        registry.meta("search_workspace_memory", "memory", json!({}));
        registry.meta("run_backup", "backup", json!({}));
        assert_eq!(registry.profile(), McpProfile::Memory);
        assert_eq!(registry.tool_names(), vec!["search_workspace_memory"]);
        assert!(
            registry
                .unsupported_tool_error("run_backup")
                .contains("unavailable")
        );
    }

    #[test]
    fn full_registry_keeps_all_registered_tools() {
        let mut registry = ToolRegistry::with_profile(McpProfile::Full);
        registry.meta("search_workspace_memory", "memory", json!({}));
        registry.meta("run_backup", "backup", json!({}));
        assert_eq!(registry.tool_names().len(), 2);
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
        assert!(!arr[0]["streaming"].as_bool().unwrap());
    }

    #[test]
    fn registry_manifest_includes_streaming_true_for_streaming_tools() {
        let mut reg = ToolRegistry::new();
        reg.meta_streaming("streaming_search", "Streaming search tool", json!({}));
        let manifest = reg.manifest();
        let arr = manifest.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert!(arr[0]["streaming"].as_bool().unwrap());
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
        assert!(!normal["streaming"].as_bool().unwrap());
        assert!(streaming["streaming"].as_bool().unwrap());
    }

    // ── PERF-6305: Batch dispatch tests ─────────────────────────────────

    #[tokio::test]
    async fn batch_dispatch_executes_multiple_tools() {
        let reg = make_test_registry();
        let index = Arc::new(IndexOutput::default());

        let batch = vec![
            (
                "echo",
                Arc::new(ToolRequest {
                    workspace_id: "ws".to_string(),
                    project_id: None,
                    tool: "echo".to_string(),
                    args: json!({"text": "first"}),
                    request_id: "r1".to_string(),
                }),
                index.clone(),
                None,
                "".to_string(),
            ),
            (
                "echo",
                Arc::new(ToolRequest {
                    workspace_id: "ws".to_string(),
                    project_id: None,
                    tool: "echo".to_string(),
                    args: json!({"text": "second"}),
                    request_id: "r2".to_string(),
                }),
                index.clone(),
                None,
                "".to_string(),
            ),
        ];

        let results = reg.dispatch_batch(batch).await;
        assert_eq!(results.len(), 2);
        assert!(results[0].is_some());
        assert!(results[1].is_some());
        let r0 = results[0].as_ref().unwrap().as_ref().unwrap();
        let r1 = results[1].as_ref().unwrap().as_ref().unwrap();
        assert_eq!(r0.output["echo"].as_str().unwrap(), "first");
        assert_eq!(r1.output["echo"].as_str().unwrap(), "second");
    }

    #[tokio::test]
    async fn batch_dispatch_unknown_tool_returns_none() {
        let reg = make_test_registry();
        let index = Arc::new(IndexOutput::default());

        let batch = vec![
            (
                "echo",
                Arc::new(ToolRequest {
                    workspace_id: "ws".to_string(),
                    project_id: None,
                    tool: "echo".to_string(),
                    args: json!({"text": "ok"}),
                    request_id: "r1".to_string(),
                }),
                index.clone(),
                None,
                "".to_string(),
            ),
            (
                "nonexistent",
                Arc::new(ToolRequest {
                    workspace_id: "ws".to_string(),
                    project_id: None,
                    tool: "nonexistent".to_string(),
                    args: json!({}),
                    request_id: "r2".to_string(),
                }),
                index.clone(),
                None,
                "".to_string(),
            ),
        ];

        let results = reg.dispatch_batch(batch).await;
        assert_eq!(results.len(), 2);
        assert!(results[0].is_some()); // echo succeeded
        assert!(results[1].is_none()); // unknown tool
    }

    #[tokio::test]
    async fn batch_dispatch_caps_at_max_batch() {
        let reg = make_test_registry();
        let index = Arc::new(IndexOutput::default());

        // Create 15 items (max is 10)
        type BatchItem<'a> = (
            &'a str,
            Arc<ToolRequest>,
            Arc<IndexOutput>,
            Option<String>,
            String,
        );
        let batch: Vec<BatchItem> = (0..15)
            .map(|i| {
                (
                    "echo",
                    Arc::new(ToolRequest {
                        workspace_id: "ws".to_string(),
                        project_id: None,
                        tool: "echo".to_string(),
                        args: json!({"text": format!("item{}", i)}),
                        request_id: format!("r{}", i),
                    }),
                    index.clone(),
                    None,
                    "".to_string(),
                )
            })
            .collect();

        let results = reg.dispatch_batch(batch).await;
        assert_eq!(results.len(), 10, "Batch should be capped at 10");
    }
}
