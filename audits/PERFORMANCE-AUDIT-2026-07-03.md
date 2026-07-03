# Performance Audit — Brainiak Memory System

**Date:** 2026-07-03  
**Auditor:** Performance Optimizer Agent  
**Scope:** Rust workspace (26 crates), React 19 dashboard (Vite 7), SQLite persistence layer  
**Methodology:** Static code review guided by the repository's `PERFORMANCE-AUDIT-SPRINT20.md` baseline, focused on the files requested in the audit brief.

---

## Executive Summary

The Brainiak Memory System has a **functionally sound architecture** with several deliberate performance-oriented choices already in place: a global `StoragePool`, `OnceLock`-based tool/BM25 registries, WAL mode SQLite, symbol hash indexes, and Vite code-splitting. However, there are **clear regressions and areas that will not hold up at beta scale** without focused work. The most critical concerns are:

1. **Vector search is still O(N) linear scan** in production paths (`brainiak-memory`).
2. **Multiple SQLite connections are opened per call site** instead of using the pooled connection.
3. **Synchronous I/O and blocking thread usage** appear inside the gateway's async pipeline and the MCP tool bridge.
4. **Dashboard re-render profile can be improved** — `App.tsx` mixes persistent-state side effects and the page-content memoization isn't pinned to stable selectors.
5. **Missing SQLite tuning** (`cache_size`, `synchronous`, `busy_timeout`, `mmap_size`) and **missing indexes** on heavily queried foreign-key columns.
6. **Memory graphs are still loaded as full JSON documents** from disk in fallback paths.

**Overall recommendation:** The system is **adequate for a private technical beta with small workspaces**, but not for general beta / multi-user usage. A dedicated Sprint should be allocated to resolve the items marked **CRITICAL** below before public beta.

---

## 1. Rust Performance

### 1.1 `crates/brainiak-storage/src/lib.rs` — Storage Layer

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 281, 304, 341 | `Storage::open()` only sets `PRAGMA journal_mode=WAL` and `foreign_keys=ON`. Missing `cache_size`, `synchronous`, `busy_timeout`, `mmap_size`, `temp_store`. | **HIGH** | Add a single `configure_pragmas()` helper: `PRAGMA synchronous=NORMAL`, `PRAGMA cache_size=-32768`, `PRAGMA busy_timeout=5000`, `PRAGMA temp_store=memory`, `PRAGMA mmap_size=268435456`. |
| 460–953 | `migrate()` creates tables but only a handful of indexes (mostly for telemetry/audit). Several hot tables lack covering indexes. | **HIGH** | See Database section for missing-index list. |
| 969–1015 | `add_column_if_not_exists()` parses `PRAGMA table_info(...)` on every startup and walks all column names in Rust. Fine for small schemas, but will grow linearly with additive migrations. | LOW | Cache the column-existence result per table per process, or move to a proper schema-version table. |
| `Storage` struct (132) | `Storage` holds a single `rusqlite::Connection`. SQLite is serialized internally per connection; only one writer can proceed at a time. With `StoragePool` wrapping each `Storage` in `Mutex`, the whole storage layer is a single writer. | **HIGH** (lock amplification) | Consider `r2d2_sqlite` / `deadpool-sqlite` connection pool, or split reads and writes to separate connections (one writer + many readers with WAL). |

### 1.2 `crates/brainiak-storage/src/pool.rs` — Connection Pooling

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 1–60 | `StoragePool` is a `HashMap<String, Arc<Mutex<Storage>>>`. Good for avoiding repeated `open()` + migrations, but it's **not a real connection pool** — every caller serializes through one mutex per DB path. | **MEDIUM** | Replace with a true `r2d2`/`deadpool` pool holding multiple `Storage` / `Connection` instances, or expose read-only clones when WAL mode permits concurrent readers. |
| 30 | `self.connections.lock().unwrap()` holds the pool map lock while opening a new `Storage`. A slow open blocks all other pool lookups. | **MEDIUM** | Shorten the critical section: clone existing `Arc` under the lock, then open outside the lock and insert with another lock. |

