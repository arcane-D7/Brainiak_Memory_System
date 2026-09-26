# Sprint 72 — P1 Retrieval Integration: Index Manager and Vector Isolation

## Sprint Metadata

| Field                 | Value                                                                                                                                              |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Index Manager and Vector-Space Integration                                                                                                         |
| **Sprint Goal**       | Make one authoritative index lifecycle consume the configured embedding role and persist ANN generations without rebuilding HNSW during queries.   |
| **Duration Estimate** | ~2 weeks                                                                                                                                           |
| **Priority**          | P1                                                                                                                                                 |
| **Sprint Type**       | Performance                                                                                                                                        |
| **Primary Owner**     | Indexing and retrieval platform                                                                                                                    |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 4.5, 6, and 12 Phase 6 |
| **Depends On**        | Sprint 69 and Sprint 70                                                                                                                            |
| **Status**            | ✅ Complete                                                                                                                                            |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

`brainiak-memory/src/lib.rs` currently exposes `VectorIndex` and `rebuild_ann`, while `brainiak-mcp/src/tools/search.rs` rebuilds vector state in selected search paths. The indexer also retains a deterministic `embed()` path at `crates/brainiak-indexer/src/lib.rs:1071`, so the configured model role is not yet authoritative for file and symbol retrieval.

This sprint unifies watcher, deltas, embedding jobs, vector manifests, ANN generations, cache invalidation, and search reads under `IndexManager`. It keeps exact and BM25 fallback paths, but prevents mixed models and moves ANN construction off the query path.

## Execution Summary

- **S72-001:** Added the workspace-scoped `IndexManager` as the authoritative `Arc<IndexOutput>` lifecycle for MCP, REST, CLI, and application-service indexing. It owns watcher queues, revisions, freshness state, atomic snapshots, incremental deltas, restart reconciliation, graph update state, and derived-cache invalidation hooks.
- **S72-002:** Routed provider-backed file, symbol, and query indexing through `EmbeddingEngine` and the configured embedding role, with native-installed, remote, and explicit Python compatibility paths. Feature hashing remains labelled as `offline_fallback`, and incompatible manifests are rejected.
- **S72-003:** Added an asynchronous ANN generation worker, atomic generation artifacts and pointers, persisted HNSW graph files, restart loading without query-time rebuilds, tombstones, rollback preservation, crash-artifact fail-closed behavior, and exact-versus-ANN recall coverage.
- **S72-004:** Expanded vector-space and cache identities, rejected mixed dimensions and incompatible manifests, added migration jobs with rollback metadata, and made BM25 cache keys sensitive to source hashes, metadata, and vector generation.
- **S72-005:** Added ordered exact/BM25/dense/graph/reranker/context orchestration, bounded selective reranking policies, execution metadata, graph lifecycle status, and a deterministic embedding-only versus embedding-plus-reranker benchmark.
- **Verification:** The final `pwsh -File scripts/health-check.ps1` gate passed before the sprint commit: `1565` Rust tests, zero Clippy warnings, `63` dashboard tests, TSC, and Biome all passed. Benchmark and Tauri gates remain optional and require `-WithBench` and `-WithUI`.

The portable role and persistence contracts are verified. Actual device certification for ONNX/OpenVINO/NPU/GPU and Windows AI remains dependent on target runtime, model, driver, and hardware provisioning under Sprint 71 and Sprint 74.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S72-001 — Create workspace-scoped IndexManager

| Field                | Value                                                     |
| -------------------- | --------------------------------------------------------- |
| **Ticket ID**        | S72-001                                                   |
| **Title**            | Create workspace-scoped IndexManager                      |
| **Priority**         | P1                                                        |
| **Type**             | Architecture                                              |
| **Estimated Effort** | XL                                                        |
| **Source Finding**   | Improvement Plan §6.2 watcher/delta/cache integration gap |
| **Status**           | ✅ Complete                                               |

#### Context

Watcher, mutable index, deltas, snapshots, graph updates, embedding queues, and MCP cache loading are currently distributed across modules. A workspace-scoped manager is needed so MCP, REST, CLI, and dashboard read the same revision.

#### Acceptance Criteria

- [x] Own the authoritative `Arc<IndexOutput>` and index revision per workspace.
- [x] Own watcher guard, changed-file queue, delta writer, and derived-cache invalidation hooks.
- [x] Own graph update.
- [x] Publish freshness, pending-file, last-success, and stale-reason state.
- [x] Reconcile file hashes after event bursts and restart.
- [x] Expose one read path for MCP, REST, CLI, and dashboard status/read operations.
- [x] Add edit-to-new-revision end-to-end tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S72-002 — Replace hardcoded embedding generation with role selection

