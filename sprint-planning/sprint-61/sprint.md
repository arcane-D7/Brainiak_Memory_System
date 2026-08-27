# Sprint 61 — P1 Indexing Foundations: Themes, Parsers, Pagination, and Cache

## Sprint Metadata

| Field                 | Value                                                                                                             |
| --------------------- | ----------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Indexing Foundations and Tiered Cache                                                                             |
| **Sprint Goal**       | Add repository themes, multi-language parser coverage, pagination, tiered cache behavior, and MCP output schemas. |
| **Duration Estimate** | ~2 weeks                                                                                                          |
| **Priority**          | P1                                                                                                                |
| **Sprint Type**       | Multi-domain                                                                                                      |
| **Primary Owner**     | Indexing and MCP platform                                                                                         |
| **Source**            | [sprint-61/plan.md](plan.md), commit `b7d4318`                                                                    |
| **Depends On**        | Sprint 60                                                                                                         |
| **Status**            | ✅ Complete — commit `b7d4318`                                                                                    |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

A workspace scan found dead-code suppressions across API, gateway, models, AST, indexer, MCP, storage, and terminal crates. Broad suppressions made it difficult to distinguish intentional RAII/platform code from genuinely disconnected features.

The legacy `plan.md` in this directory describes a separate dead-code cleanup scope and remains pending. The committed `b7d4318` scope documented here delivered the indexing and MCP infrastructure that later semantic-search work depends on. This distinction is preserved so the planning record does not claim that the dead-code cleanup was implemented.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S61-001 — Add TF-IDF themes and multi-language parser coverage

| Field                | Value                                                |
| -------------------- | ---------------------------------------------------- |
| **Ticket ID**        | S61-001                                              |
| **Title**            | Add TF-IDF themes and multi-language parser coverage |
| **Priority**         | P1                                                   |
| **Type**             | Cleanup                                              |
| **Estimated Effort** | M                                                    |
| **Source Finding**   | Commit `b7d4318`; indexing and parser expansion      |
| **Status**           | ✅ Complete                                          |

#### Context

The committed change added TF-IDF theme extraction and expanded parser coverage. These features provide richer lexical metadata for later semantic retrieval and context selection.

#### Acceptance Criteria

- [x] Extract TF-IDF themes from indexed content.
- [x] Add parser coverage for the committed language set.
- [x] Preserve deterministic indexing behavior for existing files.
- [x] Pass workspace compilation, tests, and Clippy.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S61-002 — Add tiered cache and pagination support

| Field                | Value                                         |
| -------------------- | --------------------------------------------- |
| **Ticket ID**        | S61-002                                       |
| **Title**            | Add tiered cache and pagination support       |
| **Priority**         | P2                                            |
| **Type**             | Refactor                                      |
| **Estimated Effort** | S                                             |
| **Source Finding**   | Commit `b7d4318`; cache and result pagination |
| **Status**           | ✅ Complete                                   |

#### Context

The committed change added tiered cache behavior and pagination needed to bound memory and MCP result sizes.

#### Acceptance Criteria

- [x] Load and promote entries through the tiered cache path.
- [x] Bound paginated result sets with stable continuation behavior.
- [x] Preserve cache and pagination behavior across existing MCP tools.
- [x] Pass cache and pagination regression tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S61-003 — Add MCP output schemas

| Field                | Value                                 |
| -------------------- | ------------------------------------- |
| **Ticket ID**        | S61-003                               |
| **Title**            | Add MCP output schemas                |
| **Priority**         | P2                                    |
| **Type**             | Cleanup                               |
| **Estimated Effort** | M                                     |
| **Source Finding**   | Commit `b7d4318`; MCP output contract |
| **Status**           | ✅ Complete                           |

#### Context

The committed change populated output-schema metadata so MCP clients can validate structured tool responses.

#### Acceptance Criteria

- [x] Populate output schemas for the covered MCP tools.
- [x] Keep field names and schema types consistent with serialized responses.
- [x] Expose schema metadata through the registry manifest.
- [x] Pass schema serialization tests.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S61-004 — Preserve compatibility and document the deferred legacy scope

| Field                | Value                                                         |
| -------------------- | ------------------------------------------------------------- |
| **Ticket ID**        | S61-004                                                       |
| **Title**            | Preserve compatibility and document the deferred legacy scope |
| **Priority**         | P3                                                            |
| **Type**             | Documentation                                                 |
| **Estimated Effort** | S                                                             |
| **Source Finding**   | Commit `b7d4318`; legacy plan/status reconciliation           |
| **Status**           | ✅ Complete                                                   |

#### Context

The normalized record must make clear that `plan.md` contains a different dead-code cleanup proposal. The implemented commit is complete, but the deferred cleanup must remain visible for future planning.

#### Acceptance Criteria

- [x] Preserve existing indexing and MCP response compatibility.
- [x] Link the normalized record to the verified implementation commit.
- [x] Mark the unmatched dead-code plan as pending instead of complete.
- [x] Pass workspace compilation, tests, and Clippy.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-61): add indexing foundations and tiered cache (p1)"
```
