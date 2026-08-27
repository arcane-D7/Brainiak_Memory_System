# Sprint 63: Tool Pipeline, ANN Integration & Cache Monitoring

> **Date:** 2026-07-08
> **Sprint:** 63
> **Theme:** Deferred items from Sprint 62 — tool chaining, HNSW ANN integration, cache observability
> **Duration:** 2 weeks
> **Dependencies:** Sprint 62 (semantic search, cross-crate refs, cache warming, streaming)
> **Status:** ✅ Complete — commit `0a461b9`

---

## 1. Executive Summary

Sprint 62 deferred three items that are now critical for scale and observability:

1. **Tool chaining/pipeline** — Multi-step tool execution with dependency resolution
2. **HNSW ANN integration** — Connect the existing VectorIndex (HNSW) to search tools
3. **Cache monitoring** — Hit/miss ratios, eviction counts, L2 promotion stats

Additionally, this sprint adds incremental index persistence and batch tool dispatch.

---

## 2. Goals & Objectives

| #   | Goal                                      | KPI                                      | Audit Gap     |
| --- | ----------------------------------------- | ---------------------------------------- | ------------- |
| 1   | Tool pipeline with dependency resolution  | 3-step chain executes in <500ms overhead | Enhancement   |
| 2   | HNSW ANN integrated with search_workspace | O(log N) search for >10K files           | Performance   |
| 3   | Cache statistics and monitoring           | Hit ratio visible in manifest            | Observability |
| 4   | Incremental index persistence             | Delta save <100ms for single file change | Performance   |
| 5   | Batch tool dispatch                       | Parallel execution of independent tools  | Performance   |

---

## 3. Technical Specs

---

### PIPE-6301: Tool pipeline with dependency resolution

**Files:** `crates/brainiak-mcp/src/pipeline.rs` (new), `crates/brainiak-mcp/src/lib.rs`
**Problem:** No way to chain tool calls where step N depends on step N-1's output.
**Solution:**

1. Define `PipelineStep` struct: tool name, input params (with template variables), depends_on.
2. Define `Pipeline` struct: Vec<PipelineStep>, execution order.
3. `execute()` method resolves dependencies, substitutes outputs from prior steps.
4. Returns combined results with per-step status.

**Acceptance:**

- [ ] 3-step pipeline executes correctly
- [ ] Template variable substitution works (e.g. `${step1.result.files[0]}`)
- [ ] Failed step aborts pipeline with error context
- [ ] Independent steps can run in parallel

**Complexity:** L
**Dependencies:** Sprint 62 (STR-6205 streaming)

---

### ANN-6302: HNSW integration with search tools

**Files:** `crates/brainiak-mcp/src/tools/search.rs`, `crates/brainiak-memory/src/lib.rs`
**Problem:** VectorIndex with HNSW exists in brainiak-memory but is not connected to search_workspace.
**Solution:**

1. When file_embeddings exist, build HNSW index via VectorIndex::rebuild_ann().
2. Use VectorIndex::search() for O(log N) semantic ranking instead of linear scan.
3. Fall back to linear scan when HNSW index is not built or vectors < 2.
4. Add `ann_enabled` field to search response metadata.

**Acceptance:**

- [ ] HNSW path used when > 10 files with embeddings
- [ ] Linear fallback for small datasets
- [ ] `ann_enabled` field in response metadata
- [ ] Results consistent with linear scan (within epsilon)

**Complexity:** M
**Dependencies:** Sprint 62 (SEM-6201 semantic search)

---

### CACHE-6303: Cache statistics and monitoring

**Files:** `crates/brainiak-mcp/src/kv_cache.rs`
**Problem:** No visibility into cache hit/miss ratios, eviction counts, or L2 promotion rates.
**Solution:**

1. Add `CacheStats` struct: hits, misses, evictions, l2_promotions, l2_hits.
2. Track atomic counters on get/insert operations.
3. Add `stats()` method to KvCache and TieredCache.
4. Expose via `cache_stats` tool in MCP manifest.

**Acceptance:**

- [ ] Hit/miss ratio tracked for L1 and L2
- [ ] Eviction count available
- [ ] `cache_stats` tool returns JSON with all metrics
- [ ] Stats resettable for testing

**Complexity:** M
**Dependencies:** Sprint 61 (CACHE-6106 TieredCache)

---

### IDX-6304: Incremental index persistence

**Files:** `crates/brainiak-indexer/src/lib.rs`
**Problem:** Index is rebuilt from scratch on every change. For large workspaces (>10K files), this takes seconds.
**Solution:**

1. Track dirty files since last save (via file watcher events).
2. Save only changed file entries to the bincode index file.
3. Merge delta on load: read existing index, apply deltas.
4. Add `save_delta()` and `load_with_delta()` methods.

**Acceptance:**

- [ ] Single file change saves in <100ms
- [ ] Full rebuild still available as fallback
- [ ] Delta format backward-compatible with full index
- [ ] Corruption detection triggers full rebuild

**Complexity:** M
**Dependencies:** Sprint 60 (IDX-6016 incremental indexing)

---

### PERF-6305: Batch tool dispatch

**Files:** `crates/brainiak-mcp/src/registry.rs`
**Problem:** Each tool call requires a separate dispatch. Independent calls cannot be parallelized.
**Solution:**

1. Add `dispatch_batch()` method to ToolRegistry.
2. Accept Vec of (tool_name, request) pairs.
3. Execute independent calls concurrently with tokio::join_all.
4. Return results in order with per-call status.

**Acceptance:**

- [ ] 3 independent tools execute in parallel
- [ ] Results returned in input order
- [ ] Failed tool doesn't block others
- [ ] Batch size limit (default 10)

**Complexity:** S
**Dependencies:** Sprint 62 (STR-6205 streaming)

---

## 4. Story Points

| Ticket     | Points | Priority | Wave |
| ---------- | ------ | -------- | ---- |
| PIPE-6301  | 5      | P1       | 1    |
| ANN-6302   | 3      | P2       | 1    |
| CACHE-6303 | 3      | P1       | 2    |
| IDX-6304   | 5      | P2       | 2    |
| PERF-6305  | 3      | P1       | 3    |
| **Total**  | **19** |          |      |

---

## 5. What Was Deferred

| Item                      | Reason                                                    | Next Action |
| ------------------------- | --------------------------------------------------------- | ----------- |
| Distributed cache (Redis) | Single-machine sufficient; add when multi-instance needed | Sprint 64   |
| Tool composition DSL      | Needs agent orchestration layer                           | Sprint 64   |
| Index sharding            | Not needed until >100K files                              | Sprint 65   |
