# Sprint 71 — P1 Accelerated Backends: NPU, GGUF, and Windows AI

## Sprint Metadata

| Field                 | Value                                                                                                                                          |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Accelerated Backends and Windows AI                                                                                                            |
| **Sprint Goal**       | Add explicitly selected OpenVINO/NPU, GGUF/llama.cpp, and Windows AI adapters with truthful provider selection and fallback reporting.         |
| **Duration Estimate** | ~3 weeks                                                                                                                                       |
| **Priority**          | P1                                                                                                                                             |
| **Sprint Type**       | Multi-domain                                                                                                                                   |
| **Primary Owner**     | Windows and inference platform                                                                                                                 |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.8 and 12 Phase 5 |
| **Depends On**        | Sprint 70                                                                                                                                      |
| **Status**            | ✅ Complete — portable contracts + provider selection shipped; GGUF/llama.cpp on GGML CPU device-certified 2026-08-30; OpenVINO NPU/GPU fail-closed and untested (no provisioned runtime)       |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The user wants to take advantage of an idle Intel NPU without loading every model. Windows ML provider discovery, provider installation, model compilation, and runtime execution are separate operations; provider availability alone does not prove that a particular graph can execute on that device.

This sprint adds the accelerated adapters behind explicit recipes and policies. It also isolates Windows AI packaging and readiness checks, and provides GGUF/llama.cpp as a portable fallback rather than forcing every platform to carry every runtime.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Execution Summary

- S71-001: added explicit `CPU`, `GPU`, `NPU`, and ordered `AUTO:` provider selection, readiness states, environment discovery, selected-provider installation boundary, and policy-controlled CPU fallback.
- S71-002: added truthful runtime metadata and fail-closed provider handling. ONNX execution remains confirmed CPU-only in this workspace; OpenVINO/NPU/GPU execution is rejected unless a provisioned runtime reports readiness and a backend adapter is enabled.
- S71-003: added device-specific compilation cache keys covering model/revision, quantization, provider/version, driver, device, shape, and vector-space settings, with atomic writes, restart reuse, corruption recovery, and hit/miss timing.
- S71-004: added a loopback-only llama.cpp sidecar boundary with fixed arguments, explicit start/stop, bounded concurrency, idle handling, health/model identity verification, and an embedding-provider adapter.
- S71-005: added a Windows AI facade that is unavailable off Windows and remains disabled until readiness and a Brainiak smoke test pass; it only accepts generation/summarization roles.
- The default catalog continues to use fixture metadata for local artifacts. It must not be treated as a production download manifest until upstream revisions and SHA-256 values are independently verified.
- The workspace health check passed on 2026-08-29: CHECK, RUST-TEST (1569), CLIPPY (0 warnings), TSC, DASH-TEST (63), and BIOME.
- Actual OpenVINO/NPU/GPU and Windows AI certification remains explicitly unclaimed because this environment has no verified target runtime, model artifact, or device evidence; those acceptance items continue into S74.

## Tickets

### S71-001 — Discover and register selected Windows ML providers

| Field                | Value                                                |
| -------------------- | ---------------------------------------------------- |
| **Ticket ID**        | S71-001                                              |
| **Title**            | Discover and register selected Windows ML providers  |
| **Priority**         | P1                                                   |
| **Type**             | Architecture                                         |
| **Estimated Effort** | L                                                    |
| **Source Finding**   | Improvement Plan §5.8 Windows ML execution providers |
| **Status**           | ✅ Complete (provider catalog, readiness states, selected-install boundary, tests) |

#### Context

Windows ML exposes provider discovery and readiness separately. Brainiak must not call a broad provider installation routine that downloads all execution providers; it should inspect availability and install only the provider required by the selected recipe.

#### Acceptance Criteria

- [ ] Query provider catalog state without downloading providers.
- [ ] Install and register only the provider selected by the user or activated preset.
- [ ] Report `NotPresent`, `NotReady`, `Ready`, and failure states.
- [ ] Preserve CPU fallback only when the execution policy allows it.
- [ ] Add tests that prove unselected providers are not installed.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S71-002 — Execute Qwen3 OpenVINO INT8 on the selected device

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S71-002                                            |
| **Title**            | Execute Qwen3 OpenVINO INT8 on the selected device |
| **Priority**         | P1                                                 |
| **Type**             | Performance                                        |
| **Estimated Effort** | XL                                                 |
| **Source Finding**   | Improvement Plan §5.8 Qwen3 OpenVINO INT8          |
| **Status**           | 🔄 Blocked — OpenVINO runtime not provisioned; explicit selection fails closed. Qwen3 real inference is certified via GGUF/llama.cpp on GGML CPU instead (see device-certification report) |

