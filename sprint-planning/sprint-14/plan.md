# Sprint 14 — Modularização MCP: ToolRegistry + Branch-Aware Delta Indexing

> **Date:** 2026-06-10  
> **Sprint:** 14  
> **Theme:** Break the god crate — ToolRegistry, tool module extraction, branch-aware indexing with content-addressable AST nodes  
> **Audit Reference:** `docs/deprecated/audit/architect-audit.md` §1–§6, `docs/deprecated/audit/external-audit/Brainiak_MCP_Roadmap_Priorizado.md` FASE 2.1–2.1.B  
> **Dependencies:** Sprint 18 (brainiak-ast crate must exist for branch-aware AST node hashing)  
> **Status:** Planning

---

## Audit-to-Task Traceability Matrix

| Task | P# | Audit Source | Audit Quote |
|------|-----|-------------|-------------|
| 14.1 | P0 | Architect Audit §1 | *"brainiak-mcp has grown into a monolithic 2,500+ line lib.rs that serves as the de facto system facade"* |
| 14.1 | P0 | External Roadmap FASE 2.1 | *"Partir o lib.rs (com 22 tools alocadas em match patterns) usando uma tipologia de ToolRegistry"* |
| 14.2 | P0 | Architect Audit §3 | *"API surface drift — tool definitions in mcp_tools_manifest() are manually maintained and can diverge from handle_tool()"* |
| 14.3 | P1 | External Roadmap FASE 2.1.B | *"A database SQLite precisa isolar grafos LSIF AST numa hierarquia de schema: (workspace_id, project_id, branch_name)"* |
| 14.3 | P1 | External Roadmap FASE 2.1.B | *"O index não duplica os nodes. O sistema reutiliza blocos AST (Content-Addressable Storage, como o Git faz internamente baseando-se por Hash)"* |
| 14.4 | P1 | Architect Audit §5 | *"AppState contention — Arc<Mutex<AppState>> in REST layer"* |
| 14.5 | P2 | Architect Audit §6 | *"brainiak-tools crate is vestigial — 3 re-exports, zero original code"* |
| 14.6 | P2 | External Roadmap FASE 2.1.B | *"Somente as divergências (deltas) criam nós derivados nas feature-branches"* |

---

## Task 14.1 — ToolRegistry Trait + Tool Module Extraction

**Priority:** P0 — blocks all future MCP extensibility  
**Effort:** Large (3–4 days)  
**Impact:** Closes Architect Audit P0 (god crate), enables Sprint 15 security hardening

### Problem

The Architect Audit states:

> *"brainiak-mcp has grown into a monolithic 2,500+ line `lib.rs` that serves as the de facto system facade. The project faces three critical architectural risks: API surface drift, coordinator-crate bloat, and AppState contention."*  
> — Architect Audit, Executive Summary

The External Roadmap adds:

> *"Partir o `lib.rs` (com 22 tools alocadas em match patterns) usando uma tipologia de `ToolRegistry`."*  
> — Roadmap Priorizado, FASE 2.1

Currently, `handle_tool()` in `crates/brainiak-mcp/src/lib.rs` (line 420) is a single `match request.tool.as_str()` with 22 arms spanning ~2000 lines. Adding a new tool requires editing this monolith, and there is no compile-time guarantee that `mcp_tools_manifest()` (line ~2780) stays in sync with `handle_tool()`.

### Current Code (lines 420–460)

```rust
// crates/brainiak-mcp/src/lib.rs, line 420
pub async fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);

    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());

    let resolved_project_id = match resolve_project_id(
        &db_path,
        &request.workspace_id,
        request.project_id.as_deref(),
        proxy_cwd,
    ) {
        Ok(pid) => pid,
        Err(amb) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "project_ambiguity",
                    "message": amb.error,
                    "available_projects": amb.available_projects,
                    "hint": "Set project_id in the tool request to scope to a specific project."
                }),
            });
        }
    };

    match request.tool.as_str() {
        "prepare_context_pack" => { /* ~120 lines */ }
        "get_workspace_orientation" => { /* ~40 lines */ }
        "find_symbol" => { /* ~25 lines */ }
        "find_file_by_intent" => { /* ~25 lines */ }
        "search_workspace" => { /* ~80 lines */ }
        "get_related_tests" => { /* ~15 lines */ }
        "search_workspace_memory" => { /* ~50 lines */ }
        "search_global_knowledge" => { /* ~30 lines */ }
        "preview_patch" => { /* ~100 lines */ }
        "read_file" => { /* ~50 lines */ }
        "write_file" => { /* ~50 lines */ }
        "apply_patch" => { /* ~80 lines */ }
        "run_health_checks" => { /* ~60 lines */ }
        "run_task" => { /* ~80 lines */ }
        "record_memory_event" => { /* ~100 lines */ }
        "consolidate_memory" => { /* ~80 lines */ }
        "search_conversations" => { /* ~25 lines */ }
        "search_event_memory" => { /* ~30 lines */ }
        "list_subagents" => { /* ~20 lines */ }
        "configure_subagent" => { /* ~40 lines */ }
        "run_doctor" => { /* ~50 lines */ }
        "search_audit_log" => { /* ~30 lines */ }
        "run_backup" => { /* ~40 lines */ }
        "list_backups" => { /* ~10 lines */ }
        "git_status" => { /* ~25 lines */ }
        "list_allowed_tasks" => { /* ~25 lines */ }
        "upsert_memory_event" => { /* ~40 lines */ }
        _ => Err(ToolError::UnknownTool { name: request.tool.clone() }.into()),
    }
}
```

