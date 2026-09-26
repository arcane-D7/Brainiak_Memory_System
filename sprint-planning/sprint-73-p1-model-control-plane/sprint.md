# Sprint 73 — P1 Model Control Plane: REST API and Dashboard

## Sprint Metadata

| Field                 | Value                                                                                                                                                           |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Model Control Plane and Dashboard                                                                                                                               |
| **Sprint Goal**       | Expose catalog discovery, recommendations, installation, role bindings, stack activation, runtime state, and benchmark progress through REST and the dashboard. |
| **Duration Estimate** | ~2 weeks                                                                                                                                                        |
| **Priority**          | P1                                                                                                                                                              |
| **Sprint Type**       | UX                                                                                                                                                              |
| **Primary Owner**     | API and dashboard platform                                                                                                                                      |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.7 and 12 Phase 7                  |
| **Depends On**        | Sprint 68 and Sprint 70                                                                                                                                         |
| **Status**            | ✅ Complete — API/dashboard implementation and full health check passed; target-device certification remains in S74 |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The current dashboard API has provider operations at `apps/dashboard/src/api.ts:164-173` and embedding configuration near `apps/dashboard/src/api.ts:435`, but no model catalog, stack preview, or installed-model lifecycle surface. Users therefore cannot see a model's area of operation or choose whether it remains loaded.

This sprint creates the user-facing control plane. Every action must make capabilities, resource costs, privacy, limitations, current status, and fallback behavior visible before activation.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Execution Summary

- S73-001: catalog, detail, installed-state, and explainable recommendation endpoints are authenticated and covered by API tests.
- S73-002: install/update, enable/disable, load/unload, benchmark, and delete endpoints require request IDs; verified installation, runtime, failure, and active-stack states are kept separate. Removal requires explicit deactivation confirmation.
- S73-003: stack listing, preview, activation, and deactivation use persisted role bindings and `ModelStackManager` admission/lifecycle APIs. Snapshots are persisted, consent is explicit, and unavailable runtimes fail closed.
- S73-004: the dashboard includes a capability-aware Model Management page with role, recipe, hardware, resource, privacy/consent, installation, residency, stack, and destructive-action controls.
- S73-005: sanitized progress events retain the latest event by request ID and are reconciled by dashboard polling after reload/reconnect.
- Validation: `pwsh -File scripts/health-check.ps1` passed on 2026-08-29 with CHECK, RUST-TEST (1569), CLIPPY (0 warnings), TSC, DASH-TEST (63), and BIOME all passing.
- Limitation: the default API runtime adapter is deliberately fail-closed until a provisioned ONNX/OpenVINO/llama.cpp/Windows AI backend is selected and certified; no local model is loaded implicitly.

## Tickets

### S73-001 — Add model catalog and recommendation endpoints

| Field                | Value                                          |
| -------------------- | ---------------------------------------------- |
| **Ticket ID**        | S73-001                                        |
| **Title**            | Add model catalog and recommendation endpoints |
| **Priority**         | P1                                             |
| **Type**             | Feature                                        |
| **Estimated Effort** | M                                              |
| **Source Finding**   | Improvement Plan §5.7 catalog API              |
| **Status**           | ✅ Complete                                    |

#### Context

Clients need stable machine-readable discovery before installation. The API must distinguish descriptors, recipes, installed state, recommendations, and hardware explanations.

#### Acceptance Criteria

- [ ] Add `GET /api/v1/models/catalog` and `GET /api/v1/models/catalog/{model_id}`.
- [ ] Add `GET /api/v1/models/installed` and `GET /api/v1/models/recommendations`.
- [ ] Return capabilities, role compatibility, language, dimensions, quantization, runtime, hardware, license, limitations, tests, disk, and RAM.
- [ ] Return recommendation exclusions and scoring explanations.
- [ ] Validate workspace/user policy before exposing remote or local choices.
- [ ] Add API serialization and authorization tests.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S73-002 — Add installation and runtime lifecycle endpoints

| Field                | Value                                            |
| -------------------- | ------------------------------------------------ |
| **Ticket ID**        | S73-002                                          |
| **Title**            | Add installation and runtime lifecycle endpoints |
| **Priority**         | P1                                               |
| **Type**             | Feature                                          |
| **Estimated Effort** | L                                                |
| **Source Finding**   | Improvement Plan §5.7 model lifecycle API        |
| **Status**           | ✅ Complete                                      |

#### Context

The user needs explicit actions for install, enable, disable, load, unload, update, benchmark, and removal. These must not collapse into one ambiguous toggle.

#### Acceptance Criteria

