# Sprint 70 — P1 Model Stacks: Role Bindings and Resident Sessions

## Sprint Metadata

| Field                 | Value                                                                                                                                              |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Role Bindings and Resident Model Stacks                                                                                                            |
| **Sprint Goal**       | Let users configure each Brainiak role independently and keep an embedding plus reranker resident when the aggregate resource budget allows it.    |
| **Duration Estimate** | ~2 weeks                                                                                                                                           |
| **Priority**          | P1                                                                                                                                                 |
| **Sprint Type**       | Architecture                                                                                                                                       |
| **Primary Owner**     | Rust inference and product platform                                                                                                                |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.3-5.5 and 12 Phase 4 |
| **Depends On**        | Sprint 69                                                                                                                                          |
| **Status**            | ✅ Complete — `2b8bbbc`                                                                                                                               |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

Users need to choose a stack rather than a single global model. A model may be installed but not loaded, enabled for one role but not another, or configured as on-demand instead of always resident. The current codebase has no `ModelStackManager`, role bindings, or aggregate admission policy.

This sprint implements the resident-session lifecycle. It supports the low-latency case where embedding and reranking remain ready together, while retaining a resource-saving default that loads at most one local model and never loads anything during startup without prior activation.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Execution Summary

- S70-001 complete in `11c248b`: independent persisted role bindings with capability validation and disablement.
- S70-002 complete in `e38bcb7`: explicit `OnDemand`, `KeepWarm`, and `AlwaysLoaded` lifecycle policies.
- S70-003 complete in `d539198`: aggregate model resource admission, measured-memory input, and exclusive-device claims.
- S70-004 complete in `047ebab`: deterministic load ordering, policy-aware eviction, atomic stack snapshots, restart-safe restore, rollback, and failure-injection coverage.
- S70-005 complete in `2b8bbbc`: provider-neutral embedding-plus-reranker retrieval path with dense ranking, bounded candidate reranking, separated role inputs, path metadata, and latency reporting.
- Final S70-005 health check: `1528` Rust tests passed, Clippy passed with zero warnings, `62` dashboard tests passed, TSC passed, and Biome passed. BENCH and TAURI were skipped because the health check was run without optional flags.

## Tickets

### S70-001 — Add independent role bindings

| Field                | Value                               |
| -------------------- | ----------------------------------- |
| **Ticket ID**        | S70-001                             |
| **Title**            | Add independent role bindings       |
| **Priority**         | P1                                  |
| **Type**             | Architecture                        |
| **Estimated Effort** | M                                   |
| **Source Finding**   | Improvement Plan §5.3 role bindings |
| **Status**           | ✅ Complete — `11c248b`             |

#### Context

Embedding, reranking, summarization, classification, routing, and generation have different contracts and may use different providers. A single global model setting cannot express a stack such as local embedding plus local reranker plus remote generation.

#### Acceptance Criteria

- [x] Persist one binding per Brainiak role.
- [x] Validate that the selected descriptor supports the bound role.
- [x] Allow a role to be disabled without affecting other roles.
- [x] Preserve OpenAI-compatible providers as valid remote role bindings.
- [x] Return role, model, capability, load policy, execution policy, and status together.
- [x] Add tests for independent role changes and invalid bindings.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-002 — Implement on-demand, keep-warm, and always-loaded policies

| Field                | Value                              |
| -------------------- | ---------------------------------- |
| **Ticket ID**        | S70-002                            |
| **Title**            | Implement model load policies      |
| **Priority**         | P1                                 |
| **Type**             | Architecture                       |
| **Estimated Effort** | L                                  |
| **Source Finding**   | Improvement Plan §5.3 `LoadPolicy` |
| **Status**           | ✅ Complete — `e38bcb7`            |

#### Context

The configured state must survive unloading. `AlwaysLoaded` means resident after explicit stack activation, not implicit startup loading; `OnDemand` must not reload after the user explicitly unloads it unless the policy allows that action.

#### Acceptance Criteria

