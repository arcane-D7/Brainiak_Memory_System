# Sprint 65: Distributed Cache, Tool Composition Engine & Index Snapshotting

> **Date:** 2026-07-10
> **Sprint:** 65
> **Theme:** Distributed cache support, pipeline composition engine, index snapshot/restore
> **Duration:** 2 weeks
> **Dependencies:** Sprint 64 (tool composition DSL, index sharding, cache eviction)
> **Status:** ✅ Complete — commit `437e280`

---

## 1. Executive Summary

Sprint 64 added the foundation for tool composition, index sharding, and cache eviction policies. Sprint 65 builds on these with:

1. **Distributed cache** — Redis-backed L3 cache for multi-process scenarios
2. **Pipeline composition engine** — Visual pipeline builder and serialization
3. **Index snapshotting** — Save/restore index state for fast cold starts
4. **Cache metrics dashboard** — Real-time cache hit/miss visualization
5. **Shard rebalancing** — Automatic shard redistribution on file changes

---

## 2. Goals & Objectives

| #   | Goal                                                | KPI                                              | Audit Gap     |
| --- | --------------------------------------------------- | ------------------------------------------------ | ------------- |
| 1   | Redis L3 cache for distributed scenarios            | Cross-process cache hit <1ms                     | Scalability   |
| 2   | Pipeline composition engine with JSON serialization | Pipelines serializable/deserializable            | Enhancement   |
| 3   | Index snapshot save/restore                         | Cold start <500ms with snapshot                  | Performance   |
| 4   | Real-time cache metrics export                      | Prometheus-compatible metrics endpoint           | Observability |
| 5   | Automatic shard rebalancing                         | Shards rebalance within 30s of file count change | Reliability   |

---

## 3. Technical Specs

---

### DIST-6501: Redis-backed L3 distributed cache

**Files:** `crates/brainiak-mcp/src/distributed_cache.rs` (new), `crates/brainiak-mcp/src/kv_cache.rs`
**Problem:** L1 (moka) and L2 (SQLite) are process-local. Multi-process scenarios (dashboard + CLI + gateway) can't share cache.
**Solution:**

1. `DistributedCache` struct wrapping a Redis client (optional dependency)
2. `TieredCache` extended to support optional L3 (Redis)
3. Three-tier lookup: L1 → L2 → L3 → recompute
4. `DistributedCacheStats` with cross-process hit/miss tracking
5. Graceful degradation when Redis is unavailable

**Acceptance:**

- [ ] L3 cache hit returns value <1ms (when Redis is local)
- [ ] Graceful fallback when Redis is unavailable
- [ ] L3 miss falls through to recompute

---

### COMP-6502: Pipeline composition engine

**Files:** `crates/brainiak-mcp/src/pipeline.rs`, `crates/brainiak-mcp/src/pipeline_engine.rs` (new)
**Problem:** Pipelines are built programmatically. No way to serialize/deserialize pipeline definitions.
**Solution:**

1. `PipelineEngine` struct managing named pipeline templates
2. `register_pipeline(name, pipeline)` and `get_pipeline(name)` methods
3. `execute_named(name, params)` resolves templates and executes
4. `to_json()` / `from_json()` for full pipeline serialization
5. `PipelineTemplate` with parameter substitution (not just step outputs)

**Acceptance:**

- [ ] Named pipeline executes with parameter substitution
- [ ] Pipeline serializes to JSON and deserializes correctly
- [ ] Template parameters override default values

---

### SNAP-6503: Index snapshot save/restore

**Files:** `crates/brainiak-indexer/src/snapshot.rs` (new), `crates/brainiak-indexer/src/lib.rs`
**Problem:** Cold start requires full re-indexing. No way to save/restore index state.
**Solution:**

1. `IndexSnapshot` struct with serialized IndexOutput + metadata
2. `save_snapshot(path)` method using bincode serialization
3. `load_snapshot(path)` method with version checking
4. `SnapshotMetadata` with timestamp, file count, index version
5. Automatic snapshot on index changes (debounced)

**Acceptance:**

- [ ] Snapshot saves and loads correctly
- [ ] Loaded snapshot produces same search results
- [ ] Snapshot file is <50% of raw index size (bincode compression)

---

### METR-6504: Real-time cache metrics export

**Files:** `crates/brainiak-mcp/src/metrics.rs` (new), `crates/brainiak-mcp/src/lib.rs`
**Problem:** Cache stats are only accessible programmatically. No Prometheus-compatible endpoint.
**Solution:**

1. `MetricsCollector` struct aggregating all cache stats
2. `export_prometheus()` method returning Prometheus text format
3. `MetricsEndpoint` HTTP handler for `/metrics` path
4. Real-time counters for: cache hits/misses, pipeline executions, tool dispatches
5. Histogram for tool execution latency

**Acceptance:**

- [ ] Prometheus format output is valid
- [ ] All cache stats are exported
- [ ] Metrics update in real-time

---

### REBAL-6505: Automatic shard rebalancing

**Files:** `crates/brainiak-indexer/src/shard.rs`
**Problem:** Shards are static once built. File changes can make shards unbalanced.
**Solution:**

1. `check_rebalance()` method on ShardIndex
2. Threshold: if any shard has 2x the average file count, trigger rebalance
3. `rebalance()` method redistributes files across shards
4. `RebalanceStats` with before/after file distribution
5. Background rebalancing with cancellation

**Acceptance:**

- [ ] Unbalanced shards are detected
- [ ] Rebalance redistributes files evenly
- [ ] Search results are consistent after rebalance

---

## 4. Story Points

| Ticket     | SP     |
| ---------- | ------ |
| DIST-6501  | 5      |
| COMP-6502  | 5      |
| SNAP-6503  | 3      |
| METR-6504  | 3      |
| REBAL-6505 | 3      |
| **Total**  | **19** |
