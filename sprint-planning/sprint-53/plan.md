# Sprint 53: Performance & Scalability

> **Date:** 2026-07-03
> **Sprint:** 53
> **Theme:** Eliminate all performance bottlenecks blocking concurrent multi-user usage
> **Duration:** 2 weeks
> **Dependencies:** Sprint 52 (Stub Elimination)
> **Status:** ✅ Complete — commit `2ee9b2a`
> **Audit Reference:** Pre-Beta Audit 2026-07-03 — Performance Findings

---

## 1. Executive Summary

The performance audit identified **8 bottlenecks** that prevent the system from handling concurrent users or large workspaces. The most critical are the `Arc<Mutex<AppState>>` that serializes every REST API request, per-request index loading in MCP (no caching), and the `block_in_place` + `block_on` anti-pattern in the gateway MCP bridge that risks runtime deadlock. This sprint introduces connection pooling, in-memory index caching, async MCP bridging, SQLite tuning, and indexer parallelism.

---

## 2. Goals & Objectives

| #   | Goal                    | KPI                          | Audit Gap Addressed     |
| --- | ----------------------- | ---------------------------- | ----------------------- |
| G1  | Concurrent API requests | 100 RPS with <100ms p99      | Mutex bottleneck        |
| G2  | Cached index lookups    | <5ms tool calls (was ~500ms) | Per-request index load  |
| G3  | No blocking in async    | Zero `block_in_place` calls  | Deadlock risk           |
| G4  | Tuned SQLite            | 2x write throughput          | Under-tuned PRAGMAs     |
| G5  | Parallel indexing       | 4x index build speed         | Single-threaded indexer |

---

## 3. Tickets

### UX-5301: Replace `Arc<Mutex<AppState>>` with r2d2 Connection Pool

**Priority:** P0
**Type:** Performance
**Files:**

- `crates/brainiak-api/src/lib.rs`
- `crates/brainiak-api/Cargo.toml`

**Description:**

The REST API serializes every request through a single `Arc<Mutex<AppState>>`. Replace with an r2d2 connection pool so concurrent requests can use separate SQLite connections.

Implementation:

1. Add `r2d2` and `r2d2_sqlite` to `Cargo.toml`:

   ```toml
   [dependencies]
   r2d2 = "0.8"
   r2d2_sqlite = "0.24"
   ```

2. Replace `AppState`:

   ```rust
   pub struct AppState {
       pub pool: r2d2::Pool<r2d2_sqlite::SqliteConnectionManager>,
       pub config: AppConfig,
   }
   ```

3. Configure pool: min 2 connections, max 8, timeout 30s
4. Each handler gets a connection from the pool: `let conn = state.pool.get()?;`
5. Remove all `state.lock().await` patterns — use `conn` directly
6. WAL mode allows concurrent reads, so read handlers don't block each other

**Acceptance Criteria:**

- `r2d2` and `r2d2_sqlite` added to Cargo.toml
- `AppState` uses connection pool instead of `Mutex<Storage>`
- Pool configured with min=2, max=8, timeout=30s
- Concurrent requests don't block each other (benchmark: 100 RPS with <100ms p99)
- All existing tests pass
- Integration test: 10 concurrent workspace list requests complete in <1s

---

### UX-5302: Cache `IndexOutput` Per Workspace with `notify` Invalidation

**Priority:** P0
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/Cargo.toml`

**Description:**

The MCP server loads `IndexOutput` from disk (or rebuilds it) on every tool call. Cache it in memory and invalidate via filesystem watcher.

Implementation:

1. Add `notify` crate (already in workspace Cargo.toml)
2. Create a global `IndexCache`:

   ```rust
   static INDEX_CACHE: OnceLock<RwLock<HashMap<String, Arc<IndexOutput>>>> = OnceLock::new();

   pub fn get_or_load_index(workspace_id: &str, db_path: &str) -> Result<Arc<IndexOutput>> {
       let cache = INDEX_CACHE.get_or_init(|| RwLock::new(HashMap::new()));

       // Try read lock first
       if let Ok(read) = cache.read() {
           if let Some(index) = read.get(workspace_id) {
               return Ok(index.clone());
           }
       }

       // Load from disk or build
       let index = Arc::new(load_or_build_index(workspace_id, db_path)?);

       // Write to cache
       let mut write = cache.write();
       write.insert(workspace_id.to_string(), index.clone());

       Ok(index)
   }
   ```

3. Start a `notify` file watcher per workspace that invalidates the cache entry when files change
4. Debounce file events (500ms) to avoid rapid rebuilds
5. Add `invalidate_index(workspace_id)` function for manual invalidation

**Acceptance Criteria:**

- `IndexOutput` cached in memory per workspace
- File watcher invalidates cache on changes (500ms debounce)
- Tool calls using cached index complete in <5ms (was ~500ms)
- `invalidate_index()` allows manual cache clearing
- Test: cached lookup is 100x faster than disk load
- All existing tests pass

---

### UX-5303: Make `exec_bridged_mcp` Async (Remove `block_in_place`)

**Priority:** P0
**Type:** Performance
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`

