# Sprint 60 — P1 MCP Reliability: Persistent Bugs and Incremental Indexing

## Sprint Metadata

| Field                 | Value                                                                                                  |
| --------------------- | ------------------------------------------------------------------------------------------------------ |
| **Sprint Name**       | MCP Reliability and Incremental Indexing                                                               |
| **Sprint Goal**       | Resolve persistent MCP v5 failures and reduce indexing/cache overhead with a unified incremental path. |
| **Duration Estimate** | ~2 weeks                                                                                               |
| **Priority**          | P1                                                                                                     |
| **Sprint Type**       | Multi-domain                                                                                           |
| **Primary Owner**     | MCP platform                                                                                           |
| **Source**            | [sprint-60/plan.md](plan.md), [mcp-tools-test-plan.md](../../audits/deprecated/mcp-tools-test-plan.md)            |
| **Depends On**        | Sprint 59                                                                                              |
| **Status**            | ✅ Complete — commit `9a01096`                                                                         |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The v5 MCP workload still exposed a database-path mismatch, disabled ANN metadata, terminal-session accumulation, legacy profile values, and incomplete output contracts. It also identified the need for incremental indexing and a unified KV cache to control memory and response size.

This sprint implemented the persistent MCP quality and indexing/cache changes recorded in the legacy plan. The normalized tickets below preserve the committed scope without rewriting historical details.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S60-001 — Align memory database paths

| Field                | Value                       |
| -------------------- | --------------------------- |
| **Ticket ID**        | S60-001                     |
| **Title**            | Align memory database paths |
| **Priority**         | P0                          |
| **Type**             | Bug Fix                     |
| **Estimated Effort** | M                           |
| **Source Finding**   | MCP-6001                    |
| **Status**           | ✅ Complete                 |

#### Context

`consolidate_memory` and `search_workspace_memory` could use different SQLite paths, causing records to be written to one database and searched in another. The fix propagated the registry path consistently through MCP memory operations.

#### Acceptance Criteria

- [x] Use one resolved database path for consolidation and search.
- [x] Return consolidated episodes from a subsequent search.
- [x] Add an integration regression for consolidate then search.
- [x] Preserve FTS5 and workspace isolation behavior.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S60-002 — Activate ANN and incremental index state

| Field                | Value                                    |
| -------------------- | ---------------------------------------- |
| **Ticket ID**        | S60-002                                  |
| **Title**            | Activate ANN and incremental index state |
| **Priority**         | P1                                       |
| **Type**             | Performance                              |
| **Estimated Effort** | L                                        |
| **Source Finding**   | MCP-6002 and MCP-6005                    |
| **Status**           | ✅ Complete                              |

#### Context

Semantic search still rebuilt or scanned too much state on each request. The sprint connected the vector index path and incremental index updates while retaining BM25 fallback.

#### Acceptance Criteria

- [x] Report ANN metadata when vector search is available.
- [x] Preserve linear/BM25 fallback for missing or small vector sets.
- [x] Persist or incrementally update index state without corrupting full rebuilds.
- [x] Cover updated-file search and ANN response metadata.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S60-003 — Unify KV cache and bound tool output

| Field                | Value                                |
| -------------------- | ------------------------------------ |
| **Ticket ID**        | S60-003                              |
| **Title**            | Unify KV cache and bound tool output |
| **Priority**         | P1                                   |
| **Type**             | Performance                          |
| **Estimated Effort** | L                                    |
| **Source Finding**   | MCP-6003 and MCP-6007                |
| **Status**           | ✅ Complete                          |

#### Context

Repeated cache paths and unbounded serialization contributed to large MCP responses and memory spikes. The sprint introduced the unified KV cache and response limits.

#### Acceptance Criteria

- [x] Bound file, terminal, and search response sizes.
- [x] Reuse the unified cache for supported MCP paths.
- [x] Preserve pagination and limit parameters.
- [x] Add regression coverage for large output and cache behavior.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S60-004 — Complete persistent-data cleanup and documentation

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S60-004                                            |
| **Title**            | Complete persistent-data cleanup and documentation |
| **Priority**         | P2                                                 |
| **Type**             | Documentation                                      |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | MCP-6004, MCP-6008, and MCP-6009                   |
| **Status**           | ✅ Complete                                        |

#### Context

Legacy profiles, terminal errors, and tool field names remained inconsistent after earlier fixes. The sprint covered migration/cleanup and documented separate installation and response semantics.

#### Acceptance Criteria

- [x] Handle legacy profile values without returning empty objects unexpectedly.
- [x] Return actionable terminal errors.
- [x] Document installation status and standardize patch response fields.
- [x] Add regression tests for legacy and error paths.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-60): improve MCP reliability and indexing (p1)"
```

