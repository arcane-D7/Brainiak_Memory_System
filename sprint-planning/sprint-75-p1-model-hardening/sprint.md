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
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.9, 5.11, 11.3, and 12 Phase 9 |
| **Depends On**        | Sprint 73 and Sprint 74                                                                                                                                     |
| **Status**            | 🔄 Active — privacy/recovery/audit implemented and tested; packaging validation and release promotion blocked on clean-install/device evidence (external: dedicated clean machine on any supported OS — Linux, macOS, or Windows — with real NPU/GPU; S75-004 re-scoped to multi-platform packaging in S105-001) |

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

## Execution Summary

- S75-001: rollback recovery removes interrupted `.partial` directories while preserving verified installs; removal blocks active-stack models without explicit `confirm_deactivation`; install/delete/stack transitions audited with sanitized details.
- S75-002: `DataFlowPolicy` per role — `local_only` default; remote recipes cannot bind under local-only; local recipes cannot inherit remote confirmation; enforced at binding persistence AND stack activation; data-flow visible in preview payload and dashboard; adversarial tests assert no secrets/repo text in audit details; progress events redact secrets/URLs/control chars.
- S75-003: crash consistency covered — kill-injection harness (`crates/brainiak-models/src/kill_injection.rs`) provides deterministic `KillPoint` interrupt boundaries across download/verification/install/compile/load/unload/index-swap, plus `verify_recovery_after_kill` that asserts orphan `.partial` removal and verified-install preservation. 4 new tests added; 1846 workspace tests pass. Aggregate resource-limit admission (RAM/disk/model-count/batch) and eviction policy are validated by the existing `crates/brainiak-local-models/src/stack.rs` suite; repeated-request eviction-thrash under sustained load remains partially unproven (open gap).
- S75-004: distribution modes documented in the release report; clean-install harness added (`scripts/clean-install/`): Linux/WSL2 validated 2026-11-05 (memory-profile artifact, full install→smoke→uninstall→verify-removal PASS); Windows Sandbox variant pending host reboot; runbook at `docs/clean-install-runbook.md`.
- S75-005: release report published (`docs/deprecated/audit/model-platform-release-report-2026-08-29.md`); benchmark promotion endpoint (`POST /api/v1/models/benchmarks/{run_id}/status`) enforces evidence-backed status transitions with exclusive supersede.
- Not granted: `production_recommended` for any recipe (no real artifact hashes, no NPU/GPU device evidence, no native-vs-BM25 corpus benchmark with a provisioned model).

### S75-001 — Harden update, removal, and rollback flows

| Field                | Value                                             |
| -------------------- | ------------------------------------------------- |
| **Ticket ID**        | S75-001                                           |
| **Title**            | Harden update, removal, and rollback flows        |
| **Priority**         | P1                                                |
| **Type**             | Security                                          |
| **Estimated Effort** | L                                                 |
| **Source Finding**   | Improvement Plan §5.5 lifecycle and §5.9 security |
| **Status**           | ✅ Complete                                        |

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
| **Status**           | ✅ Complete — `DataFlowPolicy` per role (local_only default) implemented in `brainiak-models` / `brainiak-storage` role_bindings; verified 2026-10-19 (sprint-14 legacy re-audit) |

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
| **Status**           | 🔄 Active — atomic install + orphan recovery tested; full kill-injection suite open |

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

### S75-004 — Validate packaging and optional runtime distribution (multi-platform)

| Field                | Value                                                        |
| -------------------- | ------------------------------------------------------------ |
| **Ticket ID**        | S75-004                                                      |
| **Title**            | Validate packaging and optional runtime distribution (multi-platform) |
| **Priority**         | P1                                                           |
| **Type**             | DevOps                                                       |
| **Estimated Effort** | L                                                            |
| **Source Finding**   | Improvement Plan §5.8 Windows AI and desktop packaging       |
| **Status**           | 🔄 In progress — Linux (WSL2 Ubuntu-24.04) clean-install validated 2026-11-05: `memory` profile artifact (34 MB) built, installed, smoke-tested (`brainiak 0.3.1`), uninstalled, and verified clean (no residual in `~/.brainiak`). Evidence: `clean-install-output/clean-install-linux-summary.json` (result=PASS, all 7 stages OK). Windows Sandbox harness + runbook ready; execution pending host reboot (`Containers-DisposableClientVM` enabled, `WindowsSandbox.exe` not yet present). |

#### Context

The current desktop configuration uses Tauri/NSIS and does not visibly define `systemAIModels` or MSIX identity. Windows AI and provider DLL distribution may require a separate packaged or external-location path. Brainiak is platform-agnostic: packaging validation must cover Linux, macOS, and Windows with equal standing, and Windows AI (Phi Silica/Aion) remains an opt-in Windows variant, not a hard requirement.

#### Acceptance Criteria

- [ ] Define the supported distribution mode for base Tauri (tar.gz / pkg / deb / dmg / exe / msi) per OS; optional runtime packs; and Windows AI as an opt-in Windows-only variant.
- [ ] Validate optional runtime loading, execution-provider registration, model directories, permissions, and uninstall behavior on a clean install on at least one non-Windows OS (Linux or macOS) in addition to the Windows variant.
- [ ] Document package-identity requirements per OS (MSIX only when Windows AI is enabled; minisign/tarball otherwise).
- [ ] Keep optional runtimes out of the minimal installer unless the user selects them.
- [ ] Add installation, upgrade, uninstall, and offline-artifact tests per supported OS.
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
| **Status**           | ✅ Complete — report published; production promotion correctly withheld |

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

