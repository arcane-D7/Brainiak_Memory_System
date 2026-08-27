# Sprint 46: Performance Critical Fixes

> **Date:** 2026-06-21
> **Sprint:** 46
> **Theme:** Fix 3 critical performance bottlenecks and unify tool schemas
> **Duration:** 2 weeks
> **Dependencies:** Sprint 45 (Critical Security & Bug Fixes)
> **Status:** ✅ Complete — commit `d4cf51b`
> **Audit Reference:** Tool Audit Report — P-1, P-2, P-3, P-4, P-10, P-18, A-1

---

## 1. Executive Summary

The performance audit found that the MCP registry is rebuilt on every tool call, a new SQLite connection with full migration is opened per `Storage::open()`, and `IndexOutput` is deep-cloned per dispatch. Together, these three issues cause an estimated 60-80% overhead per tool call. This sprint fixes all P0 and P1 performance bottlenecks and unifies the `read_file` schema across both registries.

---

## 2. Goals & Objectives

| #   | Goal                                              | KPI                               | Audit Gap Addressed |
| --- | ------------------------------------------------- | --------------------------------- | ------------------- |
| G1  | Cache MCP registry globally                       | Registry built once, not per call | P-1                 |
| G2  | Pool Storage connections                          | No new connection per tool call   | P-2                 |
| G3  | Stop cloning IndexOutput                          | Arc passed without deep clone     | P-3                 |
| G4  | Consolidate Storage opens in prepare_context_pack | 1 connection instead of 4         | P-4                 |
| G5  | Pool/cache Redactor in gateway pipeline           | 1 Redactor per pipeline run       | P-10                |
| G6  | Move sync DB I/O to spawn_blocking                | No async runtime blocking         | P-18                |
| G7  | Unify read_file schema across registries          | Consistent `file_path` parameter  | A-1                 |

---

## 3. Tickets

### UX-4601: Cache MCP Registry Globally with OnceLock

**Priority:** P0
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/src/registry.rs`

**Description:**

`build_registry()` allocates ~30 `Box<dyn Fn>` handler closures, registers all metadata strings, and creates a full `HashMap` on EVERY tool invocation in `handle_tool()`. This adds ~5-15ms latency per call.

Cache the registry using `std::sync::OnceLock`:

```rust
use std::sync::OnceLock;

static REGISTRY: OnceLock<registry::ToolRegistry> = OnceLock::new();

fn get_or_build_registry() -> &'static registry::ToolRegistry {
    REGISTRY.get_or_init(|| build_registry())
}
```

Update `handle_tool()` to use `get_or_build_registry()` instead of calling `build_registry()` each time.

**Acceptance Criteria:**

- Registry is built once on first call, reused thereafter
- `build_registry()` is only called once per process lifetime
- No behavioral change in tool dispatch
- New test: registry is the same instance across multiple calls
- Existing tests pass

---

### UX-4602: Pool Storage Connections

**Priority:** P0
**Type:** Performance
**Files:**

- `crates/brainiak-storage/src/lib.rs`
- `crates/brainiak-storage/src/pool.rs` (new)
- All callers of `Storage::open()`

**Description:**

Each `Storage::open()` opens a new `rusqlite::Connection`, runs PRAGMAs, and executes the entire multi-table `migrate()` (20+ `CREATE TABLE IF NOT EXISTS`). This is called in every tool that touches the database.

Implement a connection pool:

```rust
// crates/brainiak-storage/src/pool.rs
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct StoragePool {
    connections: Mutex<HashMap<String, Arc<Mutex<Storage>>>>,
}

impl StoragePool {
    pub fn new() -> Self {
        Self { connections: Mutex::new(HashMap::new()) }
    }