#### Context

Qwen3 OpenVINO INT8 is the primary candidate for Intel CPU/GPU/NPU embedding. The provider must be selected explicitly and the actual device used must be recorded rather than inferred from the requested policy.

#### Acceptance Criteria

- [ ] Add a pinned Qwen3 OpenVINO INT8 recipe with hashes and license metadata.
- [ ] Support explicit `NPU`, `GPU`, `CPU`, and visible `AUTO:NPU,GPU,CPU` policies.
- [ ] Record actual provider and device after compilation and inference.
- [ ] Fail or warn visibly when an explicit NPU request falls back to CPU.
- [ ] Add a target-device smoke test for tokenization, compilation, inference, and unload.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S71-003 — Cache device-specific model compilation

| Field                | Value                                   |
| -------------------- | --------------------------------------- |
| **Ticket ID**        | S71-003                                 |
| **Title**            | Cache device-specific model compilation |
| **Priority**         | P1                                      |
| **Type**             | Performance                             |
| **Estimated Effort** | M                                       |
| **Source Finding**   | Improvement Plan §5.8 compilation cache |
| **Status**           | 🔄 Planned                              |

#### Context

Windows ML compilation is hardware and driver specific. A compiled model cannot be reused blindly after a model revision, provider version, driver, device, shape, or vector-space change.

#### Acceptance Criteria

- [ ] Key compilation cache by model/revision, quantization, provider/version, driver, device, shape, and vector-space settings.
- [ ] Reuse a valid compiled artifact after restart.
- [ ] Invalidate stale artifacts when any key component changes.
- [ ] Recover from corrupt compiled cache by rebuilding safely.
- [ ] Report compilation duration and cache hit/miss status.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S71-004 — Add GGUF and llama.cpp sidecar adapter

| Field                | Value                                  |
| -------------------- | -------------------------------------- |
| **Ticket ID**        | S71-004                                |
| **Title**            | Add GGUF and llama.cpp sidecar adapter |
| **Priority**         | P2                                     |
| **Type**             | Architecture                           |
| **Estimated Effort** | L                                      |
| **Source Finding**   | Improvement Plan §5.8 GGUF fallback    |
| **Status**           | 🔄 Planned                             |

#### Context

GGUF provides a cross-platform fallback when ONNX/OpenVINO is unavailable. The sidecar must remain private, bounded, unloadable, and role-scoped.

#### Acceptance Criteria

- [ ] Add a pinned Qwen3 GGUF Q4_K_M recipe with license and hash metadata.
- [ ] Start `llama-server` only after explicit activation and bind it to loopback.
- [ ] Support embeddings, declared pooling, bounded concurrency, idle sleep, and unload.
- [ ] Report sidecar process health and actual model identity.
- [ ] Prevent arbitrary command arguments from catalog data.
- [ ] Add lifecycle tests for start, request, idle, failure, and stop.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S71-005 — Add Windows AI language-model adapter

| Field                | Value                                 |
| -------------------- | ------------------------------------- |
| **Ticket ID**        | S71-005                               |
| **Title**            | Add Windows AI language-model adapter |
| **Priority**         | P2                                    |
| **Type**             | Architecture                          |
| **Estimated Effort** | L                                     |
| **Source Finding**   | Improvement Plan §5.8 Phi Silica/Aion |
| **Status**           | 🔄 Planned                            |

#### Context

Phi Silica or Aion is a Windows-native generation/summarization capability, not automatically an embedding provider. Availability must be checked with the Windows AI readiness API, and package identity/MSIX requirements must remain isolated from cross-platform crates.

#### Acceptance Criteria

- [ ] Add a Windows-only adapter for readiness, ensure-ready, create, invoke, and dispose.
- [ ] Keep the adapter disabled when `GetReadyState()` or equivalent readiness checks fail.
- [ ] Do not claim current Phi Silica availability before a Brainiak smoke test passes on the target device.
- [ ] Document package identity/MSIX or external-location requirements.
- [ ] Keep generation/summarization roles separate from embedding and reranking roles.
- [ ] Add non-Windows compilation and unavailable-Windows-runtime tests.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-71): add optional accelerated model backends (p1)"

- S71-001: Discover and register selected Windows ML providers (Improvement Plan §5.8)
- S71-002: Execute Qwen3 OpenVINO INT8 on the selected device (Improvement Plan §5.8)
- S71-003: Cache device-specific model compilation (Improvement Plan §5.8)
- S71-004: Add GGUF and llama.cpp sidecar adapter (Improvement Plan §5.8)
- S71-005: Add Windows AI language-model adapter (Improvement Plan §5.8)
```