- [x] Implement `OnDemand`, `KeepWarm`, and `AlwaysLoaded` semantics per role.
- [x] Load only after explicit stack activation or an authorized on-demand request.
- [x] Unload sessions without deleting role configuration.
- [x] Emit loaded and unloaded events with reason and role.
- [x] Prevent startup from downloading or loading models.
- [x] Add lifecycle tests across restart, unload, disable, and reactivation.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-003 — Add aggregate resource admission

| Field                | Value                                  |
| -------------------- | -------------------------------------- |
| **Ticket ID**        | S70-003                                |
| **Title**            | Add aggregate resource admission       |
| **Priority**         | P1                                     |
| **Type**             | Performance                            |
| **Estimated Effort** | L                                      |
| **Source Finding**   | Improvement Plan §5.3 `ResourceBudget` |
| **Status**           | ✅ Complete — `d539198`                |

#### Context

A resident embedding model and reranker can make retrieval faster but may exceed RAM, disk, power, or provider limits. Admission must evaluate the complete stack, including runtime/provider overhead and measured peak RSS when available.

#### Acceptance Criteria

- [x] Add configurable maximum loaded models, RAM, disk, batch size, and power mode.
- [x] Compute aggregate estimates before loading any session.
- [x] Reject activation with actionable over-budget details.
- [x] Distinguish estimated from measured memory usage.
- [x] Prevent two sessions from claiming an exclusive device simultaneously.
- [x] Add tests for accepted and rejected embedding-plus-reranker stacks.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-004 — Implement load ordering, eviction, and rollback

| Field                | Value                                           |
| -------------------- | ----------------------------------------------- |
| **Ticket ID**        | S70-004                                         |
| **Title**            | Implement load ordering, eviction, and rollback |
| **Priority**         | P1                                              |
| **Type**             | Reliability                                     |
| **Estimated Effort** | L                                               |
| **Source Finding**   | Improvement Plan §5.3 `ModelStackManager`       |
| **Status**           | ✅ Complete — `047ebab`                           |

#### Context

A stack may contain multiple sessions and one load can fail after another has succeeded. The manager needs deterministic ordering, eviction priority, partial-failure rollback, and visible reasons for every state change.

#### Acceptance Criteria

- [x] Load stack members in deterministic order and report progress per role.
- [x] Evict `OnDemand` before `KeepWarm` before `AlwaysLoaded` only when policy permits.
- [x] Roll back partial activation when a required member fails.
- [x] Keep healthy roles available when an optional role fails.
- [x] Persist the final stack state atomically.
- [x] Add failure-injection tests for memory pressure and runtime load errors.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-005 — Expose embedding-plus-reranker fast path

| Field                | Value                                                |
| -------------------- | ---------------------------------------------------- |
| **Ticket ID**        | S70-005                                              |
| **Title**            | Expose embedding-plus-reranker fast path             |
| **Priority**         | P1                                                   |
| **Type**             | Feature                                              |
| **Estimated Effort** | M                                                    |
| **Source Finding**   | Improvement Plan §5.4 `Low latency retrieval` preset |
| **Status**           | ✅ Complete — `2b8bbbc`                                |

#### Context

The requested user experience is a stack with embedding and reranker always ready. The retrieval pipeline must use each role explicitly and must not send reranker input to the embedding session.

#### Acceptance Criteria

- [x] Activate a stack containing separate embedding and reranker models.
- [x] Route candidate vectors only to the embedding role and query/candidate pairs only to the reranker role.
- [x] Report embedding-only and embedding-plus-reranker execution paths.
- [x] Preserve selective reranking for resource-saving profiles.
- [x] Add latency and correctness tests with both roles resident.
- [x] Verify aggregate RSS remains within the configured budget.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-70): add independent resident model stacks (p1)"

- S70-001: Add independent role bindings (Improvement Plan §5.3)
- S70-002: Implement model load policies (Improvement Plan §5.3)
- S70-003: Add aggregate resource admission (Improvement Plan §5.3)
- S70-004: Implement load ordering, eviction, and rollback (Improvement Plan §5.3)
- S70-005: Expose embedding-plus-reranker fast path (Improvement Plan §5.4)
```

