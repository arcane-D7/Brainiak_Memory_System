# Sprint 62: Semantic Search & Cross-Crate Reference Graph

> **Date:** 2026-07-08
> **Sprint:** 62
> **Theme:** Deferred items from Sprint 61 — semantic search with embeddings + multi-crate reference graph
> **Duration:** 2 weeks
> **Dependencies:** Sprint 61 (TF-IDF themes, persistent cache, pagination)
> **Status:** ✅ Complete — commit `3a4d402`

---

## 1. Executive Summary

Sprint 61 deferred two advanced features that require deeper infrastructure:

1. **Semantic search with embeddings** — `search_workspace` and `find_file_by_intent` currently use BM25 only. Adding embedding-based cosine similarity and fusing with RRF improves recall for conceptual queries.
2. **Multi-crate reference graph** — `find_symbol_references` only searches within a single workspace index. Cross-crate analysis is needed for Rust workspaces with multiple crates.

This sprint implements both features plus cache warming and tool response streaming.

---

## 2. Goals & Objectives

| #   | Goal                                            | KPI                                      | Audit Gap   |
| --- | ----------------------------------------------- | ---------------------------------------- | ----------- |
| 1   | Semantic search fuses BM25 + embeddings         | Recall@10 improved vs BM25-only          | Enhancement |
| 2   | Cross-crate reference graph for Rust workspaces | Finds references across crate boundaries | Enhancement |
| 3   | Cache warming on startup                        | Hot data loaded in <2s                   | Performance |
| 4   | Tool response streaming support                 | MCP streaming for long-running tools     | Enhancement |

---

## 3. Technical Specs

---

### SEM-6201: Semantic search with embedding fusion

**Files:** `crates/brainiak-mcp/src/tools/search.rs`
**Problem:** `search_workspace` uses BM25 only. Conceptual queries (e.g. "error handling" matching `unwrap_or`) miss because BM25 is lexical.
**Solution:**

1. Compute query embedding using `brainiak_indexer::embed()`.
2. If file_embeddings exist in the index, compute cosine similarity.
3. Fuse BM25 + cosine scores using Reciprocal Rank Fusion (RRF, c=60).
4. Return fused results with `search_method: "hybrid"`.

**Acceptance:**

- [ ] Semantic search returns results BM25 misses
- [ ] Falls back to BM25-only when no embeddings
- [ ] `search_method` field indicates hybrid vs bm25

**Complexity:** M
**Dependencies:** Sprint 61 (embeddings infrastructure)

---

### SEM-6202: Enhanced `find_file_by_intent` with embeddings

**Files:** `crates/brainiak-mcp/src/tools/search.rs`
**Problem:** `find_file_by_intent` uses keyword matching only.
**Solution:**

1. Compute query embedding.
2. If file_embeddings exist, rank by cosine similarity.
3. Fuse with existing keyword score using RRF.

**Acceptance:**

- [ ] Returns semantically related files
- [ ] Falls back to keyword matching when no embeddings

**Complexity:** S
**Dependencies:** SEM-6201

---

### XCR-6203: Cross-crate reference graph

**Files:** `crates/brainiak-graph/src/lib.rs`, `crates/brainiak-indexer/src/lib.rs`
**Problem:** `find_symbol_references` only searches within a single workspace index. In Rust workspaces with multiple crates, references in crate B to symbols in crate A are invisible.
**Solution:**

1. Add `cross_crate_references()` function to brainiak-graph.
2. Scan import_graph across all loaded crate indexes.
3. Match symbols by name across crate boundaries.
4. Return references with `crate` field indicating which crate they belong to.

**Acceptance:**

- [ ] Finds references across crate boundaries
- [ ] Returns crate name for each reference
- [ ] Works with Rust workspace Cargo.toml structure

**Complexity:** L
**Dependencies:** Sprint 18 (import graph)

---

### CACHE-6204: Cache warming on startup

**Files:** `crates/brainiak-mcp/src/kv_cache.rs`
**Problem:** TieredCache L2 (SQLite) exists but is never pre-warmed into L1 on startup.
**Solution:**

1. Add `warm_cache()` method to TieredCache.
2. Load top-N most recently used entries from L2 into L1.
3. Called during MCP server initialization.

**Acceptance:**

- [ ] Top-100 entries loaded into L1 on startup
- [ ] Warming completes in <2s
- [ ] No blocking of tool calls during warming

**Complexity:** S
**Dependencies:** Sprint 61 (CACHE-6106 TieredCache)

---

### STR-6205: Tool response streaming support

**Files:** `crates/brainiak-mcp/src/registry.rs`, `crates/brainiak-mcp/src/tools/search.rs`
**Problem:** All tool responses are synchronous. Long-running searches block the client.
**Solution:**

1. Add `streaming: bool` field to ToolMeta.
2. For streaming tools, return a channel-based response.
3. Implement streaming for `search_workspace` as proof of concept.

**Acceptance:**

- [ ] Streaming flag in tool manifest
- [ ] `search_workspace` supports streaming mode
- [ ] Non-streaming mode still works

**Complexity:** M
**Dependencies:** Sprint 61 (QT-6107 outputSchema)

---

## 4. Story Points

| Ticket     | Points | Priority | Wave |
| ---------- | ------ | -------- | ---- |
| SEM-6201   | 5      | P1       | 1    |
| SEM-6202   | 3      | P2       | 1    |
| XCR-6203   | 5      | P2       | 2    |
| CACHE-6204 | 3      | P1       | 2    |
| STR-6205   | 5      | P2       | 3    |
| **Total**  | **21** |          |      |

---

## 5. What Was Deferred

| Item                      | Reason                                   | Next Action                         |
| ------------------------- | ---------------------------------------- | ----------------------------------- |
| Distributed cache (Redis) | Single-machine is sufficient for now     | Sprint 63: if multi-instance needed |
| HNSW ANN index            | Linear scan sufficient for current scale | Sprint 63: if memory grows          |
| Tool chaining/pipeline    | Needs agent orchestration layer          | Sprint 64                           |