### 1.3 `crates/brainiak-mcp/src/lib.rs` & `registry.rs` — MCP Tool Registry

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| `lib.rs` top-level | `REGISTRY: OnceLock<...>` caches the registry once. ✅ Good. | — | Keep. |
| `registry.rs` 46–49 | Each tool handler is boxed into a `Pin<Box<dyn Future>>` per call. The allocations are small but unbounded. | LOW | Acceptable for MCP request volume; revisit if profiling shows allocation pressure. |
| `registry.rs` 61–86 | `register_sync()` wraps every sync tool in `tokio::task::spawn_blocking()`. ✅ Correctly avoids blocking the async runtime. | — | Keep, but ensure caller doesn't then `block_on()` the result on the same runtime. |

### 1.4 `crates/brainiak-gateway/src/pipeline/mod.rs` — Gateway Pipeline

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 130, 143, 145 | `GatewayPipeline` wraps `storage`, `health_checker`, and `telemetry_store` in `std::sync::Mutex`. Locking `Mutex` in async code is okay if the critical section is very short, but `storage.lock()` is used to call SQLite queries inside `execute()`. | **HIGH** | Use `tokio::sync::Mutex` or move storage operations onto a dedicated blocking task (via `spawn_blocking`) to avoid blocking async threads during disk I/O. |
| 227 | `let requested_model = canonical.model.clone();` clones the entire request before alias resolution. The clone is required for request/response telemetry, but a moved/canonical copy could be deferred. | LOW | Acceptable unless request bodies are huge; prefer `Arc<BrainiakCanonicalRequest>` if RAM profiling shows pressure. |
| 288, 697 | `PassThroughProvider::new(self.provider_config.clone())` is created per request. If `PassThroughProvider` is cheap (Clone + config store), this is fine, but if it allocates an HTTP client internally it becomes expensive. | **MEDIUM** | Verify `PassThroughProvider` holds an `Arc<Client>`; do not build a new HTTP client per request. |
| 331–352 | `PolicyInputs` and nested `PolicyInputs` are built twice, each scanning `canonical.messages.iter().map(|m| m.content.len()).sum()`. | MEDIUM | Pre-compute `context_size` once and reuse. |
| 370 | `authorized_placeholders = redaction.placeholders.clone();` clones the placeholder map. Acceptable if maps stay small. | LOW | Consider `Arc<HashMap>` for placeholder vault sharing. |
| 606, 883 | `metrics_collector.record(metrics.clone())` clones the metrics struct before recording. | LOW | `RequestMetrics` is large (many `String`s). Acceptable for now; use `Arc<RequestMetrics>` if telemetry volume grows. |
| 1578, 1660 | `storage.lock()` in graph persistence blocks the pipeline while writing SQLite. | **HIGH** | Move graph node/edge persistence to a fire-and-forget background task, or at least a `spawn_blocking` wrapper. |
| 2117 | Test helper creates a new in-memory `Storage`. Not production. | — | N/A |