**Description:**

The gateway MCP bridge uses `tokio::task::block_in_place(|| Handle::current().block_on(...))` which can deadlock the Tokio runtime under load.

Fix: Make `exec_bridged_mcp` async and simply `await` the MCP handler:

```rust
async fn exec_bridged_mcp(&self, call: &ToolCall, workspace_root: &Path) -> Result<String, ExecutionError> {
    let request = ToolRequest {
        workspace_id: self.workspace_id.clone(),
        project_id: None,
        tool: call.name.clone(),
        args: call.arguments.clone(),
        request_id: uuid::Uuid::new_v4().to_string(),
    };

    let index = brainiak_mcp::get_or_load_index(&self.workspace_id, &self.db_path)
        .map_err(|e| ExecutionError::ExecutionError(e.to_string()))?;

    let response = brainiak_mcp::handle_tool(&request, index)
        .await
        .map_err(|e| ExecutionError::ExecutionError(e.to_string()))?;

    serde_json::to_string_pretty(&response.output)
        .map_err(|e| ExecutionError::ExecutionError(e.to_string()))
}
```

Also update the caller to `.await` the result instead of blocking.

**Acceptance Criteria:**

- Zero `block_in_place` calls in the codebase
- Zero `block_on` calls in the codebase
- `exec_bridged_mcp` is async and awaited
- No deadlock under concurrent load (test: 50 concurrent bridged tool calls)
- All existing tests pass

---

### UX-5304: Add SQLite PRAGMA Tuning

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-storage/src/lib.rs`

**Description:**

Only `PRAGMA journal_mode=WAL` is set. Add performance-critical PRAGMAs:

```rust
fn apply_pragmas(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA cache_size = -64000;  -- 64MB cache
         PRAGMA temp_store = MEMORY;
         PRAGMA mmap_size = 268435456;  -- 256MB memory-mapped I/O
         PRAGMA busy_timeout = 5000;  -- 5 second timeout
         PRAGMA foreign_keys = ON;
         PRAGMA wal_autocheckpoint = 1000;  -- checkpoint every 1000 pages
         PRAGMA optimize;",
    )?;
    Ok(())
}
```

Call `apply_pragmas()` in `Storage::open()` and in every r2d2 connection (via `Customizer`).

**Acceptance Criteria:**

- All 8 PRAGMAs applied on every new connection
- `synchronous = NORMAL` (safe with WAL, 2x faster writes)
- `cache_size = -64000` (64MB page cache)
- `mmap_size = 256MB`
- `busy_timeout = 5000ms`
- Benchmark: 2x write throughput improvement
- All existing tests pass

---

### UX-5305: Parallelize Indexer with Rayon

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-indexer/src/lib.rs`
- `crates/brainiak-indexer/Cargo.toml`

**Description:**

The indexer walks files and computes SHA-256 hashes single-threaded. Parallelize with `rayon`:

1. Add `rayon` to `Cargo.toml`
2. Replace sequential file processing with `par_iter()`:

   ```rust
   use rayon::prelude::*;

   fn index_files_parallel(files: Vec<PathBuf>) -> Vec<FileEntry> {
       files.par_iter()
           .map(|path| {
               let hash = compute_sha256(path)?;
               let symbols = extract_symbols(path)?;
               Ok(FileEntry { path, hash, symbols })
           })
           .collect::<Result<_>>()?
   }
   ```

3. Batch embedding generation (process 32 files per ONNX call)
4. Use `rayon::ThreadPoolBuilder` to limit threads to `num_cpus / 2` (leave cores for API)

**Acceptance Criteria:**

- `rayon` added to Cargo.toml
- File walking and hashing parallelized
- 4x speedup on 8-core machine (benchmark with 1000 files)
- Thread count limited to `num_cpus / 2`
- All existing tests pass

---