### Target Architecture

```rust
// crates/brainiak-mcp/src/registry.rs — NEW FILE

use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::IndexOutput;
use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

/// Metadata for a single MCP tool — the single source of truth for both
/// the tools/list manifest and the dispatch table.
pub struct ToolDescriptor {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,   // JSON Schema object
    pub handler: fn() -> &'static str, // module identifier for lazy dispatch
}

/// Trait that every tool module must implement.
#[async_trait]
pub trait McpTool: Send + Sync {
    /// The tool name (e.g. "prepare_context_pack").
    fn name(&self) -> &'static str;

    /// Human-readable description for the tools/list manifest.
    fn description(&self) -> &'static str;

    /// JSON Schema for the tool's input parameters.
    fn input_schema(&self) -> Value;

    /// Execute the tool and return a response.
    async fn execute(
        &self,
        request: &ToolRequest,
        index: &IndexOutput,
        ctx: &ToolContext,
    ) -> Result<ToolResponse>;
}

/// Shared context available to all tool handlers — replaces the ad-hoc
/// parameter extraction that currently happens at the top of handle_tool().
pub struct ToolContext {
    pub db_path: String,
    pub resolved_project_id: Option<String>,
    pub proxy_cwd: Option<String>,
    pub base_dir: String,
}

/// The registry that holds all registered tools and provides both
/// dispatch and manifest generation.
pub struct ToolRegistry {
    tools: std::collections::HashMap<&'static str, Box<dyn McpTool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let mut reg = Self { tools: Default::default() };
        // Register all tool modules
        reg.register(crate::tools::context::ContextPackTool);
        reg.register(crate::tools::orientation::WorkspaceOrientationTool);
        reg.register(crate::tools::search::SearchWorkspaceTool);
        reg.register(crate::tools::memory_search::SearchMemoryTool);
        reg.register(crate::tools::memory_event::RecordMemoryEventTool);
        reg.register(crate::tools::memory_event::ConsolidateMemoryTool);
        reg.register(crate::tools::memory_event::UpsertMemoryEventTool);
        reg.register(crate::tools::memory_event::SearchEventMemoryTool);
        reg.register(crate::tools::memory_event::SearchConversationsTool);
        reg.register(crate::tools::memory_event::SearchGlobalKnowledgeTool);
        reg.register(crate::tools::files::ReadFileTool);
        reg.register(crate::tools::files::WriteFileTool);
        reg.register(crate::tools::patch::PreviewPatchTool);
        reg.register(crate::tools::patch::ApplyPatchTool);
        reg.register(crate::tools::health::RunHealthChecksTool);
        reg.register(crate::tools::tasks::RunTaskTool);
        reg.register(crate::tools::tasks::ListAllowedTasksTool);
        reg.register(crate::tools::audit::SearchAuditLogTool);
        reg.register(crate::tools::backup::RunBackupTool);
        reg.register(crate::tools::backup::ListBackupsTool);
        reg.register(crate::tools::git::GitStatusTool);
        reg.register(crate::tools::subagent::ListSubagentsTool);
        reg.register(crate::tools::subagent::ConfigureSubagentTool);
        reg.register(crate::tools::doctor::RunDoctorTool);
        reg
    }

    pub fn register<T: McpTool + 'static>(&mut self, tool: T) {
        self.tools.insert(tool.name(), Box::new(tool));
    }

    /// Dispatch a tool call to the registered handler.
    pub async fn dispatch(
        &self,
        request: &ToolRequest,
        index: &IndexOutput,
        ctx: &ToolContext,
    ) -> Result<ToolResponse> {
        match self.tools.get(request.tool.as_str()) {
            Some(tool) => tool.execute(request, index, ctx).await,
            None => Err(ToolError::UnknownTool { name: request.tool.clone() }.into()),
        }
    }

    /// Generate the tools/list manifest — guaranteed in sync with dispatch.
    pub fn manifest(&self) -> Vec<Value> {
        self.tools.values().map(|t| {
            serde_json::json!({
                "name": t.name(),
                "description": t.description(),
                "inputSchema": t.input_schema(),
            })
        }).collect()
    }
}
```

### Tool Module Example