    pub fn get(&self, db_path: &str) -> Result<Arc<Mutex<Storage>>> {
        let mut map = self.connections.lock().unwrap();
        if let Some(storage) = map.get(db_path) {
            return Ok(storage.clone());
        }
        let storage = Arc::new(Mutex::new(Storage::open(db_path)?));
        map.insert(db_path.to_string(), storage.clone());
        Ok(storage)
    }
}
```

Use a global `StoragePool` (via `OnceLock`) so all tool calls share connections.

**Acceptance Criteria:**

- `Storage::open()` is called once per `db_path`, not per tool call
- Migration runs once per `db_path`, not per connection
- All tools that use Storage get connections from the pool
- New test: multiple tool calls reuse the same connection
- Existing tests pass

---

### UX-4603: Stop Cloning IndexOutput Per Call

**Priority:** P0
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/lib.rs`

**Description:**

`handle_tool()` does `Arc::new(index.clone())` on every tool dispatch. `IndexOutput` contains thousands of file paths, symbols, and import graph entries — cloning it creates a deep copy of 50-100 MB+ per call.

Fix: Pass `Arc<IndexOutput>` directly without cloning:

```rust
// Before:
let index_arc = Arc::new(index.clone());  // Deep clone!

// After:
let index_arc = index;  // Already Arc<IndexOutput>, just move it
```

If the handler signature requires `Arc<IndexOutput>`, ensure the caller passes the existing `Arc` without cloning. The `IndexOutput` should be wrapped in `Arc` at construction time and never cloned.

**Acceptance Criteria:**

- `IndexOutput` is never deep-cloned during tool dispatch
- `Arc<IndexOutput>` is passed by reference/move, not cloned
- No behavioral change in tool results
- Memory usage is significantly reduced per call
- Existing tests pass

---