### UX-5306: Make MCP stdio Concurrent

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/transport/stdio.rs`

**Description:**

The MCP stdio transport creates a new Tokio runtime per message and processes sequentially. Fix:

1. Create a single Tokio runtime at startup
2. Spawn each incoming JSON-RPC message as a `tokio::spawn` task
3. Use a channel to collect responses in order (if needed) or respond out-of-order (JSON-RPC supports this with request IDs)

```rust
pub fn serve_stdio(base_dir: String) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;

    let stdin = io::stdin();
    let stdout = Arc::new(Mutex::new(io::stdout()));

    for line in stdin.lock().lines() {
        let line = line?;
        let stdout = stdout.clone();
        let base_dir = base_dir.clone();

        runtime.spawn(async move {
            let response = handle_jsonrpc_message(&line, &base_dir).await;
            let mut out = stdout.lock();
            writeln!(out, "{response}").ok();
            out.flush().ok();
        });
    }
    Ok(())
}
```

**Acceptance Criteria:**

- Single Tokio runtime created at startup (not per message)
- Each JSON-RPC message processed as a concurrent task
- Multiple tool calls can execute in parallel
- Responses include correct request IDs (out-of-order is OK per JSON-RPC 2.0)
- Test: 10 concurrent tool calls complete faster than sequential
- All existing tests pass

---

### UX-5307: Add Missing Database Indexes on Hot Tables

**Priority:** P1
**Type:** Performance
**Files:**

- `crates/brainiak-storage/src/migrations.rs` (or equivalent)

**Description:**

The audit found missing indexes on hot tables: `memory_episodes`, `memory_facts`, `memory_raw_events`, `event_memory`, `projects`, `conversations`.

Add indexes:

```sql
CREATE INDEX IF NOT EXISTS idx_memory_episodes_workspace ON memory_episodes(workspace_id);
CREATE INDEX IF NOT EXISTS idx_memory_episodes_ts ON memory_episodes(workspace_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_memory_facts_workspace ON memory_facts(workspace_id);
CREATE INDEX IF NOT EXISTS idx_memory_facts_confidence ON memory_facts(workspace_id, confidence DESC);
CREATE INDEX IF NOT EXISTS idx_memory_raw_events_workspace ON memory_raw_events(workspace_id);
CREATE INDEX IF NOT EXISTS idx_memory_raw_events_ts ON memory_raw_events(workspace_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_event_memory_episode ON event_memory(episode_id);
CREATE INDEX IF NOT EXISTS idx_projects_workspace ON projects(workspace_id);
CREATE INDEX IF NOT EXISTS idx_conversations_workspace ON conversations(workspace_id);
CREATE INDEX IF NOT EXISTS idx_conversations_ts ON conversations(workspace_id, created_at DESC);
```

Add these as a new migration.

**Acceptance Criteria:**

- All 10 indexes created in a new migration
- Indexes cover the most common query patterns (workspace_id + timestamp)
- Benchmark: query latency reduced by 5x on 10k rows
- All existing tests pass

---

### UX-5308: Bound Audit Event Buffer

**Priority:** P2
**Type:** Performance
**Files:**

- `crates/brainiak-storage/src/audit_events.rs`

**Description:**

The in-memory audit event buffer grows unbounded. Add a ring buffer with configurable max size:

```rust
pub struct AuditBuffer {
    events: VecDeque<AuditEvent>,
    max_size: usize,
}

impl AuditBuffer {
    pub fn new(max_size: usize) -> Self {
        Self { events: VecDeque::with_capacity(max_size), max_size }
    }

    pub fn push(&mut self, event: AuditEvent) {
        if self.events.len() >= self.max_size {
            self.events.pop_front(); // drop oldest
        }
        self.events.push_back(event);
    }
}
```

Default max_size: 10,000 events. Flush to SQLite when buffer reaches 80% capacity.

**Acceptance Criteria:**

- `AuditBuffer` with configurable max size (default 10,000)
- Oldest events dropped when buffer is full
- Auto-flush to SQLite at 80% capacity
- Test: buffer never exceeds max_size
- Test: flush writes all buffered events to SQLite
- All existing tests pass

---

## 4. Performance Scorecard

| Metric                       | Before          | Target        |
| ---------------------------- | --------------- | ------------- |
| API concurrent RPS           | ~1 (serialized) | 100+          |
| MCP tool call latency        | ~500ms          | <5ms (cached) |
| Index build (1000 files)     | ~30s            | <8s           |
| SQLite write throughput      | baseline        | 2x            |
| `block_in_place` calls       | 1               | 0             |
| Per-message runtime creation | Yes             | No            |

---

## 5. Acceptance Criteria

- [ ] UX-5301: r2d2 connection pool replaces Mutex<AppState>
- [ ] UX-5302: IndexOutput cached with notify invalidation
- [ ] UX-5303: exec_bridged_mcp is fully async
- [ ] UX-5304: SQLite PRAGMAs applied to all connections
- [ ] UX-5305: Indexer parallelized with rayon
- [ ] UX-5306: MCP stdio processes messages concurrently
- [ ] UX-5307: Database indexes added on hot tables
- [ ] UX-5308: Audit event buffer bounded
- [ ] All existing tests pass
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] `pwsh -File scripts/health-check.ps1` exits 0

---

## 6. Definition of Done

- [ ] UX-5301: r2d2 connection pool
- [ ] UX-5302: Index cache with notify
- [ ] UX-5303: Async MCP bridge
- [ ] UX-5304: SQLite PRAGMA tuning
- [ ] UX-5305: Rayon parallel indexer
- [ ] UX-5306: Concurrent MCP stdio
- [ ] UX-5307: Database indexes
- [ ] UX-5308: Bounded audit buffer
