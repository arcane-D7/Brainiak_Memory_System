# Sprint 63 — P1 Tool Pipeline: ANN Integration and Cache Monitoring

## Sprint Metadata

| Field                 | Value                                                                                                                                           |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Tool Pipeline and ANN Integration                                                                                                               |
| **Sprint Goal**       | Introduce dependency-aware tool pipelines, connect HNSW search, expose cache metrics, and persist incremental index changes.                    |
| **Duration Estimate** | ~2 weeks                                                                                                                                        |
| **Priority**          | P1                                                                                                                                              |
| **Sprint Type**       | Multi-domain                                                                                                                                    |
| **Primary Owner**     | MCP and indexing platform                                                                                                                       |
| **Source**            | [sprint-63/plan.md](plan.md), [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md) |
| **Depends On**        | Sprint 62                                                                                                                                       |
| **Status**            | ✅ Complete — commit `0a461b9`                                                                                                                  |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

Semantic retrieval existed, but tool calls were still individually dispatched, HNSW was not a persistent query-path capability, and cache behavior was not observable. Index changes also needed a smaller persistence unit than a full rebuild.

This sprint delivered the pipeline engine, ANN integration, cache statistics, incremental index persistence, and batch dispatch. The original implementation record remains in `plan.md`.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S63-001 — Add dependency-aware tool pipelines

| Field                | Value                               |
| -------------------- | ----------------------------------- |
| **Ticket ID**        | S63-001                             |
| **Title**            | Add dependency-aware tool pipelines |
| **Priority**         | P1                                  |
| **Type**             | Architecture                        |
| **Estimated Effort** | L                                   |
| **Source Finding**   | PIPE-6301                           |
| **Status**           | ✅ Complete                         |

#### Context

MCP callers could not express a multi-step operation where later inputs depend on earlier tool output. The pipeline module now resolves dependencies, substitutes values, and reports per-step results.

#### Acceptance Criteria

- [x] Execute a three-step dependency chain.
- [x] Substitute prior step output values into later inputs.
- [x] Abort with step context when a required step fails.
- [x] Execute independent steps in parallel within the configured limit.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S63-002 — Integrate HNSW ANN search

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S63-002                   |
| **Title**            | Integrate HNSW ANN search |
| **Priority**         | P1                        |
| **Type**             | Performance               |
| **Estimated Effort** | M                         |
| **Source Finding**   | ANN-6302                  |
| **Status**           | ✅ Complete               |

#### Context

`VectorIndex` existed in memory but was not connected to workspace search consistently. The search path now uses ANN when vectors are sufficient and reports whether it was enabled.

#### Acceptance Criteria

- [x] Use HNSW for eligible vector collections.
- [x] Fall back to linear search for small or unavailable collections.
- [x] Return ANN metadata in search responses.
- [x] Compare ANN results with linear results in tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S63-003 — Add cache statistics

| Field                | Value                |
| -------------------- | -------------------- |
| **Ticket ID**        | S63-003              |
| **Title**            | Add cache statistics |
| **Priority**         | P1                   |
| **Type**             | Test                 |
| **Estimated Effort** | M                    |
| **Source Finding**   | CACHE-6303           |
| **Status**           | ✅ Complete          |

#### Context

Cache hit, miss, eviction, and L2 promotion behavior was not visible to operators. Atomic counters and a cache statistics tool now expose this state.

#### Acceptance Criteria

- [x] Track L1 and L2 hits and misses.
- [x] Track evictions and promotions.
- [x] Return machine-readable cache statistics.
- [x] Support deterministic reset behavior in tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S63-004 — Persist incremental index deltas

| Field                | Value                            |
| -------------------- | -------------------------------- |
| **Ticket ID**        | S63-004                          |
| **Title**            | Persist incremental index deltas |
| **Priority**         | P2                               |
| **Type**             | Performance                      |
| **Estimated Effort** | M                                |
| **Source Finding**   | IDX-6304                         |
| **Status**           | ✅ Complete                      |

#### Context

Rebuilding the complete index for every changed file was unnecessarily expensive. The indexer now saves and loads changed entries through a delta path with full rebuild fallback.

#### Acceptance Criteria

- [x] Track dirty files since the last persistence operation.
- [x] Save and merge single-file deltas.
- [x] Preserve full rebuild fallback.
- [x] Detect invalid delta state and recover safely.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S63-005 — Add batch tool dispatch

| Field                | Value                   |
| -------------------- | ----------------------- |
| **Ticket ID**        | S63-005                 |
| **Title**            | Add batch tool dispatch |
| **Priority**         | P1                      |
| **Type**             | Performance             |
| **Estimated Effort** | S                       |
| **Source Finding**   | PERF-6305               |
| **Status**           | ✅ Complete             |

#### Context

Independent tool calls incurred serial dispatch overhead. The registry now executes bounded batches concurrently and preserves input order.

#### Acceptance Criteria

- [x] Execute independent tools concurrently.
- [x] Return results in request order.
- [x] Isolate one failed call from other batch results.
- [x] Enforce a configurable batch size limit.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-63): integrate pipelines and ANN search (p1)"
```