- [ ] Add install, enable, disable, load, unload, benchmark, and delete endpoints.
- [ ] Require idempotency/request IDs for mutating operations.
- [ ] Return persisted states separately: installed, verified, enabled, active, loaded, always-loaded, and failed.
- [ ] Return actionable conflict and budget errors before runtime mutation.
- [ ] Prevent delete while a required active session is in use unless the user confirms deactivation.
- [ ] Add endpoint tests for repeated, concurrent, cancelled, and failed operations.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S73-003 — Add stack preview and activation endpoints

| Field                | Value                                      |
| -------------------- | ------------------------------------------ |
| **Ticket ID**        | S73-003                                    |
| **Title**            | Add stack preview and activation endpoints |
| **Priority**         | P1                                         |
| **Type**             | Feature                                    |
| **Estimated Effort** | L                                          |
| **Source Finding**   | Improvement Plan §5.3 and §5.7 stack API   |
| **Status**           | ✅ Complete                                |

#### Context

Preset activation must show exactly which embedding, reranker, summarizer, and generation roles will be installed or loaded. A preview is required before `AlwaysLoaded` can change resource usage.

#### Acceptance Criteria

- [ ] Add `GET /api/v1/model-stacks` and `POST /api/v1/model-stacks/preview`.
- [ ] Add `POST /api/v1/model-stacks/activate` and `POST /api/v1/model-stacks/deactivate`.
- [ ] Return per-role model, capability, load policy, execution provider, and resource estimates.
- [ ] Return aggregate disk/RAM/power cost and admission result.
- [ ] Require explicit consent fields for downloads and resident loading.
- [ ] Add tests for remote-only, balanced, NPU, low-latency, and custom stacks.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S73-004 — Build capability-aware model management UI

| Field                | Value                                      |
| -------------------- | ------------------------------------------ |
| **Ticket ID**        | S73-004                                    |
| **Title**            | Build capability-aware model management UI |
| **Priority**         | P1                                         |
| **Type**             | UX                                         |
| **Estimated Effort** | L                                          |
| **Source Finding**   | Improvement Plan §5.1 and §5.7 dashboard   |
| **Status**           | ✅ Complete                                |

#### Context

The UI must answer the user's core question: what area does this model cover? It must show whether a model is embedding, reranker, generator, or multi-capability, and whether it is merely installed or currently resident.

#### Acceptance Criteria

- [ ] Add a model catalog page with capability badges and role compatibility.
- [ ] Show languages, code support, context, dimensions, pooling, normalization, quantization, runtime, hardware, license, privacy, limitations, test level, disk, and RAM.
- [ ] Show installed, verified, enabled, active, loaded, always-loaded, and failed states separately.
- [ ] Show current stack membership and `OnDemand`, `KeepWarm`, or `AlwaysLoaded` policy.
- [ ] Provide install, enable, disable, load, unload, activate, benchmark, update, and remove actions with confirmation where destructive.
- [ ] Add loading, progress, empty, failure, budget-rejected, and offline states with accessible controls.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S73-005 — Display live installation and stack progress

| Field                | Value                                        |
| -------------------- | -------------------------------------------- |
| **Ticket ID**        | S73-005                                      |
| **Title**            | Display live installation and stack progress |
| **Priority**         | P2                                           |
| **Type**             | UX                                           |
| **Estimated Effort** | M                                            |
| **Source Finding**   | Improvement Plan §5.11 progress events       |
| **Status**           | ✅ Complete                                  |

#### Context

Downloads, compilation, loading, eviction, and benchmarking can take longer than a normal request. The dashboard needs event-driven progress while the persisted API state remains authoritative after reconnect.

#### Acceptance Criteria

- [ ] Subscribe to Tauri events or SSE for install, activation, load, unload, fallback, and benchmark progress.
- [ ] Reconcile live events with persisted state after reconnect or application restart.
- [ ] Show bytes, percentage, current phase, provider/device, and actionable failure code.
- [ ] Avoid displaying secrets or repository content in progress details.
- [ ] Add tests for reconnect, out-of-order event, cancellation, and failed activation states.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-73): add model control plane and dashboard (p1)"

- S73-001: Add model catalog and recommendation endpoints (Improvement Plan §5.7)
- S73-002: Add installation and runtime lifecycle endpoints (Improvement Plan §5.7)
- S73-003: Add stack preview and activation endpoints (Improvement Plan §5.3)
- S73-004: Build capability-aware model management UI (Improvement Plan §5.1)
- S73-005: Display live installation and stack progress (Improvement Plan §5.11)
```

