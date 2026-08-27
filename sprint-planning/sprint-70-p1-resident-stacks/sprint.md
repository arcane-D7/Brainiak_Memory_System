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
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.3-5.5 and 12 Phase 4 |
| **Depends On**        | Sprint 69                                                                                                                                          |
| **Status**            | 🔄 Planned                                                                                                                                         |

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
| **Status**           | 🔄 Planned                          |

#### Context

Embedding, reranking, summarization, classification, routing, and generation have different contracts and may use different providers. A single global model setting cannot express a stack such as local embedding plus local reranker plus remote generation.

#### Acceptance Criteria

- [ ] Persist one binding per Brainiak role.
- [ ] Validate that the selected descriptor supports the bound role.
- [ ] Allow a role to be disabled without affecting other roles.
- [ ] Preserve OpenAI-compatible providers as valid remote role bindings.
- [ ] Return role, model, capability, load policy, execution policy, and status together.
- [ ] Add tests for independent role changes and invalid bindings.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-002 — Implement on-demand, keep-warm, and always-loaded policies

| Field                | Value                              |
| -------------------- | ---------------------------------- |
| **Ticket ID**        | S70-002                            |
| **Title**            | Implement model load policies      |
| **Priority**         | P1                                 |
| **Type**             | Architecture                       |
| **Estimated Effort** | L                                  |
| **Source Finding**   | Improvement Plan §5.3 `LoadPolicy` |
| **Status**           | 🔄 Planned                         |

#### Context

The configured state must survive unloading. `AlwaysLoaded` means resident after explicit stack activation, not implicit startup loading; `OnDemand` must not reload after the user explicitly unloads it unless the policy allows that action.

#### Acceptance Criteria

- [ ] Implement `OnDemand`, `KeepWarm`, and `AlwaysLoaded` semantics per role.
- [ ] Load only after explicit stack activation or an authorized on-demand request.
- [ ] Unload sessions without deleting role configuration.
- [ ] Emit loaded and unloaded events with reason and role.
- [ ] Prevent startup from downloading or loading models.
- [ ] Add lifecycle tests across restart, unload, disable, and reactivation.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-003 — Add aggregate resource admission

| Field                | Value                                  |
| -------------------- | -------------------------------------- |
| **Ticket ID**        | S70-003                                |
| **Title**            | Add aggregate resource admission       |
| **Priority**         | P1                                     |
| **Type**             | Performance                            |
| **Estimated Effort** | L                                      |
| **Source Finding**   | Improvement Plan §5.3 `ResourceBudget` |
| **Status**           | 🔄 Planned                             |

#### Context

A resident embedding model and reranker can make retrieval faster but may exceed RAM, disk, power, or provider limits. Admission must evaluate the complete stack, including runtime/provider overhead and measured peak RSS when available.

#### Acceptance Criteria

- [ ] Add configurable maximum loaded models, RAM, disk, batch size, and power mode.
- [ ] Compute aggregate estimates before loading any session.
- [ ] Reject activation with actionable over-budget details.
- [ ] Distinguish estimated from measured memory usage.
- [ ] Prevent two sessions from claiming an exclusive device simultaneously.
- [ ] Add tests for accepted and rejected embedding-plus-reranker stacks.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-004 — Implement load ordering, eviction, and rollback

| Field                | Value                                           |
| -------------------- | ----------------------------------------------- |
| **Ticket ID**        | S70-004                                         |
| **Title**            | Implement load ordering, eviction, and rollback |
| **Priority**         | P1                                              |
| **Type**             | Reliability                                     |
| **Estimated Effort** | L                                               |
| **Source Finding**   | Improvement Plan §5.3 `ModelStackManager`       |
| **Status**           | 🔄 Planned                                      |

#### Context

A stack may contain multiple sessions and one load can fail after another has succeeded. The manager needs deterministic ordering, eviction priority, partial-failure rollback, and visible reasons for every state change.

#### Acceptance Criteria

- [ ] Load stack members in deterministic order and report progress per role.
- [ ] Evict `OnDemand` before `KeepWarm` before `AlwaysLoaded` only when policy permits.
- [ ] Roll back partial activation when a required member fails.
- [ ] Keep healthy roles available when an optional role fails.
- [ ] Persist the final stack state atomically.
- [ ] Add failure-injection tests for memory pressure and runtime load errors.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S70-005 — Expose embedding-plus-reranker fast path

| Field                | Value                                                |
| -------------------- | ---------------------------------------------------- |
| **Ticket ID**        | S70-005                                              |
| **Title**            | Expose embedding-plus-reranker fast path             |
| **Priority**         | P1                                                   |
| **Type**             | Feature                                              |
| **Estimated Effort** | M                                                    |
| **Source Finding**   | Improvement Plan §5.4 `Low latency retrieval` preset |
| **Status**           | 🔄 Planned                                           |

#### Context

The requested user experience is a stack with embedding and reranker always ready. The retrieval pipeline must use each role explicitly and must not send reranker input to the embedding session.

#### Acceptance Criteria

- [ ] Activate a stack containing separate embedding and reranker models.
- [ ] Route candidate vectors only to the embedding role and query/candidate pairs only to the reranker role.
- [ ] Report embedding-only and embedding-plus-reranker execution paths.
- [ ] Preserve selective reranking for resource-saving profiles.
- [ ] Add latency and correctness tests with both roles resident.
- [ ] Verify aggregate RSS remains within the configured budget.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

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