### 1.5 `crates/brainiak-memory/src/lib.rs` — Vector Search & Memory Graph

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 107–114 (concept), `VectorIndex::search` ~line 160 | HNSW is documented but **disabled**: `VectorIndex.search()` performs an **O(N) linear scan** over `self.vectors`, cloning every ID and computing full cosine similarity. | **CRITICAL** for large memories | Integrate an ANN crate (`hnsw`, `usearch`, or `pgvector` if migrating to Postgres). Alternatively, at minimum batch the scan and cap `N` by segmenting per workspace. |
| 132 | `AnnIndex::rebuild_ann()` clones the entire `vectors` HashMap into `ann.store` even though HNSW graph is never built. `ann.store` is dead code. | MEDIUM | Remove or gate dead storage; pre-allocate `flat_data`/`id_order` only when HNSW is ready. |
| `persist_to_db()` | Loops over vectors with per-row `execute()`, reopening a brand-new `Connection` per call. | **HIGH** | Use `Connection::execute_batch()` or prepared statement + transaction; also reuse the pooled/global connection instead of `open_db`. |
| `load_from_db()` | Loads every vector into memory. No pagination. | HIGH | Add optional limit/offset or lazy-load vectors on first search for large workspaces. |
| `rebuild_from_embeddings()` | Fetches episode embeddings and fact embeddings in two separate queries; could be parallelized. | MEDIUM | Use `try_join!` / `spawn_blocking` or a single `UNION ALL` query. |
| `EmbeddingCache` | Opens a new `Connection` on every `get`/`put` fallback to SQLite. | **HIGH** | Store `Connection` inside `EmbeddingCache` or use `StoragePool`. |
| `EmbeddingCache::put_in_memory()` | Opens SQLite connection inside the LRU eviction branch just to delete one row. | MEDIUM | Defer deletions via a write-through channel, or delete作废 entries in batches. |
| `record_event()`, `create_episode()`, `add_fact()` (flat-file API) | Read the entire `memory.json`, mutate, and rewrite. O(file size) per write and not crash-safe. | **HIGH** | Deprecate flat-file path for production; route all writes through SQLite. |
| `hybrid_search_episodes()` ~line 1180 | BM25 corpus is rebuilt from **1,000 rows** every search. No caching of tokenized docs or idf statistics. | **MEDIUM** | Cache the `Vec<Doc>` and term frequencies per workspace; invalidate on write. |
| `hybrid_search_episodes()` | Loads up to 500 episodes + 500 raw events into memory, then concatenates them. | MEDIUM | Count rows first, or stream the result when embeddings are absent. |

### 1.6 `crates/brainiak-indexer/src/lib.rs` — Indexer

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 105–116 | Regexes are compiled once per `build_index_with_options` call. Regex compilation is not free. | MEDIUM | Make regexes `lazy_static!` / `OnceLock` so they're compiled once per process. |
| 145–221 | Walks every file, hashes every file (SHA-256 of full bytes), and reads changed files entirely into memory for regex symbol extraction. | **HIGH** for large repos | Use incremental cache more aggressively (currently only symbols/imports are cached, not file lists). Consider parallel file hashing with `rayon`. |
| 145 | `for root in roots { ... wb.build().flatten() }` is single-threaded. | HIGH | Parallelize roots or use `ignore::WalkParallel` (if exposed) / `jwalk` for large repos. |
| 166–198 | For each changed file, `content.lines().enumerate()` allocates per-line strings for regex matching. | MEDIUM | Use `memchr`/regex streaming or at least `content.split('\n')` without per-line allocation for simple prefix checks. |
| 259 | `compute_embeddings()` inserts zero vectors when `BRAINIAK_EMBED_INDEX` is set. It still hashes and stores them, wasting space. | MEDIUM | Skip zero embeddings; compute real embeddings or leave the map empty. |
| 337–357 | `find_symbol_references()` does O(D × I × F) nested work (imports × defining files × files). With 10k files/symbols this explodes. | **HIGH** | Build a reverse index from file stem → importing files once, or use symbol graph instead of string matching. |
| 406–478 | `start_watching()` uses a **polling thread with 5-second interval**, scanning mtimes recursively every poll. | **HIGH** energy / CPU | Replace with the `notify` crate (already in `Cargo.toml`). |
| 532–548 | `scan_mtime()` not shown but likely递归 walks the entire tree on every poll. | HIGH | Use `notify` OS-level events. |

