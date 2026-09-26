# Sprint 64 — P1 Composition and Scale: DSL, Shards, and Eviction

## Sprint Metadata

| Field                 | Value                                                                                                                                           |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Composition DSL and Index Scale                                                                                                                 |
| **Sprint Goal**       | Add conditional pipeline composition, scalable index sharding, configurable cache eviction, retry recovery, and priority warming.               |
| **Duration Estimate** | ~2 weeks                                                                                                                                        |
| **Priority**          | P1                                                                                                                                              |
| **Sprint Type**       | Architecture                                                                                                                                    |
| **Primary Owner**     | MCP and indexing platform                                                                                                                       |
| **Source**            | [sprint-64/plan.md](plan.md), [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md) |
| **Depends On**        | Sprint 63                                                                                                                                       |
| **Status**            | ✅ Complete — commit `137e30b`                                                                                                                  |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The linear pipeline and single-index path needed conditional control flow and scale boundaries. Cache behavior also needed explicit policy selection, while transient pipeline failures should not immediately abort useful work.

This sprint delivered the composition DSL, index sharding, eviction policies, retry recovery, and priority-aware cache warming. Detailed historical specifications remain in `plan.md`.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S64-001 — Add conditional pipeline DSL

| Field                | Value                        |
| -------------------- | ---------------------------- |
| **Ticket ID**        | S64-001                      |
| **Title**            | Add conditional pipeline DSL |
| **Priority**         | P1                           |
| **Type**             | Architecture                 |
| **Estimated Effort** | M                            |
| **Source Finding**   | DSL-6401                     |
| **Status**           | ✅ Complete                  |

#### Context

Pipelines supported dependencies but not conditional branches or declarative JSON definitions. The DSL now models conditions and error policies.

#### Acceptance Criteria

- [x] Deserialize pipeline definitions from JSON.
- [x] Evaluate success, equality, containment, and always conditions.
- [x] Support skip, abort, and retry error policies.
- [x] Preserve linear pipeline compatibility.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S64-002 — Add sharded workspace indexes

| Field                | Value                         |
| -------------------- | ----------------------------- |
| **Ticket ID**        | S64-002                       |
| **Title**            | Add sharded workspace indexes |
| **Priority**         | P1                            |
| **Type**             | Performance                   |
| **Estimated Effort** | L                             |
| **Source Finding**   | SHARD-6402                    |
| **Status**           | ✅ Complete                   |

#### Context

Large workspaces could create memory spikes and slow rebuilds with one index. Shard management now groups index data and merges search results.

#### Acceptance Criteria

- [x] Split eligible workspaces into configured shards.
- [x] Query shards and merge ranked results.
- [x] Update an affected shard without rebuilding all shards.
- [x] Return shard counts and update metadata.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S64-003 — Add configurable cache eviction

| Field                | Value                           |
| -------------------- | ------------------------------- |
| **Ticket ID**        | S64-003                         |
| **Title**            | Add configurable cache eviction |
| **Priority**         | P2                              |
| **Type**             | Architecture                    |
| **Estimated Effort** | M                               |
| **Source Finding**   | EVICT-6403                      |
| **Status**           | ✅ Complete                     |

#### Context

The cache used one default policy and did not expose why entries were removed. The implementation added policy selection and eviction statistics.

#### Acceptance Criteria

- [x] Support TinyLFU, LRU, TTL, and FIFO policy definitions.
- [x] Apply the selected policy to cache instances.
- [x] Track eviction count and reason.
- [x] Expose policy behavior through tests and statistics.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S64-004 — Add pipeline retry recovery

| Field                | Value                       |
| -------------------- | --------------------------- |
| **Ticket ID**        | S64-004                     |
| **Title**            | Add pipeline retry recovery |
| **Priority**         | P1                          |
| **Type**             | Reliability                 |
| **Estimated Effort** | M                           |
| **Source Finding**   | PIPE-6404                   |
| **Status**           | ✅ Complete                 |

#### Context

Transient step failures aborted pipelines without bounded recovery. Retry policy now uses backoff and reports retry count and terminal error.

#### Acceptance Criteria

- [x] Retry transient failures with bounded exponential backoff.
- [x] Stop after the configured retry count.
- [x] Apply the declared error policy after exhaustion.
- [x] Return retry count and last error in step results.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S64-005 — Warm cache entries by priority

| Field                | Value                          |
| -------------------- | ------------------------------ |
| **Ticket ID**        | S64-005                        |
| **Title**            | Warm cache entries by priority |
| **Priority**         | P2                             |
| **Type**             | Performance                    |
| **Estimated Effort** | S                              |
| **Source Finding**   | WARM-6405                      |
| **Status**           | ✅ Complete                    |

#### Context

Cache warming treated all recent entries equally. Priority queues now load critical entries before normal entries and can be cancelled.

#### Acceptance Criteria

- [x] Order warming by configured priority.
- [x] Support cancellation during background warming.
- [x] Report warmed and skipped counts.
- [x] Preserve normal cache operation while warming.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-64): add composition DSL and scale controls (p1)"
```