| Field                | Value                                                          |
| -------------------- | -------------------------------------------------------------- |
| **Ticket ID**        | S72-002                                                        |
| **Title**            | Replace hardcoded embedding generation with role selection     |
| **Priority**         | P1                                                             |
| **Type**             | Bug Fix                                                        |
| **Estimated Effort** | L                                                              |
| **Source Finding**   | Improvement Plan §4.4 provider-aware file/symbol embedding gap |
| **Status**           | ✅ Complete                                                    |

#### Context

The indexer function at `crates/brainiak-indexer/src/lib.rs:1071` is a deterministic feature-hashing embedding, while provider-aware embedding is used only in selected memory/context flows. File, symbol, query, and memory vectors must use one configured embedding role.

#### Acceptance Criteria

- [x] Route file and symbol document vectors through the configured embedding role, including native-installed, remote, and explicit fallback paths.
- [x] Use the same role and manifest to generate query vectors.
- [x] Keep feature hashing only as an explicit offline fallback.
- [x] Report which provider/model generated every index generation.
- [x] Reject a query when its manifest is incompatible with the active index.
- [x] Add integration coverage for native, remote, and fallback embedding roles, with native runtime failure closing explicitly when the runtime is unavailable.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S72-003 — Persist ANN generations and updates

| Field                | Value                                       |
| -------------------- | ------------------------------------------- |
| **Ticket ID**        | S72-003                                     |
| **Title**            | Persist ANN generations and updates         |
| **Priority**         | P1                                          |
| **Type**             | Performance                                 |
| **Estimated Effort** | L                                           |
| **Source Finding**   | Improvement Plan §6.3 persistent ANN design |
| **Status**           | ✅ Complete                                 |

#### Context

Search code currently creates or rebuilds `VectorIndex` around semantic queries. ANN construction must occur off the query path and be persisted with an atomic generation pointer.

#### Acceptance Criteria

- [x] Build ANN state asynchronously after vector writes or index changes.
- [x] Persist graph, vector metadata, and manifest atomically by generation.
- [x] Apply changed vectors incrementally where supported.
- [x] Preserve deletions as tombstones and filter them during query execution.
- [x] Load a valid ANN generation without rebuilding at query time.
- [x] Add exact-search recall comparison and crash-artifact recovery tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S72-004 — Isolate vector spaces and cache generations

| Field                | Value                                        |
| -------------------- | -------------------------------------------- |
| **Ticket ID**        | S72-004                                      |
| **Title**            | Isolate vector spaces and cache generations  |
| **Priority**         | P1                                           |
| **Type**             | Security                                     |
| **Estimated Effort** | M                                            |
| **Source Finding**   | Improvement Plan §4.5 vector-space isolation |
| **Status**           | ✅ Complete                                  |

#### Context

Qwen3 1024D, Qwen3 512D, Model2Vec 256D, MiniLM 384D, and feature hashing cannot share vector arithmetic or ANN state. Cache keys also need workspace, project, revision, manifest, query, and tool parameters.

#### Acceptance Criteria

- [x] Include provider, model, revision, quantization, dimension, pooling, normalization, and vector-space ID in ANN identity.
- [x] Include workspace, project, index generation, and source content hash in cache identity.
- [x] Reject mixed manifests before search, fusion, or persistence.
- [x] Build a new generation and migration job when model configuration changes.
- [x] Preserve rollback to the previous valid generation.
- [x] Add adversarial tests proving incompatible vectors are never fused.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S72-005 — Add selective reranking to retrieval

| Field                | Value                                               |
| -------------------- | --------------------------------------------------- |
| **Ticket ID**        | S72-005                                             |
| **Title**            | Add selective reranking to retrieval                |
| **Priority**         | P1                                                  |
| **Type**             | Feature                                             |
| **Estimated Effort** | M                                                   |
| **Source Finding**   | Improvement Plan §6.2 candidate and reranker policy |
| **Status**           | ✅ Complete                                         |

#### Context

Reranking should apply to a bounded top-50/top-100 candidate pool only when lexical confidence is low, semantic ambiguity is high, or the active stack explicitly keeps a reranker warm.

#### Acceptance Criteria

- [x] Run exact, BM25, dense, graph, and reranker stages in the documented order.
- [x] Invoke reranking only under the configured policy and candidate limit.
- [x] Preserve embedding-only behavior for minimal and remote-only profiles.
- [x] Report reranker use, latency, model, and role decision in search metadata.
- [x] Add quality and latency comparisons for embedding-only versus embedding-plus-reranker.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-72): integrate model roles with persistent retrieval indexes (p1)"

- S72-001: Create workspace-scoped IndexManager (Improvement Plan §6.2)
- S72-002: Replace hardcoded embedding generation with role selection (Improvement Plan §4.4)
- S72-003: Persist ANN generations and updates (Improvement Plan §6.3)
- S72-004: Isolate vector spaces and cache generations (Improvement Plan §4.5)
- S72-005: Add selective reranking to retrieval (Improvement Plan §6.2)
```