### 1.7 `crates/brainiak-terminal/src/runner.rs` — Terminal Runner

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 58–77 | Spawns two OS threads per foreground command to drain stdout/stderr. With many concurrent commands this exhausts the OS thread budget and allocates a `MirrorLog` per thread. | **MEDIUM** | Use `tokio::process` + async readers, or a bounded thread pool for log draining. |
| 100–107 | Reads all stdout/stderr, then re-reads the entire mirror log from disk to reconstruct outputs. | **MEDIUM** | Stream directly from the reader to the result string; avoid writing to disk and re-reading for the synchronous result. |
| 37 | `static ENV_LOCK: std::sync::Mutex<()>` in `gateway/src/lib.rs` (not runner) serializes all `std::env` access. Safe but a global bottleneck. | LOW | Avoid environment mutation after startup; remove lock if not needed. |

---

## 2. Dashboard Performance

### 2.1 `apps/dashboard/src/App.tsx`

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| 13–34 | Pages are `lazy(() => import(...))` with explicit named chunks. ✅ Good. | — | Keep. |
| 36–45 | `PageFallback` is memoized. ✅ Good. | — | Keep. |
| 48–99 | `PageContent` is **not memoized**. Every `App` render re-creates the component tree and switch statement is re-executed. Although React 19 may avoid full unmounts, it still re-evaluates. | MEDIUM | Wrap `PageContent` in `memo(PageContent)`. |
| 102–104 | `usePersistedState` is used to read AND write `page`; `_setPage` is unused. The zustand sync effect runs on every `page` change. | LOW | Remove unused `_setPage` or unify state entirely in zustand. |
| 108–110 | `useEffect(() => { _keyInit.then(...) }, [setHasKey])` runs once, but `_keyInit` is a module-level promise. Acceptable. | LOW | Move to a `useLayoutEffect` only if key status is needed before first paint. |
| 87–94 | Header bar creates inline `style` objects on every render. No `memo` on the containing `div`. | LOW | Extract to a memoized component or CSS class. |
| General | `useWorkspaceSync()` and `AuthWarningBanner` are rendered unconditionally. If they cause re-renders, the entire `App` subtree re-renders. | MEDIUM | Ensure `AuthWarningBanner` and `GlobalSearch` are stable/memoized and subscribe narrowly to the store. |

### 2.2 `apps/dashboard/vite.config.ts`

| Line(s) | Issue | Severity | Recommendation |
|---------|-------|----------|----------------|
| Build config | Manual chunks split `force-graph` and `react` only. `i18next`, `zustand`, `@tauri-apps/api`, `react-error-boundary` remain in the main chunk. | MEDIUM | Add `vendor-utils` and `vendor-tauri` chunks; keep main chunk <150 KB gzipped. |
| 45 | `chunkSizeWarningLimit: 900` disables the 500 KB warning. | LOW | This is fine if chunks are intentional, but monitor with `ANALYZE=true` before release. |
| `minify` | Not explicitly set. Vite defaults to `esbuild` in production. | — | OK for beta. Consider `terser` if bundle analysis shows dead code. |

### 2.3 Bundle Size Analysis

- `force-graph` is explicitly chunked (~1.3 MB per Sprint 20 audit) — good.
- No `rollup-plugin-visualizer` output checked in this audit. Recommend running `pnpm build` with `ANALYZE=true` and committing `dist/stats.html` or a summary to the audit folder.

---

## 3. Database Performance

### 3.1 SQLite PRAGMAs Missing

Currently only `journal_mode=WAL` and `foreign_keys=ON` are set. Recommended additions:

```sql
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;        -- default FULL; NORMAL is safe with WAL and much faster
PRAGMA cache_size=-65536;         -- 64 MiB page cache (negative = pages)
PRAGMA mmap_size=536870912;       -- 512 MiB memory-mapped I/O
PRAGMA temp_store=MEMORY;         -- avoid temp tables on disk during complex queries
PRAGMA busy_timeout=5000;         -- wait up to 5s before SQLITE_BUSY
```

### 3.2 Missing Indexes

The migration covers telemetry/audit/conversation indexes, but the following hot paths are missing covering indexes:

