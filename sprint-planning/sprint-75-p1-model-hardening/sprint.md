# Sprint 75 — P1 Production Hardening: Security, Recovery, and Release Gate

## Sprint Metadata

| Field                 | Value                                                                                                                                                       |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Model Platform Production Hardening                                                                                                                         |
| **Sprint Goal**       | Harden model update/removal, privacy, crash recovery, resource enforcement, packaging, and release acceptance for optional model feature packs.             |
| **Duration Estimate** | ~2 weeks                                                                                                                                                    |
| **Priority**          | P1                                                                                                                                                          |
| **Sprint Type**       | Security                                                                                                                                                    |
| **Primary Owner**     | Platform reliability and release engineering                                                                                                                |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.9, 5.11, 11.3, and 12 Phase 9 |
| **Depends On**        | Sprint 73 and Sprint 74                                                                                                                                     |
| **Status**            | 🔄 Planned                                                                                                                                                  |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

Optional model packs introduce new failure and privacy boundaries: large files, runtime DLLs, sidecars, compiled caches, remote data flow, model deletion, and crash recovery. The system must fail closed, preserve a previous valid generation, and make every resource and privacy decision auditable.

This sprint is the release gate for the model platform. It does not add a new model family; it verifies that catalog, installer, stacks, runtimes, indices, API, UI, and packaging work together without hidden downloads, hidden fallback, corrupted state, or unbounded resource use.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
pwsh -File scripts/health-check.ps1 -WithUI
```

## Tickets

### S75-001 — Harden update, removal, and rollback flows

| Field                | Value                                             |
| -------------------- | ------------------------------------------------- |
| **Ticket ID**        | S75-001                                           |
| **Title**            | Harden update, removal, and rollback flows        |
| **Priority**         | P1                                                |
| **Type**             | Security                                          |
| **Estimated Effort** | L                                                 |
| **Source Finding**   | Improvement Plan §5.5 lifecycle and §5.9 security |
| **Status**           | 🔄 Planned                                        |

#### Context

Model artifacts, runtime providers, compiled caches, and active sessions must be updated or removed without leaving dangling registry state or deleting the only valid generation. Destructive actions require explicit confirmation.

#### Acceptance Criteria

- [ ] Update into a new verified directory before switching the active pointer.
- [ ] Keep the previous valid recipe and index generation available for rollback.
- [ ] Block removal of artifacts still required by an active role unless deactivated explicitly.
- [ ] Remove model weights, tokenizer, runtime cache, compiled cache, and registry rows consistently.
- [ ] Add confirmation and audit records for disable, remove, update, and rollback.
- [ ] Add failure-injection tests for interrupted update and rollback.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithUI` successfully.

### S75-002 — Enforce privacy and secret boundaries

| Field                | Value                                                               |
| -------------------- | ------------------------------------------------------------------- |
| **Ticket ID**        | S75-002                                                             |
| **Title**            | Enforce privacy and secret boundaries                               |
| **Priority**         | P1                                                                  |
| **Type**             | Security                                                            |
| **Estimated Effort** | L                                                                   |
| **Source Finding**   | Improvement Plan §5.9 privacy and existing provider secret controls |
| **Status**           | 🔄 Planned                                                          |

#### Context

Remote versus local data flow must be visible and policy-controlled. API keys, repository contents, model recipes, benchmark logs, and progress events have different sensitivity levels and must not leak across boundaries.

#### Acceptance Criteria

