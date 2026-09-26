# Sprint 68 — P1 Model Installation: Hardware Profiling and Secure Feature Packs

## Sprint Metadata

| Field                 | Value                                                                                                                                                     |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Hardware Profiling and Model Installation                                                                                                                 |
| **Sprint Goal**       | Implement hardware-aware recommendations, explicit consent, verified artifact installation, and restart-safe model registry state.                        |
| **Duration Estimate** | ~2 weeks                                                                                                                                                  |
| **Priority**          | P1                                                                                                                                                        |
| **Sprint Type**       | Security                                                                                                                                                  |
| **Primary Owner**     | Rust platform and security                                                                                                                                |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.2, 5.6, 5.9, and 12 Phase 2 |
| **Depends On**        | Sprint 67                                                                                                                                                 |
| **Status**            | 🔄 Planned                                                                                                                                                |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

Sprint 67 defines what a model is and which roles it supports. The next missing boundary is operational: the application must know whether a recipe fits the machine, explain its resource cost, obtain consent, and install artifacts without trusting arbitrary repository content.

This sprint creates the hardware profiler, recommendation preview, secure installer, and registry persistence. It intentionally stops before loading inference sessions, so a successfully installed model remains inert until a later stack activation.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S68-001 — Profile CPU, RAM, GPU, and NPU hardware

| Field                | Value                                    |
| -------------------- | ---------------------------------------- |
| **Ticket ID**        | S68-001                                  |
| **Title**            | Profile CPU, RAM, GPU, and NPU hardware  |
| **Priority**         | P1                                       |
| **Type**             | Architecture                             |
| **Estimated Effort** | L                                        |
| **Source Finding**   | Improvement Plan §5.6 `HardwareProfiler` |
| **Status**           | ✅ Complete — commits `67a2aa3`, `0d5d974`, `bc39f34`, `853b102`, `5d79991` |

#### Context

Model recommendations need real hardware facts instead of assumptions. The profiler must identify CPU architecture, physical/logical memory, GPU and NPU presence, OS and driver versions, device IDs, installed runtimes, and available execution providers.

#### Acceptance Criteria

- [x] Add a platform-neutral hardware profile contract in `brainiak-models`.
- [x] Implement Windows CPU/RAM/GPU/NPU and OS/driver discovery behind a platform adapter.
- [x] Return unknown values explicitly instead of inventing support.
- [x] Detect available execution providers without downloading providers or model artifacts.
- [x] Redact hardware identifiers from logs unless diagnostic mode explicitly requests them.
- [x] Add fixture-based tests for no-NPU, NPU-present, and partial-detection profiles.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S68-002 — Implement explainable model recommendations

| Field                | Value                                                         |
| -------------------- | ------------------------------------------------------------- |
| **Ticket ID**        | S68-002                                                       |
| **Title**            | Implement explainable model recommendations                   |
| **Priority**         | P1                                                            |
| **Type**             | Feature                                                       |
| **Estimated Effort** | M                                                             |
| **Source Finding**   | Improvement Plan §5.4 presets and §5.6 `RecommendationEngine` |
| **Status**           | ✅ Complete — commit `0d5d974`                                |

#### Context

The catalog must recommend models without hiding trade-offs. Hard constraints such as license, device, RAM, disk, runtime, and role support must be distinct from soft scoring such as quality, privacy, energy, and latency.

#### Acceptance Criteria

- [x] Filter out recipes that violate hardware, role, license, disk, or RAM constraints.
- [x] Score compatible recipes using quality, privacy, resource, power, and tested-status inputs.
- [x] Return human-readable reasons for inclusion and exclusion.
- [x] Return the exact preset members and aggregate download/disk/RAM estimates.
- [x] Support `Remote only`, `Minimal local`, `Balanced local`, `NPU balanced`, and `Custom` previews.
- [x] Add deterministic recommendation tests with fixed hardware fixtures.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S68-003 — Persist model registry and lifecycle states

| Field                | Value                                       |
| -------------------- | ------------------------------------------- |
| **Ticket ID**        | S68-003                                     |
| **Title**            | Persist model registry and lifecycle states |
| **Priority**         | P1                                          |
| **Type**             | Architecture                                |
| **Estimated Effort** | L                                           |
| **Source Finding**   | Improvement Plan §5.11 persistence schema   |
| **Status**           | ✅ Complete — commit `bc39f34`              |