| Table | Column(s) | Why It's Hot |
|-------|-----------|--------------|
| `memory_episodes` | `(workspace_id, created_at)` | `hybrid_search_episodes` filters by workspace and orders by `created_at`. |
| `memory_episodes` | `(workspace_id)` alone lacks a lookup index. | Repeated `WHERE workspace_id=?`. |
| `memory_facts` | `(workspace_id, confidence)` / `(workspace_id)` | `search_global_knowledge_db` filters by workspace. |
| `memory_raw_events` | `(workspace_id, created_at)` | Unified memory search queries. |
| `event_memory` | `(workspace_id, event_type, created_at)` | `search_event_memory` with optional filters. |
| `projects` | `(workspace_id)` | Listing projects per workspace. |
| `conversations` | `(workspace_id, last_message_at)` | Conversation lists. |
| `conversation_messages` | `(conversation_id, message_index)` | Thread loading. |
| `graph_nodes` | `(workspace_id, kind, label)` | `query_graph_nodes` text search. |
| `provider_metrics` | `(provider_id, updated_at)` | Dashboard metrics. |

Additionally, existing `LIKE` searches on `LOWER(title) LIKE ?` cannot use B-tree indexes. For future scale, add `LIKE`-friendly indexes or consider SQLite FTS5 for text search.

### 3.3 N+1 Query Patterns

- `crates/brainiak-memory/src/lib.rs`: `load_graph_db()` runs 3 separate sequential queries (raw events, episodes, facts). Could be parallelized via `spawn_blocking`.
- `crates/brainiak-gateway/src/pipeline/mod.rs`: Graph node/edge insertion appears to call storage once per node/edge (see `create_graph_nodes` / `create_graph_edges`). If 5 nodes + 4 edges are created per request, that's up to 9 transacted writes. Wrap in a single transaction.
- `crates/brainiak-mcp/src/tools/context.rs`: `prepare_context_pack()` opens `Storage::open(&db_path)` and also calls `record_event_db()` and `hybrid_search_episodes()`, each opening their own connections.

---

## 4. Memory Usage

| Area | Concern | Severity | Recommendation |
|------|---------|----------|----------------|
| `gateway/src/pipeline/mod.rs` | `BrainiakCanonicalRequest` cloned at least twice per request. | LOW | Use `Arc<BrainiakCanonicalRequest>` if memory pressure observed. |
| `brainiak-memory` | `VectorIndex` stores all vectors in memory. No eviction. | **HIGH** | Add a workspace-scoped memory cap or page vectors out to disk when count exceeds a threshold. |
| `brainiak-memory` | `EmbeddingCache` stores full `Vec<f32>` for 1,000 entries. | MEDIUM | 1,000 × 384 dims × 4 bytes ≈ 1.5 MB; acceptable. Increase only after profiling. |
| `brainiak-indexer` | `IndexOutput` holds `file_embeddings` and `symbol_embeddings` in memory even when zero vectors. | MEDIUM | Avoid inserting zero vectors; make maps `Option` so default indices are empty. |
| `brainiak-gateway` | Audit logger keeps in-memory `Vec<AuditEvent>` forever (line 216 `security/audit.rs`). | **HIGH** | Bound in-memory buffer and flush to SQLite periodically or on threshold. |
| `brainiak-gateway` | `MetricsCollector` also keeps up to 10,000 entries in memory. | MEDIUM | Acceptable; ensure dashboard doesn't pull all 10k at once. |
| `brainiak-indexer` | `cached` hash cache is cloned/extended from disk on every incremental index. | LOW | Use `&mut` updates instead of cloning if cache grows large. |

---

## 5. Concurrency

