# Sprint 66: Tool Schema Validation, Rate Limiting & Cache Prefetch

> **Date:** 2026-07-10
> **Sprint:** 66
> **Theme:** Tool input/output validation, rate limiting, intelligent cache prefetch
> **Duration:** 2 weeks
> **Dependencies:** Sprint 65 (distributed cache, pipeline engine, metrics)
> **Status:** ✅ Complete — commit `fff1109`

---

## 1. Executive Summary

Sprint 65 added distributed cache, pipeline engine, and metrics. Sprint 66 focuses on:

1. **Tool schema validation** — Validate tool inputs against JSON Schema before dispatch
2. **Rate limiting** — Per-tool and per-workspace rate limits with token bucket
3. **Cache prefetch** — Predictive cache warming based on access patterns
4. **Pipeline visualization** — DOT graph export for pipeline debugging
5. **Snapshot compression** — Compress index snapshots with zstd

---

## 2. Goals & Objectives

| #   | Goal                                     | KPI                                     | Audit Gap   |
| --- | ---------------------------------------- | --------------------------------------- | ----------- |
| 1   | JSON Schema validation for tool inputs   | Invalid inputs rejected before dispatch | Quality     |
| 2   | Per-tool rate limiting with token bucket | Burst traffic doesn't overwhelm tools   | Reliability |
| 3   | Predictive cache prefetch                | 50% reduction in cold cache misses      | Performance |
| 4   | Pipeline DOT graph export                | Pipelines visualizable in Graphviz      | Enhancement |
| 5   | Snapshot compression with zstd           | 70% size reduction vs raw bincode       | Performance |

---

## 3. Technical Specs

---

### SCHEMA-6601: Tool schema validation

**Files:** `crates/brainiak-mcp/src/schema_validation.rs` (new), `crates/brainiak-mcp/src/registry.rs`
**Problem:** Tool inputs are not validated against their JSON Schema before dispatch.
**Solution:**

1. `SchemaValidator` struct caching compiled JSON Schemas
2. `validate(tool_name, input) -> Result<()>` method
3. Integration with ToolRegistry: validate before dispatch
4. `ValidationResult` with detailed error messages
5. Support for `required`, `type`, `properties`, `enum` keywords

---

### RATE-6602: Per-tool rate limiting

**Files:** `crates/brainiak-mcp/src/rate_limiter.rs` (new), `crates/brainiak-mcp/src/registry.rs`
**Problem:** No rate limiting — a single client can overwhelm tools.
**Solution:**

1. `TokenBucket` struct with capacity and refill rate
2. `RateLimiter` managing per-tool and per-workspace buckets
3. `RateLimitConfig` with configurable limits per tool
4. `check_rate(tool, workspace) -> bool` method
5. Integration with ToolRegistry dispatch

---

### PREFETCH-6603: Predictive cache prefetch

**Files:** `crates/brainiak-mcp/src/prefetch.rs` (new), `crates/brainiak-mcp/src/kv_cache.rs`
**Problem:** Cache warming is reactive (loads recent keys). No predictive prefetch.
**Solution:**

1. `AccessPattern` struct tracking tool call sequences
2. `PrefetchEngine` analyzing patterns and predicting next accesses
3. `prefetch_next()` method warming predicted keys
4. `PrefetchStats` with prediction accuracy
5. Markov chain model for next-tool prediction

---

### DOT-6604: Pipeline DOT graph export

**Files:** `crates/brainiak-mcp/src/pipeline.rs`
**Problem:** No way to visualize pipeline structure.
**Solution:**

1. `to_dot_graph() -> String` method on Pipeline
2. Nodes for each step with tool name
3. Edges for dependencies
4. Conditional branches marked with dashed edges
5. Color coding for on_error policies

---

### COMP-SNAP-6605: Snapshot compression with zstd

**Files:** `crates/brainiak-indexer/src/snapshot.rs`
**Problem:** Index snapshots use raw bincode without compression.
**Solution:**

1. Add zstd compression to save_snapshot/load_snapshot
2. `CompressionLevel` enum (Fast, Default, Max)
3. `SnapshotMetadata` gains `compression` and `compressed_size` fields
4. Backward compatibility: detect uncompressed snapshots on load

---

## 4. Story Points

| Ticket         | SP     |
| -------------- | ------ |
| SCHEMA-6601    | 5      |
| RATE-6602      | 5      |
| PREFETCH-6603  | 3      |
| DOT-6604       | 3      |
| COMP-SNAP-6605 | 3      |
| **Total**      | **19** |