```rust
// crates/brainiak-mcp/src/tools/context.rs — NEW FILE

use crate::registry::{McpTool, ToolContext};
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::IndexOutput;
use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

pub struct ContextPackTool;

#[async_trait]
impl McpTool for ContextPackTool {
    fn name(&self) -> &'static str { "prepare_context_pack" }

    fn description(&self) -> &'static str {
        "Prepares a context pack for a coding task by extracting the most relevant snippets from the workspace index."
    }

    fn input_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "task": { "type": "string", "description": "Natural-language description of the coding task" },
                "budget": {
                    "type": "object",
                    "properties": {
                        "max_tokens": { "type": "integer", "default": 12000 },
                        "max_files": { "type": "integer", "default": 8 },
                        "max_snippet_lines": { "type": "integer", "default": 80 }
                    }
                },
                "recent_changes": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["task"]
        })
    }

    async fn execute(
        &self,
        request: &ToolRequest,
        index: &IndexOutput,
        ctx: &ToolContext,
    ) -> Result<ToolResponse> {
        // Move the body of the current "prepare_context_pack" match arm here.
        // Replace `&db_path` with `&ctx.db_path`, `resolved_project_id` with
        // `&ctx.resolved_project_id`, etc.
        crate::prepare_context_pack_impl(request, index, ctx.resolved_project_id.as_deref(), &ctx.db_path).await
    }
}
```

### Files to Create

| File | Lines | Purpose |
|------|-------|---------|
| `crates/brainiak-mcp/src/registry.rs` | ~120 | `ToolRegistry`, `McpTool` trait, `ToolContext` |
| `crates/brainiak-mcp/src/tools/mod.rs` | ~30 | Module declarations + re-exports |
| `crates/brainiak-mcp/src/tools/context.rs` | ~150 | `prepare_context_pack` handler |
| `crates/brainiak-mcp/src/tools/orientation.rs` | ~80 | `get_workspace_orientation` handler |
| `crates/brainiak-mcp/src/tools/search.rs` | ~200 | `find_symbol`, `find_file_by_intent`, `search_workspace`, `get_related_tests` |
| `crates/brainiak-mcp/src/tools/memory_search.rs` | ~120 | `search_workspace_memory`, `search_global_knowledge` |
| `crates/brainiak-mcp/src/tools/memory_event.rs` | ~300 | `record_memory_event`, `consolidate_memory`, `upsert_memory_event`, `search_event_memory`, `search_conversations` |
| `crates/brainiak-mcp/src/tools/files.rs` | ~120 | `read_file`, `write_file` |
| `crates/brainiak-mcp/src/tools/patch.rs` | ~200 | `preview_patch`, `apply_patch` + unified diff helpers |
| `crates/brainiak-mcp/src/tools/health.rs` | ~100 | `run_health_checks` |
| `crates/brainiak-mcp/src/tools/tasks.rs` | ~120 | `run_task`, `list_allowed_tasks` |
| `crates/brainiak-mcp/src/tools/audit.rs` | ~60 | `search_audit_log` |
| `crates/brainiak-mcp/src/tools/backup.rs` | ~80 | `run_backup`, `list_backups` |
| `crates/brainiak-mcp/src/tools/git.rs` | ~60 | `git_status` |
| `crates/brainiak-mcp/src/tools/subagent.rs` | ~80 | `list_subagents`, `configure_subagent` |
| `crates/brainiak-mcp/src/tools/doctor.rs` | ~80 | `run_doctor` |

### Files to Modify

| File | Change |
|------|--------|
| `crates/brainiak-mcp/src/lib.rs` | Remove ~2000 lines from `handle_tool()` match arms; replace with `registry.dispatch()`. Remove `mcp_tools_manifest()` function; replace with `registry.manifest()`. Keep: `serve_stdio()`, `serve_stdio_proxy()`, `handle_jsonrpc_message()`, `apply_unified_diff()`, `staging_dir()`, path helpers, `try_embed_query()`. Target: ~300 lines. |
| `crates/brainiak-mcp/Cargo.toml` | Add `async-trait = "0.1"` dependency |

### lib.rs After Refactoring (~300 lines)

```rust
// crates/brainiak-mcp/src/lib.rs — AFTER

pub mod registry;
pub mod tools;

use registry::ToolRegistry;
// ... existing imports for transport, jsonrpc, path helpers ...

lazy_static::lazy_static! {
    static ref TOOL_REGISTRY: ToolRegistry = ToolRegistry::new();
}

// ... path helpers, try_embed_query, staging helpers (unchanged) ...

pub async fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    let db_path = request.args.get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);

    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());

    let resolved_project_id = match resolve_project_id(
        &db_path, &request.workspace_id, request.project_id.as_deref(), proxy_cwd,
    ) {
        Ok(pid) => pid,
        Err(amb) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "project_ambiguity",
                    "message": amb.error,
                    "available_projects": amb.available_projects,
                    "hint": "Set project_id in the tool request to scope to a specific project."
                }),
            });
        }
    };

    let ctx = registry::ToolContext {
        db_path,
        resolved_project_id,
        proxy_cwd: proxy_cwd.map(|s| s.to_string()),
        base_dir: request.args.get("_base_dir")
            .and_then(|v| v.as_str())
            .unwrap_or(".").to_string(),
    };

    TOOL_REGISTRY.dispatch(request, index, &ctx).await
}

fn mcp_tools_manifest() -> Vec<serde_json::Value> {
    TOOL_REGISTRY.manifest()
}
```