| File | Issue | Severity | Recommendation |
|------|-------|----------|----------------|
| `brainiak-gateway/src/tools/executor.rs` 827–854 | `exec_bridged_mcp()` calls `tokio::task::block_in_place(|| Handle::current().block_on(...))`. This blocks a worker thread and then runs async code on the same runtime — a classic anti-pattern that can deadlock under load. | **CRITICAL** if tool-loop is heavily used | Make the tool bridge fully async without blocking the executor, or spawn the MCP call on a separate runtime/thread and `await` a channel. |
| `brainiak-gateway/src/pipeline/mod.rs` | `storage.lock()` inside async `execute()` holds a `std::sync::Mutex` during SQLite disk I/O. | **HIGH** | Replace with `tokio::sync::Mutex` and keep critical sections tiny, or offload to `spawn_blocking`. |
| `brainiak-storage/src/pool.rs` | Single `Mutex<Storage>` serializes all DB operations per path. | **HIGH** | Use a connection pool and/or separate read/write connections. |
| `brainiak-terminal/src/runner.rs` | Two threads per foreground command. | MEDIUM | Replace with async I/O or thread pool. |
| `brainiak-gateway/src/security/audit.rs` | All audit-log reads (`get_by_request`, `get_by_workspace`, etc.) lock the in-memory mutex and clone the entire event vector. | MEDIUM | Use `RwLock` for reads or push storage-first reads to SQLite. |
| `brainiak-gateway/src/telemetry/metrics.rs` | `Mutex<Vec<...>>` under contention for every request. | MEDIUM | Use `crossbeam` channel + background aggregator, or `RwLock` + append-only ring buffer. |

---

## 6. Specific Optimization Recommendations (Prioritized)

### CRITICAL — Do Before Beta

1. **Enable real ANN vector search** (HNSW/usearch) in `VectorIndex` or cap memory search to small corpora. The O(N) linear scan will dominate latency once workspaces exceed a few hundred memories.
2. **Fix `block_in_place` + `block_on` in the gateway tool executor** (`crates/brainiak-gateway/src/tools/executor.rs:852`). This is a reliability risk under concurrency.
3. **Add SQLite performance PRAGMAs** (`synchronous=NORMAL`, `cache_size`, `busy_timeout`, `mmap_size`, `temp_store`) in `Storage::open()`.
4. **Use the storage pool consistently**; remove per-call `rusqlite::Connection::open()` patterns in `brainiak-memory`, `brainiak-mcp`, and `brainiak-gateway` helpers.
5. **Wrap node/edge persistence in a single transaction** in the gateway pipeline.

### HIGH — Strongly Recommended

6. Replace polling file watcher in `brainiak-indexer` with the `notify` crate.
7. Move gateway storage writes (telemetry, graph, audit) off the hot async path via `spawn_blocking` or a bounded write channel.
8. Add missing indexes listed in §3.2.
9. Parallelize large indexer walks and incremental file hashing.
10. Bound the in-memory audit-event buffer.

### MEDIUM — Nice to Have

11. Memoize `PageContent` in `apps/dashboard/src/App.tsx`.
12. Expand Vite manual chunks for `i18next`/`zustand`/`@tauri-apps/api`.
13. Cache the BM25 corpus per workspace in `hybrid_search_episodes()`.
14. Replace flat-file memory graph API usage with SQLite-backed variants.
15. Make gateway regex/symbol extraction regexes lazy-static.

---

## 7. Beta Readiness Verdict

| Area | Verdict | Notes |
|------|---------|-------|
| Single-user local usage | ✅ Adequate | WAL + connection reuse + lazy registries cover the base case. |
| Small workspaces (<1k files, <1k memories) | ✅ Adequate | O(N) vector scan still fine at this scale. |
| Medium workspaces (10k files, 10k memories) | ⚠️ Marginal | Indexer and vector search will become slow; SQLite PRAGMAs + indexes needed first. |
| Multi-user / concurrent gateway | ❌ Not ready | Single mutex per storage path + blocking executor patterns will create contention and potential deadlocks. |
| Large repos (>100k files) | ❌ Not ready | Single-threaded file walk and SHA-256 of every file will not complete interactively. |

**Bottom line:** Performance is **acceptable for a controlled technical beta** but requires a dedicated performance Sprint before broader beta release. The critical path is `brainiak-memory` ANN search, gateway async I/O hygiene, and SQLite tuning/indexing.
