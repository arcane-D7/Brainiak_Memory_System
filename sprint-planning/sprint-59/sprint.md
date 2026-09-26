# Sprint 59 — P1 MCP Quality: Serialization, Indexing, and Persistence

## Sprint Metadata

| Field                 | Value                                                                                                                                                      |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | MCP Quality Improvements                                                                                                                                   |
| **Sprint Goal**       | Resolve MCP partial results caused by FTS5 synchronization, persistence mismatches, incomplete orientation data, missing schemas, and test classification. |
| **Duration Estimate** | ~2 weeks                                                                                                                                                   |
| **Priority**          | P1                                                                                                                                                         |
| **Sprint Type**       | Multi-domain                                                                                                                                               |
| **Primary Owner**     | MCP and storage platform                                                                                                                                   |
| **Source**            | [sprint-59/plan.md](plan.md), [mcp-tools-test-plan.md](../../audits/deprecated/mcp-tools-test-plan.md)                                                                |
| **Depends On**        | Sprint 58                                                                                                                                                  |
| **Status**            | ✅ Complete — commit `d79b789`                                                                                                                             |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The MCP quality audit found tools that returned technically valid but incomplete results. The main causes were FTS5 tables without reliable trigger/rebuild behavior, profile writes and reads using different persistence paths, and output contracts that were not explicit enough for clients.

This sprint synchronized event and audit search, repaired persistence and workspace orientation, populated suggested health checks and output schemas, and corrected test-file classification. Detailed evidence is retained in `plan.md`.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S59-001 — Synchronize FTS5 event and audit indexes

| Field                | Value                                    |
| -------------------- | ---------------------------------------- |
| **Ticket ID**        | S59-001                                  |
| **Title**            | Synchronize FTS5 event and audit indexes |
| **Priority**         | P1                                       |
| **Type**             | Bug Fix                                  |
| **Estimated Effort** | M                                        |
| **Source Finding**   | MCP-5902                                 |
| **Status**           | ✅ Complete                              |

#### Context

`search_event_memory` and `search_audit_log` could return zero results after records existed because external-content FTS tables were not synchronized or rebuilt. Changes covered `brainiak-memory` and `brainiak-audit` migrations.

#### Acceptance Criteria

- [x] Create or repair FTS5 tables and insert/update/delete synchronization.
- [x] Rebuild existing FTS data during migration.
- [x] Return newly created events and audit entries without restart.
- [x] Pass FTS integrity checks and storage tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S59-002 — Repair subagent profile persistence

| Field                | Value                               |
| -------------------- | ----------------------------------- |
| **Ticket ID**        | S59-002                             |
| **Title**            | Repair subagent profile persistence |
| **Priority**         | P1                                  |
| **Type**             | Bug Fix                             |
| **Estimated Effort** | M                                   |
| **Source Finding**   | MCP-5903                            |
| **Status**           | ✅ Complete                         |

#### Context

`configure_subagent` could report success while `list_subagents` read another source or failed to decode persisted profile values. The fix aligned write and list paths and corrected profile serialization.

#### Acceptance Criteria

- [x] Persist configured profiles in the same store consumed by listing.
- [x] Return configured profiles after process restart.
- [x] Preserve profile fields without double-escaped JSON.
- [x] Add configure-then-list regression coverage.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S59-003 — Complete workspace orientation data

| Field                | Value                               |
| -------------------- | ----------------------------------- |
| **Ticket ID**        | S59-003                             |
| **Title**            | Complete workspace orientation data |
| **Priority**         | P1                                  |
| **Type**             | Bug Fix                             |
| **Estimated Effort** | M                                   |
| **Source Finding**   | MCP-5904                            |
| **Status**           | ✅ Complete                         |

#### Context

`get_workspace_orientation` returned null project identity and empty top/hub file lists despite an indexed workspace. The implementation completed project detection and ranked orientation data.

#### Acceptance Criteria

- [x] Resolve project ID from the selected workspace.
- [x] Return non-empty top and hub files when index data exists.
- [x] Preserve empty-state behavior for an unindexed workspace.
- [x] Add orientation regression tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S59-004 — Add patch health-check suggestions

| Field                | Value                              |
| -------------------- | ---------------------------------- |
| **Ticket ID**        | S59-004                            |
| **Title**            | Add patch health-check suggestions |
| **Priority**         | P1                                 |
| **Type**             | Feature                            |
| **Estimated Effort** | S                                  |
| **Source Finding**   | MCP-5905                           |
| **Status**           | ✅ Complete                        |

#### Context

`preview_patch` did not provide language-aware validation suggestions. The patch response now includes recommended checks based on affected files.

#### Acceptance Criteria

- [x] Return suggested checks for recognized language and project files.
- [x] Keep suggestions deterministic and machine-readable.
- [x] Return an empty list rather than null when no suggestion applies.
- [x] Cover Rust and dashboard file examples.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S59-005 — Add MCP output schemas and documentation

| Field                | Value                                    |
| -------------------- | ---------------------------------------- |
| **Ticket ID**        | S59-005                                  |
| **Title**            | Add MCP output schemas and documentation |
| **Priority**         | P2                                       |
| **Type**             | Documentation                            |
| **Estimated Effort** | M                                        |
| **Source Finding**   | MCP-5906 and MCP-5907                    |
| **Status**           | ✅ Complete                              |

#### Context

Clients lacked stable output schemas and documented values for patch and AST tools. The registry and MCP documentation now expose structured response expectations.

#### Acceptance Criteria

- [x] Populate output schemas for covered MCP tools.
- [x] Document `apply_patch` validation order and `node_kind` values.
- [x] Keep field names consistent across related tools.
- [x] Add schema serialization regression tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-59): improve MCP quality and persistence (p1)"
```