### UX-4604: Consolidate Storage Opens in `prepare_context_pack`

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/tools/context.rs`

**Description:**

`prepare_context_pack` opens 4 separate Storage connections in one function call:

1. Graph nodes (line 187)
2. Themes (line 213)
3. Projects list (line 336)
4. Policy loading via `load_workspace_policy_from_storage`

Refactor to open Storage once and pass the reference:

```rust
pub async fn prepare_context_pack(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> ToolResponse {
    let storage = Storage::open(db_path)?;  // Open ONCE

    // Pass &storage to all sub-operations
    let graph_nodes = load_graph_nodes(&storage, workspace_id)?;
    let themes = load_themes(&storage, workspace_id)?;
    let projects = storage.list_projects(workspace_id)?;
    let policy = load_workspace_policy(&storage, workspace_id)?;

    // ... rest of function
}
```

**Acceptance Criteria:**

- `prepare_context_pack` opens Storage exactly once (not 4 times)
- All sub-operations receive a `&Storage` reference
- No behavioral change in context pack output
- Existing tests pass

---

### UX-4605: Pool/Cache Redactor in Gateway Pipeline

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/security/redactor.rs`

**Description:**

`Redactor::new()` is called 10+ times across the pipeline (lines 361, 772, 1303, 1863, etc.). The Redactor is stateless and safely reusable.

Create the Redactor once per pipeline run and pass it through:

```rust
pub struct GatewayPipeline {
    // ... existing fields ...
    redactor: Arc<Redactor>,  // Created once, shared
}

impl GatewayPipeline {
    pub fn new(config: &GatewayConfig) -> Self {
        let redactor = Arc::new(Redactor::new(...));
        Self { redactor, ... }
    }
}
```

Replace all `Redactor::new()` calls in the pipeline with `self.redactor.clone()` or `&self.redactor`.

**Acceptance Criteria:**

- `Redactor::new()` is called once per pipeline, not per stage
- All stages use the shared Redactor instance
- No behavioral change in redaction output
- Existing tests pass

---

### UX-4606: Move Sync DB I/O to `spawn_blocking`

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/registry.rs`

**Description:**

All `register_sync` tools wrap synchronous code in `async move { }` without `tokio::task::spawn_blocking`. File I/O and DB operations block the tokio worker thread, starving the async runtime under concurrent load.

Update the `register_sync` wrapper to use `spawn_blocking`:

```rust
pub fn register_sync<F>(&mut self, name: &str, handler: F)
where
    F: Fn(Arc<ToolRequest>, Arc<IndexOutput>, Option<String>, String)
        -> ToolResponse
        + Send
        + Sync
        + 'static,
{
    let handler = Arc::new(handler);
    self.handlers.insert(
        name.to_string(),
        Box::new(move |request, index, project_id, db_path| {
            let handler = handler.clone();
            Box::pin(async move {
                tokio::task::spawn_blocking(move || {
                    handler(request, index, project_id, db_path)
                })
                .await
                .unwrap_or_else(|e| {
                    ToolResponse::error(format!("spawn_blocking failed: {e}"))
                })
            })
        }),
    );
}
```

**Acceptance Criteria:**

- All sync tool handlers run on `spawn_blocking`, not the async runtime
- Async runtime is not blocked by DB/file I/O
- No behavioral change in tool results
- Existing tests pass

---

### UX-4607: Unify `read_file` Schema Across Registries

**Priority:** P1
**Type:** Refactor
**Files:**

- `crates/brainiak-gateway/src/tools/production_registry.rs`
- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/validation.rs`

**Description:**

`read_file` exists in both registries with different parameter names:

- Gateway: `{"path": "string"}`
- MCP: `{"file_path": "string", "offset": int, "limit": int}`

Standardize on the MCP schema (`file_path` with optional `offset`/`limit`):

1. Update gateway `production_registry.rs` tool definition:

```rust
ToolDefinition {
    name: "read_file".into(),
    description: "Read the contents of a workspace file with optional offset and limit.".into(),
    parameters_schema: json!({
        "type": "object",
        "properties": {
            "file_path": {"type": "string", "description": "Relative file path to read"},
            "offset": {"type": "integer", "description": "Starting line offset (default 0)"},
            "limit": {"type": "integer", "description": "Max lines to return (default 100)"}
        },
        "required": ["file_path"]
    }),
    ...
}
```

2. Update gateway `exec_read_file` to accept `file_path` (with backward-compatible fallback to `path`):

```rust
let path_str = args.get("file_path")
    .or_else(|| args.get("path"))  // Backward compat
    .and_then(|v| v.as_str())
    .ok_or_else(|| ExecutionError::ExecutionError("missing 'file_path'".into()))?;

let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(100) as usize;
```

3. Add offset/limit support to gateway `exec_read_file`:

```rust
let content = std::fs::read_to_string(&resolved)?;
let lines: Vec<&str> = content.lines().collect();
let selected: Vec<&str> = lines.iter()
    .skip(offset)
    .take(limit)
    .copied()
    .collect();
let result = selected.join("\n");
```

**Acceptance Criteria:**

- Gateway `read_file` uses `file_path` parameter (with `path` fallback)
- Gateway `read_file` supports `offset` and `limit` parameters
- Both registries use the same parameter names
- Backward compatibility: `path` still works as fallback
- New test: gateway read_file with offset/limit returns correct lines
- New test: gateway read_file with `path` param still works (backward compat)
- Existing tests pass

---

## 4. Acceptance Criteria

```
MCP registry is built once and cached globally.
Storage connections are pooled — no new connection per tool call.
IndexOutput is not deep-cloned per tool dispatch.
prepare_context_pack opens Storage once (not 4 times).
Redactor is created once per pipeline run.
Sync DB I/O runs on spawn_blocking, not async runtime.
read_file uses file_path parameter in both registries with offset/limit support.
All 1000+ existing tests still pass.
Health check: 7/7 gates pass.
Estimated 60-80% reduction in per-tool-call overhead.
```

---

## 5. Definition of Done

- [ ] UX-4601: MCP registry cached with OnceLock
- [ ] UX-4602: Storage connection pool implemented
- [ ] UX-4603: IndexOutput not cloned per call
- [ ] UX-4604: prepare_context_pack uses 1 Storage connection
- [ ] UX-4605: Redactor pooled in gateway pipeline
- [ ] UX-4606: Sync tools use spawn_blocking
- [ ] UX-4607: read_file schema unified across registries
- [ ] All tests pass
- [ ] Health check: 7/7 gates pass
