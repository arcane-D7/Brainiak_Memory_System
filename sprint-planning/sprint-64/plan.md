# Sprint 64: Tool Composition DSL, Index Sharding & Cache Eviction Policy

> **Date:** 2026-07-10
> **Sprint:** 64
> **Theme:** Deferred items from Sprint 63 — tool composition, index sharding, cache eviction
> **Duration:** 2 weeks
> **Dependencies:** Sprint 63 (tool pipeline, ANN, cache monitoring, batch dispatch)
> **Status:** ✅ Complete — commit `137e30b`

---

## 1. Executive Summary

Sprint 63 deferred three items that are now critical for scale:

1. **Tool composition DSL** — Declarative pipeline definitions with conditional branching
2. **Index sharding** — Split large indexes by directory for parallel indexing
3. **Cache eviction policy** — LRU + TTL + size-based eviction with configurable policies

Additionally, this sprint adds pipeline error recovery and cache warming strategies.

---

## 2. Goals & Objectives

| #   | Goal                                            | KPI                                                  | Audit Gap     |
| --- | ----------------------------------------------- | ---------------------------------------------------- | ------------- |
| 1   | Tool composition DSL with conditional branching | 5-step pipeline with conditionals executes correctly | Enhancement   |
| 2   | Index sharding for >10K files                   | Parallel shard indexing 2x faster than single        | Performance   |
| 3   | Configurable cache eviction policies            | LRU/TTL/FIFO selectable per cache tier               | Observability |
| 4   | Pipeline error recovery with retry              | Failed step retries 3x with backoff                  | Reliability   |
| 5   | Cache warming on startup with priority          | Top-N keys warmed in <500ms                          | Performance   |

---

## 3. Technical Specs

---

### DSL-6401: Tool composition DSL with conditional branching

**Files:** `crates/brainiak-mcp/src/pipeline.rs`, `crates/brainiak-mcp/src/lib.rs`
**Problem:** Pipeline (Sprint 63) supports linear dependency chains but not conditional branching.
**Solution:**

1. Add `Condition` enum: `IfOutputContains`, `IfOutputEquals`, `IfStepSucceeded`, `Always`
2. Add `condition` field to `PipelineStep`
3. `execute()` skips steps whose condition evaluates to false
4. Add `on_error` field: `Skip`, `Abort`, `Retry(u32)`
5. Add `PipelineDsl` struct for JSON deserialization of pipeline definitions

**Acceptance:**

- [ ] Conditional branch executes correct path
- [ ] on_error=Retry retries failed steps
- [ ] on_error=Skip continues pipeline
- [ ] on_error=Abort stops pipeline with error

---

### SHARD-6402: Index sharding for large workspaces

**Files:** `crates/brainiak-indexer/src/lib.rs`, `crates/brainiak-indexer/src/shard.rs` (new)
**Problem:** Single index for >10K files causes memory spikes and slow rebuilds.
**Solution:**

1. `ShardConfig` struct: max_files_per_shard (default 5000), shard_dir
2. `ShardIndex` struct: manages multiple `IndexOutput` instances
3. `build_sharded_index()` splits files by directory into shards
4. `search_sharded()` queries all shards and merges results
5. `ShardStats` with per-shard file count and last-updated

**Acceptance:**

- [ ] 15K files split into 3 shards
- [ ] Search returns merged results from all shards
- [ ] Single shard update doesn't rebuild all shards

---

### EVICT-6403: Configurable cache eviction policies

**Files:** `crates/brainiak-mcp/src/kv_cache.rs`
**Problem:** Cache uses moka's default eviction (TinyLFU). No way to select LRU/TTL/FIFO.
**Solution:**

1. `EvictionPolicy` enum: `TinyLfu`, `Lru`, `Ttl(Duration)`, `Fifo`
2. `KvCache::with_eviction_policy()` builder method
3. `EvictionStats` struct: evicted_count, eviction_reasons
4. Track eviction events via moka's eviction listener
5. Expose eviction stats in `CacheStats`

**Acceptance:**

- [ ] LRU policy evicts least-recently-used entries
- [ ] TTL policy evicts expired entries
- [ ] Eviction stats track count and reason

---

### PIPE-6404: Pipeline error recovery with retry

**Files:** `crates/brainiak-mcp/src/pipeline.rs`
**Problem:** Pipeline (Sprint 63) aborts on first error with no recovery.
**Solution:**

1. `RetryPolicy` struct: max_retries (default 3), backoff_ms (default 100)
2. `Pipeline::execute_with_retry()` wraps each step in retry logic
3. Exponential backoff: 100ms, 200ms, 400ms
4. `StepResult` gains `retry_count` and `last_error` fields
5. If all retries exhausted, apply `on_error` policy

**Acceptance:**

- [ ] Transient failure (1 attempt) retries and succeeds
- [ ] Permanent failure exhausts retries and applies on_error
- [ ] Backoff timing is correct (100/200/400ms)

---

### WARM-6405: Cache warming with priority queue

**Files:** `crates/brainiak-mcp/src/kv_cache.rs`, `crates/brainiak-mcp/src/cache.rs`
**Problem:** Cache warming (Sprint 62) loads all recent keys without priority.
**Solution:**

1. `WarmPriority` enum: `Critical`, `High`, `Normal`, `Low`
2. `warm_with_priority()` method: warms critical keys first
3. Priority determined by: access frequency, recency, tool type
4. `WarmStats` struct: warmed_count, skipped_count, elapsed_ms
5. Background warming task with cancellation token

**Acceptance:**

- [ ] Critical keys warmed before normal keys
- [ ] Warming can be cancelled mid-flight
- [ ] WarmStats reports correct counts

---

## 4. Story Points

| Ticket     | SP     |
| ---------- | ------ |
| DSL-6401   | 5      |
| SHARD-6402 | 5      |
| EVICT-6403 | 3      |
| PIPE-6404  | 3      |
| WARM-6405  | 3      |
| **Total**  | **19** |
