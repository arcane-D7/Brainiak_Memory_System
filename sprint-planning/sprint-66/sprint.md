# Sprint 66 — P1 Tool Reliability: Schemas, Limits, and Prefetch

## Sprint Metadata

| Field                 | Value                                                                                                                                           |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Tool Schemas, Rate Limiting, and Prefetch                                                                                                       |
| **Sprint Goal**       | Validate tool inputs, protect dispatch with rate limits, prefetch likely cache entries, visualize pipelines, and compress snapshots.            |
| **Duration Estimate** | ~2 weeks                                                                                                                                        |
| **Priority**          | P1                                                                                                                                              |
| **Sprint Type**       | Multi-domain                                                                                                                                    |
| **Primary Owner**     | MCP platform                                                                                                                                    |
| **Source**            | [sprint-66/plan.md](plan.md), [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md) |
| **Depends On**        | Sprint 65                                                                                                                                       |
| **Status**            | ✅ Complete — commit `fff1109`                                                                                                                  |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

Tool inputs needed validation before dispatch, while unbounded clients could overwhelm individual tools or workspaces. Cache warming was reactive, pipeline state lacked a visual export, and snapshots needed better storage efficiency.

This sprint delivered JSON Schema validation, token-bucket limits, predictive cache prefetch, DOT export, and backward-compatible zstd snapshot compression. The detailed original plan remains in `plan.md`.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S66-001 — Validate tool input schemas

| Field                | Value                       |
| -------------------- | --------------------------- |
| **Ticket ID**        | S66-001                     |
| **Title**            | Validate tool input schemas |
| **Priority**         | P1                          |
| **Type**             | Security                    |
| **Estimated Effort** | M                           |
| **Source Finding**   | SCHEMA-6601                 |
| **Status**           | ✅ Complete                 |

#### Context

Tool arguments reached dispatch without consistent validation. The schema validator now compiles and caches supported JSON Schemas and returns structured validation errors.

#### Acceptance Criteria

- [x] Validate required fields, types, properties, and enum values.
- [x] Reject invalid input before tool execution.
- [x] Return actionable field-level validation errors.
- [x] Cache compiled schemas safely.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S66-002 — Add per-tool rate limiting

| Field                | Value                      |
| -------------------- | -------------------------- |
| **Ticket ID**        | S66-002                    |
| **Title**            | Add per-tool rate limiting |
| **Priority**         | P1                         |
| **Type**             | Security                   |
| **Estimated Effort** | M                          |
| **Source Finding**   | RATE-6602                  |
| **Status**           | ✅ Complete                |

#### Context

A single client or workspace could issue unbounded tool calls. Token-bucket policies now limit tool/workspace bursts before expensive work begins.

#### Acceptance Criteria

- [x] Configure capacity and refill rate per tool or workspace.
- [x] Reject calls that exceed the available token budget.
- [x] Return machine-readable rate-limit errors.
- [x] Preserve independent limits for separate workspaces.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S66-003 — Add predictive cache prefetch

| Field                | Value                         |
| -------------------- | ----------------------------- |
| **Ticket ID**        | S66-003                       |
| **Title**            | Add predictive cache prefetch |
| **Priority**         | P2                            |
| **Type**             | Performance                   |
| **Estimated Effort** | M                             |
| **Source Finding**   | PREFETCH-6603                 |
| **Status**           | ✅ Complete                   |

#### Context

Cache warming only reacted to recent entries. Access-pattern tracking now predicts likely next tool data and reports prediction effectiveness.

#### Acceptance Criteria

- [x] Track tool access sequences.
- [x] Predict and warm likely next entries.
- [x] Bound prefetch work and avoid blocking dispatch.
- [x] Report prediction and prefetch statistics.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S66-004 — Export pipeline DOT graphs

| Field                | Value                      |
| -------------------- | -------------------------- |
| **Ticket ID**        | S66-004                    |
| **Title**            | Export pipeline DOT graphs |
| **Priority**         | P2                         |
| **Type**             | DevOps                     |
| **Estimated Effort** | S                          |
| **Source Finding**   | DOT-6604                   |
| **Status**           | ✅ Complete                |

#### Context

Conditional pipelines were difficult to inspect during debugging. DOT export now represents steps, dependencies, branches, and error policies.

#### Acceptance Criteria

- [x] Export every pipeline step as a graph node.
- [x] Export dependency and conditional edges.
- [x] Represent error policies in the output.
- [x] Produce valid Graphviz DOT text.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S66-005 — Compress index snapshots

| Field                | Value                    |
| -------------------- | ------------------------ |
| **Ticket ID**        | S66-005                  |
| **Title**            | Compress index snapshots |
| **Priority**         | P2                       |
| **Type**             | Performance              |
| **Estimated Effort** | S                        |
| **Source Finding**   | COMP-SNAP-6605           |
| **Status**           | ✅ Complete              |

#### Context

Raw bincode snapshots consumed unnecessary disk and transfer space. Snapshot save/load now supports zstd compression levels and detects legacy uncompressed files.

#### Acceptance Criteria

- [x] Compress snapshots with selectable zstd levels.
- [x] Record compression metadata and compressed size.
- [x] Load existing uncompressed snapshots.
- [x] Preserve version and corruption checks.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-66): add tool schemas and reliability controls (p1)"
```