### Refs

- [Rust API Guidelines — C-TRAIT](https://rust-lang.github.io/api-guidelines/future-proofing.html#c-trait): "Traits should be designed so that implementors can customize behavior without breaking API"
- [async_trait crate](https://docs.rs/async-trait/latest/async_trait/): Required because Rust doesn't natively support `async fn` in traits (stable since 1.75 with `#[async_trait]` pattern, but `async_trait` macro remains the ecosystem standard for `Send + Sync` bounds)
- [SWE-Agent paper §3.2](https://arxiv.org/abs/2405.15793): Agent-Computer Interface design principle — tools should be self-describing with schemas

---

## Task 14.2 — Manifest-Dispatch Sync Guarantee (Compile-Time)

**Priority:** P0 — eliminates API surface drift  
**Effort:** Small (included in 14.1)  
**Impact:** Closes Architect Audit §3 (API surface drift)

### Problem

The Architect Audit found:

> *"API surface drift — tool definitions in `mcp_tools_manifest()` are manually maintained and can diverge from `handle_tool()`"*  
> — Architect Audit, §3

Currently, `mcp_tools_manifest()` (line ~2780 of `lib.rs`) is a hand-written `Vec<serde_json::json!({...})>` with 22 entries. If a developer adds a tool to `handle_tool()` but forgets to add it to `mcp_tools_manifest()`, the tool is callable but invisible to clients. The reverse (manifest entry without handler) causes a runtime `UnknownTool` error.

### Solution

The `ToolRegistry` from Task 14.1 solves this by construction:

1. **Single source of truth**: Each `McpTool` implementation provides `name()`, `description()`, and `input_schema()`.
2. **`registry.manifest()`** iterates over registered tools — impossible to have a dispatch entry without a manifest entry.
3. **`registry.dispatch()`** returns `ToolError::UnknownTool` for unregistered names — impossible to have a manifest entry without a handler.
4. **Compile-time registration**: Tools are registered in `ToolRegistry::new()` — if a tool module doesn't compile, the registry doesn't compile.

### Verification Test

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_and_dispatch_are_in_sync() {
        let registry = ToolRegistry::new();
        let manifest_names: Vec<&str> = registry.manifest()
            .iter()
            .filter_map(|v| v.get("name").and_then(|n| n.as_str()))
            .collect();

        // Every manifest entry must have a registered handler
        for name in &manifest_names {
            assert!(registry.tools.contains_key(name),
                "Manifest entry '{}' has no registered handler", name);
        }

        // Every registered handler must appear in the manifest
        let manifest_set: std::collections::HashSet<&str> = manifest_names.into_iter().collect();
        for name in registry.tools.keys() {
            assert!(manifest_set.contains(name),
                "Registered tool '{}' is missing from manifest", name);
        }
    }

    #[test]
    fn all_input_schemas_are_valid_json() {
        let registry = ToolRegistry::new();
        for tool in registry.tools.values() {
            let schema = tool.input_schema();
            assert!(schema.is_object(),
                "Tool '{}' has non-object inputSchema", tool.name());
            assert!(schema.get("type").and_then(|v| v.as_str()) == Some("object"),
                "Tool '{}' inputSchema is not type=object", tool.name());
        }
    }
}
```

---

## Task 14.3 — Branch-Aware Delta Indexing with Content-Addressable AST Nodes

**Priority:** P1 — enables multi-branch workflows  
**Effort:** Large (3–4 days)  
**Impact:** Closes External Roadmap FASE 2.1.B, prerequisite for Sprint 13 LSIF/SCIP

### Problem

The External Roadmap states:

> *"A database SQLite precisa isolar grafos LSIF AST numa hierarquia de schema: `(workspace_id, project_id, branch_name)`. Como 99% dos arquivos são iguais entre branches, o index não duplica os nodes. O sistema reutiliza blocos AST (Content-Addressable Storage, como o Git faz internamente baseando-se por Hash). Somente as divergências (deltas) criam nós derivados nas feature-branches."*  
> — Roadmap Priorizado, FASE 2.1.B

Currently, `brainiak-indexer` builds a flat `IndexOutput` with no branch awareness. The `build_index_with_options()` function (line 55 of `crates/brainiak-indexer/src/lib.rs`) walks file trees and produces a single snapshot. When a user switches branches, the entire index is rebuilt from scratch.

### Current Code (lines 55–100 of brainiak-indexer/src/lib.rs)

```rust
pub fn build_index_with_options(roots: &[String], opts: &IndexOptions) -> Result<IndexOutput> {
    let mut output = IndexOutput::default();

    let symbol_re = Regex::new(
        r"^(?:export\s+)?(function|class|const|let|type|interface|fn|struct|enum|impl|pub fn|pub struct|pub enum|pub trait)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )?;
    let import_re_js = Regex::new(r#"^\s*import .* from ['\"]([^'\"]+)['\"]"#)?;
    let use_re_rs = Regex::new(r"^\s*use\s+([a-zA-Z_][a-zA-Z0-9_:]*)")?;

    let mut cached = opts
        .cache_path
        .as_ref()
        .map(load_hash_cache)
        .unwrap_or_default();

    for root in roots {
        let root_path = Path::new(root);
        // ... walks directory, extracts symbols per file ...
    }
    Ok(output)
}
```

The `CachedHashes` struct (line 33) already stores per-file SHA-256 hashes for incremental rebuilds, but there is no branch dimension.

### Target Schema

```sql
-- New tables in brainiak SQLite database

-- Content-addressable AST node storage.
-- Each node is identified by the SHA-256 hash of its content.
-- Multiple branches can reference the same node (deduplication).
CREATE TABLE IF NOT EXISTS ast_nodes (
    content_hash TEXT PRIMARY KEY,     -- SHA-256 of (file_path + node_type + node_text)
    file_path TEXT NOT NULL,
    node_type TEXT NOT NULL,           -- e.g. "function_declaration", "impl_item"
    node_name TEXT,                    -- e.g. "authenticate", "UserController"
    node_text TEXT NOT NULL,           -- full source text of the AST node
    language TEXT NOT NULL,
    start_line INTEGER NOT NULL,
    end_line INTEGER NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Branch-tagged index: which nodes are visible on which branch.
-- This is the "tag" system — nodes are shared, branches just tag them.
CREATE TABLE IF NOT EXISTS branch_index (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    branch_name TEXT NOT NULL,
    content_hash TEXT NOT NULL REFERENCES ast_nodes(content_hash),
    is_delta BOOLEAN NOT NULL DEFAULT 0,  -- true = this node differs from main
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (workspace_id, project_id, branch_name, content_hash)
);

-- Branch metadata: tracks the base branch for delta computation.
CREATE TABLE IF NOT EXISTS branch_meta (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    branch_name TEXT NOT NULL,
    base_branch TEXT NOT NULL DEFAULT 'main',
    last_indexed_at TEXT NOT NULL,
    file_count INTEGER NOT NULL DEFAULT 0,
    node_count INTEGER NOT NULL DEFAULT 0,
    delta_count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (workspace_id, project_id, branch_name)
);
```

### Content-Addressable Node Hashing

```rust
// crates/brainiak-indexer/src/branch.rs — NEW FILE

use sha2::{Digest, Sha256};
use serde::{Deserialize, Serialize};

/// Compute a content-addressable hash for an AST node.
/// The hash covers: file_path + node_type + node_name + node_text.
/// This ensures identical nodes across branches map to the same hash,
/// enabling deduplication.
pub fn node_hash(
    file_path: &str,
    node_type: &str,
    node_name: Option<&str>,
    node_text: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(file_path.as_bytes());
    hasher.update(b"\0");
    hasher.update(node_type.as_bytes());
    hasher.update(b"\0");
    if let Some(name) = node_name {
        hasher.update(name.as_bytes());
        hasher.update(b"\0");
    }
    hasher.update(node_text.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Result of indexing a single branch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchIndexResult {
    pub branch_name: String,
    pub base_branch: String,
    pub total_nodes: usize,
    pub new_nodes: usize,       // nodes not present in base branch
    pub reused_nodes: usize,    // nodes shared with base branch (deduplication win)
    pub delta_nodes: usize,     // nodes that differ from base branch
}

/// Build a branch-aware index. If the branch is 'main', all nodes are
/// stored as base nodes. For feature branches, only deltas (nodes that
/// differ from main) create new entries — the rest reference existing
/// nodes via branch_index tags.
pub fn build_branch_index(
    db_path: &str,
    workspace_id: &str,
    project_id: &str,
    branch_name: &str,
    roots: &[String],
) -> anyhow::Result<BranchIndexResult> {
    let storage = brainiak_storage::Storage::open(db_path)?;

    // Build the flat index first (reuse existing indexer)
    let flat = super::build_index(roots)?;

    let mut total_nodes = 0usize;
    let mut new_nodes = 0usize;
    let mut reused_nodes = 0usize;
    let mut delta_nodes = 0usize;

    // For each symbol, compute content hash and check if it already exists
    for symbol in &flat.symbols {
        let hash = node_hash(&symbol.file, &symbol.kind, Some(&symbol.name), &symbol.name);
        total_nodes += 1;

        // Check if this node already exists in ast_nodes
        let exists = storage.ast_node_exists(&hash)?;

        if !exists {
            // New node — insert into ast_nodes
            storage.insert_ast_node(brainiak_storage::AstNode {
                content_hash: hash.clone(),
                file_path: symbol.file.clone(),
                node_type: symbol.kind.clone(),
                node_name: Some(symbol.name.clone()),
                node_text: symbol.name.clone(), // Will be replaced by tree-sitter extraction in Sprint 13
                language: symbol.kind.clone(),   // Simplified; Sprint 13 adds proper detection
                start_line: symbol.line,
                end_line: symbol.line, // Simplified; Sprint 13 adds proper range
            })?;
            new_nodes += 1;
        } else {
            reused_nodes += 1;
        }

        // Tag this node for the current branch
        let is_delta = if branch_name != "main" {
            // Check if this node differs from the one on main branch
            !storage.node_exists_on_branch(
                workspace_id, project_id, "main", &hash
            )?
        } else {
            false
        };

        if is_delta {
            delta_nodes += 1;
        }

        storage.tag_node_for_branch(
            workspace_id, project_id, branch_name, &hash, is_delta
        )?;
    }

    // Update branch metadata
    storage.upsert_branch_meta(
        workspace_id, project_id, branch_name, "main",
        total_nodes, flat.symbols.len(), delta_nodes,
    )?;

    Ok(BranchIndexResult {
        branch_name: branch_name.to_string(),
        base_branch: "main".to_string(),
        total_nodes,
        new_nodes,
        reused_nodes,
        delta_nodes,
    })
}
```

### Storage Layer Additions

```rust
// crates/brainiak-storage/src/branch_index.rs — NEW FILE

use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::Storage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstNode {
    pub content_hash: String,
    pub file_path: String,
    pub node_type: String,
    pub node_name: Option<String>,
    pub node_text: String,
    pub language: String,
    pub start_line: usize,
    pub end_line: usize,
}

impl Storage {
    pub fn ast_node_exists(&self, content_hash: &str) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM ast_nodes WHERE content_hash = ?1",
            params![content_hash],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn insert_ast_node(&self, node: AstNode) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO ast_nodes (content_hash, file_path, node_type, node_name, node_text, language, start_line, end_line)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![node.content_hash, node.file_path, node.node_type, node.node_name, node.node_text, node.language, node.start_line as i64, node.end_line as i64],
        )?;
        Ok(())
    }

    pub fn node_exists_on_branch(
        &self,
        workspace_id: &str,
        project_id: &str,
        branch_name: &str,
        content_hash: &str,
    ) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM branch_index WHERE workspace_id=?1 AND project_id=?2 AND branch_name=?3 AND content_hash=?4",
            params![workspace_id, project_id, branch_name, content_hash],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn tag_node_for_branch(
        &self,
        workspace_id: &str,
        project_id: &str,
        branch_name: &str,
        content_hash: &str,
        is_delta: bool,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO branch_index (workspace_id, project_id, branch_name, content_hash, is_delta)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![workspace_id, project_id, branch_name, content_hash, is_delta],
        )?;
        Ok(())
    }

    pub fn upsert_branch_meta(
        &self,
        workspace_id: &str,
        project_id: &str,
        branch_name: &str,
        base_branch: &str,
        file_count: usize,
        node_count: usize,
        delta_count: usize,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO branch_meta (workspace_id, project_id, branch_name, base_branch, last_indexed_at, file_count, node_count, delta_count)
             VALUES (?1, ?2, ?3, ?4, datetime('now'), ?5, ?6, ?7)
             ON CONFLICT(workspace_id, project_id, branch_name) DO UPDATE SET
                base_branch=excluded.base_branch,
                last_indexed_at=excluded.last_indexed_at,
                file_count=excluded.file_count,
                node_count=excluded.node_count,
                delta_count=excluded.delta_count",
            params![workspace_id, project_id, branch_name, base_branch, file_count as i64, node_count as i64, delta_count as i64],
        )?;
        Ok(())
    }

    /// Retrieve all AST nodes visible on a specific branch.
    /// This is the primary query for tool handlers like find_symbol
    /// and outline_module.
    pub fn get_branch_nodes(
        &self,
        workspace_id: &str,
        project_id: &str,
        branch_name: &str,
    ) -> Result<Vec<AstNode>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.content_hash, n.file_path, n.node_type, n.node_name, n.node_text, n.language, n.start_line, n.end_line
             FROM ast_nodes n
             INNER JOIN branch_index b ON n.content_hash = b.content_hash
             WHERE b.workspace_id = ?1 AND b.project_id = ?2 AND b.branch_name = ?3
             ORDER BY n.file_path, n.start_line",
        )?;
        let nodes = stmt.query_map(
            params![workspace_id, project_id, branch_name],
            |row| {
                Ok(AstNode {
                    content_hash: row.get(0)?,
                    file_path: row.get(1)?,
                    node_type: row.get(2)?,
                    node_name: row.get(3)?,
                    node_text: row.get(4)?,
                    language: row.get(5)?,
                    start_line: row.get::<_, i64>(6)? as usize,
                    end_line: row.get::<_, i64>(7)? as usize,
                })
            },
        )?.collect::<Result<Vec<_>, _>>()?;
        Ok(nodes)
    }
}
```

### Files to Create

| File | Lines | Purpose |
|------|-------|---------|
| `crates/brainiak-indexer/src/branch.rs` | ~150 | `build_branch_index()`, `node_hash()`, `BranchIndexResult` |
| `crates/brainiak-storage/src/branch_index.rs` | ~200 | `AstNode` struct, `branch_index`/`ast_nodes`/`branch_meta` table CRUD |

### Files to Modify

| File | Change |
|------|--------|
| `crates/brainiak-indexer/src/lib.rs` | Add `pub mod branch;` module declaration |
| `crates/brainiak-storage/src/lib.rs` | Add `pub mod branch_index;` module declaration |
| `crates/brainiak-mcp/src/tools/search.rs` | Add `branch_name` parameter to `find_symbol` and `search_workspace` — when provided, query `get_branch_nodes()` instead of flat `IndexOutput` |

### Refs

- [Git Internals — Content-Addressable Storage](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects): "Git is a content-addressable filesystem. Great. But what does that mean? It means that at the core of Git is a simple key-value data store."
- [SCIP Protocol — Sourcegraph](https://github.com/sourcegraph/scip): "Semantic Code Intelligence Protocol — defines a standard for code intelligence data exchange"
- [Merkle Trees in Version Control](https://en.wikipedia.org/wiki/Merkle_tree): The content-addressable approach is equivalent to a Merkle tree where leaf nodes are AST subtrees identified by hash

---

## Task 14.4 — Fix AppState Contention: Replace Arc<Mutex<AppState>> with RwLock

**Priority:** P1 — concurrent read performance  
**Effort:** Small (half day)  
**Impact:** Closes Architect Audit §5 (AppState contention)

### Problem

The Architect Audit found:

> *"AppState contention — `Arc<Mutex<AppState>>` in REST layer"*  
> — Architect Audit, §5

All reviewers flagged this. The REST API server (`brainiak-api`) uses `Arc<Mutex<AppState>>` which serializes all requests — even concurrent reads that don't mutate state. Under load from multiple MCP proxy instances, this becomes a bottleneck.

### Current Code

```rust
// crates/brainiak-api/src/lib.rs (approximate)
use std::sync::{Arc, Mutex};

pub struct AppState {
    pub storage: brainiak_storage::Storage,
    pub sessions: std::collections::HashMap<String, brainiak_auth::Session>,
    // ... other fields
}

// In the HTTP server setup:
let state = Arc::new(Mutex::new(AppState { ... }));
```

### After

```rust
use std::sync::RwLock;

// Replace Arc<Mutex<AppState>> with Arc<RwLock<AppState>>
let state = Arc::new(RwLock::new(AppState { ... }));

// Read operations (majority of API calls) use read() — concurrent
app.get("/api/v1/workspaces", move |req| {
    let state = state.read().unwrap();  // Multiple readers OK
    // ...
});

// Write operations (session creation, config updates) use write()
app.post("/api/v1/sessions", move |req| {
    let mut state = state.write().unwrap();  // Exclusive writer
    // ...
});
```

### Files to Modify

| File | Change |
|------|--------|
| `crates/brainiak-api/src/lib.rs` | Replace `Mutex<AppState>` with `RwLock<AppState>`, change `.lock()` to `.read()` or `.write()` per endpoint |

### Refs

- [Rust std::sync::RwLock](https://doc.rust-lang.org/std/sync/struct.RwLock.html): "This type of lock allows a number of readers or at most one writer at any point in time"
- [Rust API Guidelines — C-LOCK](https://rust-lang.github.io/api-guidelines/concurrency.html): "Prefer RwLock over Mutex when readers outnumber writers"

---

## Task 14.5 — Remove Vestigial `brainiak-tools` Crate

**Priority:** P2 — dead code elimination  
**Effort:** Small (1 hour)  
**Impact:** Closes Architect Audit §6

### Problem

The Architect Audit found:

> *"brainiak-tools crate is vestigial — 3 re-exports, zero original code"*  
> — Architect Audit, §6

### Current State

```rust
// crates/brainiak-tools/src/lib.rs (entire file)
pub use brainiak_core::*;
pub use brainiak_indexer::*;
pub use brainiak_retrieval::*;
```

This crate adds zero value — it's just 3 wildcard re-exports. Any crate depending on `brainiak-tools` can depend on the three source crates directly.

### Steps

1. Find all crates that depend on `brainiak-tools`:
   ```bash
   grep -r "brainiak-tools" crates/*/Cargo.toml
   ```
2. Replace each `brainiak-tools = { path = "../brainiak-tools" }` dependency with direct dependencies on `brainiak-core`, `brainiak-indexer`, and `brainiak-retrieval` as needed.
3. Update `use brainiak_tools::` imports to use the original crate names.
4. Remove `crates/brainiak-tools/` directory.
5. Remove `"brainiak-tools"` from the workspace `Cargo.toml` members list.

### Files to Modify

| File | Change |
|------|--------|
| `Cargo.toml` | Remove `"crates/brainiak-tools"` from `workspace.members` |
| Any crate with `brainiak-tools` dependency | Replace with direct dependencies |
| `crates/brainiak-tools/` | Delete entire directory |

---

## Task 14.6 — File Watcher for Incremental Re-Indexing

**Priority:** P2 — enables real-time index freshness  
**Effort:** Medium (1–2 days)  
**Impact:** Closes External Roadmap FASE 1.5, prerequisite for Sprint 13 AST incremental parsing

### Problem

The External Roadmap states:

> *"Substituir a re-indexação de workspace 'all-or-nothing'. O Brainiak deve usar um filesystem watcher (crate `notify`). A beleza da Árvore de Sintaxe (tree-sitter) é que ela tem parsing incremental em milissegundos. O Brainiak apenas invalida e reconstrói o nó do índice AST e SCIP exato que sofreu a modificação."*  
> — Roadmap Priorizado, FASE 1.5

Currently, the index is built once on startup (`load_index_for_workspace()` in `lib.rs` line ~2620) and never updated until the server restarts. If a user edits a file, the index is stale.

### Target Architecture

```rust
// crates/brainiak-indexer/src/watcher.rs — NEW FILE

use anyhow::Result;
use notify::{RecommendedWatcher, RecursiveMode, Event, EventKind, Config};
use std::path::PathBuf;
use std::sync::mpsc;

/// A filesystem watcher that triggers incremental re-indexing when
/// source files change. Uses the `notify` crate for cross-platform
/// file system events.
pub struct IndexWatcher {
    watcher: RecommendedWatcher,
    rx: mpsc::Receiver<Event>,
}

impl IndexWatcher {
    /// Start watching the given roots for file changes.
    pub fn new(roots: &[String]) -> Result<Self> {
        let (tx, rx) = mpsc::channel();

        let watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    let _ = tx.send(event);
                }
            },
            Config::default(),
        )?;

        let mut w = Self { watcher, rx };
        for root in roots {
            w.watcher.watch(
                PathBuf::from(root).as_path(),
                RecursiveMode::Recursive,
            )?;
        }
        Ok(w)
    }

    /// Block until a file change event is received, then return
    /// the list of changed file paths.
    pub fn wait_for_changes(&self) -> Vec<String> {
        let mut changed = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            if matches!(event.kind, EventKind::Modify(_)) {
                for path in event.paths {
                    if let Some(s) = path.to_str() {
                        changed.push(s.to_string());
                    }
                }
            }
        }
        changed
    }
}
```

### Integration with MCP Server

```rust
// In crates/brainiak-mcp/src/lib.rs, serve_stdio() function
// After the HTTP backend thread, add a watcher thread:

let watch_roots = /* get workspace roots from storage */;
std::thread::spawn(move || {
    if let Ok(watcher) = brainiak_indexer::IndexWatcher::new(&watch_roots) {
        loop {
            let changed = watcher.wait_for_changes();
            if !changed.is_empty() {
                // Trigger incremental re-index for changed files only
                // (Full integration with brainiak-ast incremental parsing
                // comes in Sprint 13; for now, rebuild flat index)
                eprintln!("brainiak-mcp: {} file(s) changed, re-indexing", changed.len());
                // Signal the index to reload
            }
        }
    }
});
```

### Files to Create

| File | Lines | Purpose |
|------|-------|---------|
| `crates/brainiak-indexer/src/watcher.rs` | ~100 | `IndexWatcher` using `notify` crate |

### Files to Modify

| File | Change |
|------|--------|
| `crates/brainiak-indexer/Cargo.toml` | Add `notify = "7"` dependency |
| `crates/brainiak-indexer/src/lib.rs` | Add `pub mod watcher;` |
| `crates/brainiak-mcp/src/lib.rs` | Start watcher thread in `serve_stdio()` |

### Refs

- [notify crate](https://docs.rs/notify/latest/notify/): "Cross-platform filesystem notification library for Rust"
- [tree-sitter incremental parsing](https://tree-sitter.github.io/tree-sitter/using-parsers/4-incremental-parsing): "If a source file is edited, you can update the tree by passing the old tree and the new text to the parser. The tree will be updated in time proportional to the change size, rather than the tree size."

---

## Health Checks

- [ ] `cargo check --workspace` passes
- [ ] `cargo test --workspace` passes
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] `ToolRegistry::new()` registers exactly 24 tools (current count)
- [ ] `registry.manifest()` produces 24 entries matching `registry.dispatch()` handlers
- [ ] `build_branch_index()` with `branch_name="main"` stores all nodes
- [ ] `build_branch_index()` with `branch_name="feature-x"` reuses ≥90% of main's nodes
- [ ] `Arc<RwLock<AppState>>` compiles and concurrent reads succeed
- [ ] `brainiak-tools` crate removed, all dependents updated
- [ ] `IndexWatcher` detects file changes within 2 seconds

## Success Metrics

| Metric | Target |
|--------|--------|
| `brainiak-mcp/src/lib.rs` line count | ≤300 lines (from ~2800) |
| Tool modules extracted | 16 files in `src/tools/` |
| Manifest-dispatch sync | Guaranteed by `ToolRegistry` (compile-time) |
| Branch index deduplication | ≥90% node reuse for feature branches |
| Concurrent API read throughput | ≥2× improvement (RwLock vs Mutex) |
| Dead code removed | `brainiak-tools` crate eliminated |
| File change detection latency | ≤2 seconds |