#### Context

Installed, verified, enabled, loaded, active, and failed are separate states. The current storage layer has provider tables, but no registry for model recipes, artifacts, role bindings, runtime sessions, or benchmark status.

#### Acceptance Criteria

- [x] Add migrations for catalog revisions, descriptors, recipes, artifacts, installed models, role bindings, stacks, sessions, and benchmarks.
- [x] Add foreign keys and uniqueness for model, revision, recipe, and artifact identity.
- [x] Persist lifecycle transitions atomically with actionable failure codes.
- [x] Reconstruct registry state correctly after process restart.
- [x] Keep raw API keys and repository content out of registry rows.
- [x] Add migration rollback/recovery tests for interrupted state transitions.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S68-004 — Install artifacts with explicit consent and verification

| Field                | Value                                                    |
| -------------------- | -------------------------------------------------------- |
| **Ticket ID**        | S68-004                                                  |
| **Title**            | Install artifacts with explicit consent and verification |
| **Priority**         | P1                                                       |
| **Type**             | Security                                                 |
| **Estimated Effort** | L                                                        |
| **Source Finding**   | Improvement Plan §5.5 lifecycle and §5.9 security        |
| **Status**           | ✅ Complete — commit `853b102`                           |

#### Context

No model or runtime provider may be downloaded implicitly. The installer must handle resumable downloads, temporary files, SHA-256 verification, free-space checks, cancellation, and atomic installation without executing repository scripts.

#### Acceptance Criteria

- [x] Require explicit license and download consent before every new artifact download.
- [x] Download to a temporary path and atomically rename only after all hashes pass.
- [x] Support resume, cancellation, retry, disk-full, and hash-mismatch paths.
- [x] Verify pinned revision, expected size, and SHA-256 for every artifact.
- [x] Reject archives containing unsafe path traversal or executable post-install hooks.
- [x] Store accepted license revision and installer result in the registry.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S68-005 — Publish installation progress events

| Field                | Value                                  |
| -------------------- | -------------------------------------- |
| **Ticket ID**        | S68-005                                |
| **Title**            | Publish installation progress events   |
| **Priority**         | P2                                     |
| **Type**             | UX                                     |
| **Estimated Effort** | M                                      |
| **Source Finding**   | Improvement Plan §5.11 progress events |
| **Status**           | ✅ Complete — commit `5d79991`         |

#### Context

The dashboard and Tauri shell need durable progress for downloads and verification. Events must remain useful after a restart and must never contain model secrets or repository text.

#### Acceptance Criteria

- [x] Emit `model.install.started`, `model.install.progress`, `model.install.verified`, and `model.install.failed`.
- [x] Include request ID, recipe ID, bytes, percentage when known, status, and error code.
- [x] Make repeated requests idempotent by request ID.
- [x] Persist the final state even when the event transport disconnects.
- [x] Add tests for cancellation, reconnect, and failed-install event ordering.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Execution Summary

- Added conservative CPU/RAM/accelerator hardware profiling with explicit unknown states.
- Added deterministic preset recommendations with resource limits and human-readable exclusion reasons.
- Added restart-safe model descriptors, recipes, artifacts, and lifecycle state persistence in SQLite.
- Added consent-gated, SHA-256-verified, atomic artifact installation with failure cleanup.
- Added idempotent progress events with monotonic sequence numbers and sensitive-detail redaction.
- Focused tests reached 55 model tests and 90 storage tests; the final full health check passed with 1,492 Rust tests and 62 dashboard tests.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-68): add secure model installation and hardware profiling (p1)"

- S68-001: Profile CPU, RAM, GPU, and NPU hardware (Improvement Plan §5.6)
- S68-002: Implement explainable model recommendations (Improvement Plan §5.4)
- S68-003: Persist model registry and lifecycle states (Improvement Plan §5.11)
- S68-004: Install artifacts with explicit consent and verification (Improvement Plan §5.9)
- S68-005: Publish installation progress events (Improvement Plan §5.11)
```

