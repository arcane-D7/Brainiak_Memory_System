# Sprint 65 — P1 Operational Scale: Distributed Cache and Snapshots

## Sprint Metadata

| Field                 | Value                                                                                                                                           |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Distributed Cache and Index Snapshots                                                                                                           |
| **Sprint Goal**       | Add optional L3 cache, serializable pipeline templates, index snapshot recovery, metrics export, and shard rebalancing.                         |
| **Duration Estimate** | ~2 weeks                                                                                                                                        |
| **Priority**          | P1                                                                                                                                              |
| **Sprint Type**       | Multi-domain                                                                                                                                    |
| **Primary Owner**     | Platform infrastructure                                                                                                                         |
| **Source**            | [sprint-65/plan.md](plan.md), [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md) |
| **Depends On**        | Sprint 64                                                                                                                                       |
| **Status**            | ✅ Complete — commit `437e280`                                                                                                                  |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

Process-local cache and cold index reconstruction limited multi-process use and startup performance. Pipeline definitions also needed durable templates, and shard distributions could become uneven after file changes.

This sprint delivered optional distributed caching, pipeline composition storage, index snapshots, Prometheus-style metrics, and automatic shard rebalancing. The original plan remains available in `plan.md`.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S65-001 — Add optional distributed cache

| Field                | Value                          |
| -------------------- | ------------------------------ |
| **Ticket ID**        | S65-001                        |
| **Title**            | Add optional distributed cache |
| **Priority**         | P2                             |
| **Type**             | Architecture                   |
| **Estimated Effort** | L                              |
| **Source Finding**   | DIST-6501                      |
| **Status**           | ✅ Complete                    |

#### Context

L1 and L2 cache state was process-local, which limited dashboard, CLI, and gateway coordination. The optional L3 adapter now degrades gracefully when the external cache is unavailable.

#### Acceptance Criteria

- [x] Look up cache entries through L1, L2, L3, and recomputation order.
- [x] Fall back cleanly when the distributed backend is unavailable.
- [x] Track distributed hit and miss statistics.
- [x] Keep the local-only deployment functional.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S65-002 — Persist named pipeline templates

| Field                | Value                            |
| -------------------- | -------------------------------- |
| **Ticket ID**        | S65-002                          |
| **Title**            | Persist named pipeline templates |
| **Priority**         | P2                               |
| **Type**             | Architecture                     |
| **Estimated Effort** | L                                |
| **Source Finding**   | COMP-6502                        |
| **Status**           | ✅ Complete                      |

#### Context

Pipelines were built programmatically and could not be reused as named, serialized definitions. The composition engine now registers, serializes, deserializes, and executes templates.

#### Acceptance Criteria

- [x] Register and retrieve named pipeline templates.
- [x] Substitute template parameters during execution.
- [x] Round-trip pipeline definitions through JSON.
- [x] Preserve step dependency and error semantics.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S65-003 — Add index snapshots

| Field                | Value               |
| -------------------- | ------------------- |
| **Ticket ID**        | S65-003             |
| **Title**            | Add index snapshots |
| **Priority**         | P1                  |
| **Type**             | Performance         |
| **Estimated Effort** | M                   |
| **Source Finding**   | SNAP-6503           |
| **Status**           | ✅ Complete         |

#### Context

Cold startup required rebuilding index state. Snapshot save/load now records versioned metadata and restores a previously persisted index.

#### Acceptance Criteria

- [x] Save serialized index snapshots with metadata.
- [x] Reject incompatible snapshot versions.
- [x] Restore equivalent search results from a valid snapshot.
- [x] Support debounced snapshot creation.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S65-004 — Export runtime metrics

| Field                | Value                  |
| -------------------- | ---------------------- |
| **Ticket ID**        | S65-004                |
| **Title**            | Export runtime metrics |
| **Priority**         | P2                     |
| **Type**             | DevOps                 |
| **Estimated Effort** | M                      |
| **Source Finding**   | METR-6504              |
| **Status**           | ✅ Complete            |

#### Context

Cache and tool execution metrics were only available through internal APIs. The metrics collector now exposes counters and latency histograms in Prometheus-compatible text.

#### Acceptance Criteria

- [x] Export valid Prometheus-style metrics.
- [x] Include cache, pipeline, and tool dispatch counters.
- [x] Track tool latency histograms.
- [x] Update metrics as operations execute.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S65-005 — Rebalance index shards

| Field                | Value                  |
| -------------------- | ---------------------- |
| **Ticket ID**        | S65-005                |
| **Title**            | Rebalance index shards |
| **Priority**         | P2                     |
| **Type**             | Reliability            |
| **Estimated Effort** | M                      |
| **Source Finding**   | REBAL-6505             |
| **Status**           | ✅ Complete            |

#### Context

Incremental file changes could make shard sizes uneven. The shard manager now detects imbalance and redistributes entries while preserving search results.

#### Acceptance Criteria

- [x] Detect configured shard imbalance thresholds.
- [x] Redistribute entries and report before/after statistics.
- [x] Run rebalancing in a cancellable background operation.
- [x] Preserve search consistency after rebalance.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-65): add distributed cache and snapshots (p1)"
```