- [ ] Enforce local-only, remote-allowed, and user-confirmed data-flow policies per role.
- [ ] Keep raw API keys in secret references and redact them from logs/events/benchmarks.
- [ ] Prevent repository text from appearing in model-management telemetry.
- [ ] Bind local sidecars to loopback and authenticate process-boundary requests.
- [ ] Add adversarial tests for secret and content leakage through catalog, errors, and progress events.
- [ ] Record privacy mode and policy decision without recording sensitive content.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithUI` successfully.

### S75-003 — Test crash consistency and resource enforcement

| Field                | Value                                               |
| -------------------- | --------------------------------------------------- |
| **Ticket ID**        | S75-003                                             |
| **Title**            | Test crash consistency and resource enforcement     |
| **Priority**         | P1                                                  |
| **Type**             | Reliability                                         |
| **Estimated Effort** | L                                                   |
| **Source Finding**   | Improvement Plan §5.3, §5.11, and §13 risk register |
| **Status**           | 🔄 Planned                                          |

#### Context

Installation, compilation, stack activation, unload, index generation, and event publication cross process and storage boundaries. A crash can otherwise leave a model marked active when the session or artifact is invalid.

#### Acceptance Criteria

- [ ] Inject process termination during download, verification, install, compile, load, unload, and index swap.
- [ ] Recover to a truthful persisted state after every interruption point.
- [ ] Enforce aggregate RAM, loaded-model count, batch, disk, and concurrency limits.
- [ ] Prevent eviction thrash under repeated embedding/reranker requests.
- [ ] Verify no model or provider loads during startup without prior activation.
- [ ] Add recovery tests for stale runtime sessions and orphan temporary artifacts.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithUI` successfully.

### S75-004 — Validate Windows packaging and optional runtime distribution

| Field                | Value                                                        |
| -------------------- | ------------------------------------------------------------ |
| **Ticket ID**        | S75-004                                                      |
| **Title**            | Validate Windows packaging and optional runtime distribution |
| **Priority**         | P1                                                           |
| **Type**             | DevOps                                                       |
| **Estimated Effort** | L                                                            |
| **Source Finding**   | Improvement Plan §5.8 Windows AI and desktop packaging       |
| **Status**           | 🔄 Planned                                                   |

#### Context

The current desktop configuration uses Tauri/NSIS and does not visibly define `systemAIModels` or MSIX identity. Windows AI and provider DLL distribution may require a separate packaged or external-location path.

#### Acceptance Criteria

- [ ] Define the supported distribution mode for base Tauri/NSIS, optional runtime packs, and Windows AI integration.
- [ ] Validate DLL loading, execution-provider registration, model directories, permissions, and uninstall behavior on a clean Windows install.
- [ ] Document package identity/MSIX or external-location requirements when Windows AI is enabled.
- [ ] Keep optional runtimes out of the minimal installer unless the user selects them.
- [ ] Add installation, upgrade, uninstall, and offline-artifact tests.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithUI` successfully.

### S75-005 — Run the model platform release gate

| Field                | Value                               |
| -------------------- | ----------------------------------- |
| **Ticket ID**        | S75-005                             |
| **Title**            | Run the model platform release gate |
| **Priority**         | P1                                  |
| **Type**             | Test                                |
| **Estimated Effort** | L                                   |
| **Source Finding**   | Improvement Plan §11.3 target gates |
| **Status**           | 🔄 Planned                          |

#### Context

The model platform should not be called production-ready because one adapter works. Release acceptance must cover no-consent behavior, capability correctness, vector isolation, retrieval quality, stack budgets, actual providers, privacy, recovery, and full workspace health.

#### Acceptance Criteria

- [ ] Verify zero unconsented model/provider downloads or loads.
- [ ] Verify zero invalid capability-to-role bindings and mixed vector generations accepted.
- [ ] Verify zero hidden accelerator fallbacks when explicit NPU/GPU policy is requested.
- [ ] Verify resident embedding-plus-reranker stacks remain within configured budgets.
- [ ] Verify retrieval, latency, ANN recall, failure, rollback, and privacy targets from the plan.
- [ ] Publish a release report naming tested models, devices, providers, revisions, limitations, and open gaps.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithUI` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-75): harden optional model platform for release (p1)"

- S75-001: Harden update, removal, and rollback flows (Improvement Plan §5.5)
- S75-002: Enforce privacy and secret boundaries (Improvement Plan §5.9)
- S75-003: Test crash consistency and resource enforcement (Improvement Plan §5.3)
- S75-004: Validate Windows packaging and optional runtime distribution (Improvement Plan §5.8)
- S75-005: Run the model platform release gate (Improvement Plan §11.3)
```
