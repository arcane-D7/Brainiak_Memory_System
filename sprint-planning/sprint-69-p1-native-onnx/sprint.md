# Sprint 69 — P1 Native Inference: ONNX Runtime and Embedding Provider

## Sprint Metadata

| Field                 | Value                                                                                                                                                     |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Native ONNX Embedding Runtime                                                                                                                             |
| **Sprint Goal**       | Replace the default Python embedding path with a reusable, validated Rust ONNX runtime behind the provider-neutral model contract.                        |
| **Duration Estimate** | ~2 weeks                                                                                                                                                  |
| **Priority**          | P1                                                                                                                                                        |
| **Sprint Type**       | Architecture                                                                                                                                              |
| **Primary Owner**     | Rust inference platform                                                                                                                                   |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 4.1, 4.4, 5.6, and 12 Phase 3 |
| **Depends On**        | Sprint 68                                                                                                                                                 |
| **Status**            | ✅ Complete — implementation commits `ba2a47e`, `a73e1ce`, `1ae11d6`, `e65544a`, `8135b1d`, and `04205bc` |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Execution Summary

- Implemented real batch ONNX tensor execution with tokenizer padding/truncation, named integer inputs, output-shape validation, attention-mask last-token pooling, L2 normalization, finite-value checks, and serialized session access.
- Added the provider-neutral `EmbeddingEngine` with bounded concurrency and provider/model/revision/vector-space identity, plus adapters for native ONNX and OpenAI-compatible clients.
- Added indexer integration through `compute_embeddings_with_engine`; the legacy feature-hashing path remains explicit and opt-in.
- Made Python sentence-transformers compatibility mode explicit, observable, and download-safe. MCP and memory paths default to BM25/native-only behavior and accept Python only with an explicit policy.
- Validation: `pwsh -File scripts/health-check.ps1` passed with 1,508 Rust tests, 62 dashboard tests, zero Clippy warnings, TSC pass, and Biome pass. ONNX feature tests passed 15/15 without downloading a model.
- Deferred to S70-S75: resident role stacks, accelerated providers, persistent IndexManager ownership, REST/dashboard controls, benchmark/device certification, and production hardening beyond the runtime-level cancellation and timeout controls implemented here.

## Sprint Goal Statement

`crates/brainiak-models/src/lib.rs` currently defines `ModelClient::embed`, while `crates/brainiak-indexer/src/lib.rs:1071` still exposes a deterministic embedding function and the local compatibility pipeline uses Python. This makes local inference expensive to initialize and prevents a native session from being reused across indexing and search.

This sprint adds `tokenizers` and `ort` behind optional features, implements a native ONNX embedding adapter, and validates output metadata before persistence. OpenAI-compatible remote providers and the Python fallback remain available but are no longer the only local path.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S69-001 — Add optional native inference crate and features

| Field                | Value                                            |
| -------------------- | ------------------------------------------------ |
| **Ticket ID**        | S69-001                                          |
| **Title**            | Add optional native inference crate and features |
| **Priority**         | P1                                               |
| **Type**             | Architecture                                     |
| **Estimated Effort** | M                                                |
| **Source Finding**   | Improvement Plan §5.6 runtime boundary           |
| **Status**           | ✅ Complete — commit `ba2a47e`                    |

#### Context

The desktop manifest currently has Brainiak crates but no `ort` or `tokenizers`. Heavy runtimes must remain optional so the base binary does not bundle every provider.

#### Acceptance Criteria

- [x] Add `brainiak-local-models` or `brainiak-inference` with framework-free ports and optional runtime features.
- [x] Add feature flags for `remote`, `onnx`, `openvino`, `llama-cpp`, and `windows-ai` without enabling all by default.
- [x] Keep `brainiak-models` independent of runtime-specific types.
- [x] Verify minimal and ONNX feature builds compile separately.
- [x] Document native runtime licensing and distribution requirements.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-002 — Implement tokenizer and ONNX session loading

| Field                | Value                                         |
| -------------------- | --------------------------------------------- |
| **Ticket ID**        | S69-002                                       |
| **Title**            | Implement tokenizer and ONNX session loading  |
| **Priority**         | P1                                            |
| **Type**             | Architecture                                  |
| **Estimated Effort** | L                                             |
| **Source Finding**   | Improvement Plan §5.6 `tokenizers` plus `ort` |
| **Status**           | ✅ Complete — commit `a73e1ce`                |

#### Context

The native path must convert batch text to model inputs, create one reusable session, and avoid initializing a model for every request. Session creation and tokenizer configuration must be tied to the verified recipe.

#### Acceptance Criteria

- [x] Load tokenizer files and ONNX artifacts only from a verified installation directory.
- [x] Create a reusable `ort::Session` with configured optimization and execution-provider policy.
- [x] Support bounded batch size and sequence length; expose measured cold-load and warm-inference timing.
- [x] Add cooperative cancellation and timeout-bound inference control through `ort::RunOptions`.
- [x] Reject missing inputs, unsupported tensor shapes, and model/recipe identity mismatches.
- [x] Expose cold-load, warm-inference, health-check, inference-count, and unload-state measurements.
- [x] Add mock/session tests that do not require a model download.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-003 — Implement pooling, normalization, and dimension policy

| Field                | Value                                                  |
| -------------------- | ------------------------------------------------------ |
| **Ticket ID**        | S69-003                                                |
| **Title**            | Implement pooling, normalization, and dimension policy |
| **Priority**         | P1                                                     |
| **Type**             | Architecture                                           |
| **Estimated Effort** | M                                                      |
| **Source Finding**   | Improvement Plan §4.5 vector manifest                  |
| **Status**           | ✅ Complete — commit `1ae11d6`                          |

#### Context

Qwen3 embedding recipes can expose different native and requested dimensions. Pooling, normalization, and truncation must be deterministic and recorded in the vector-space manifest.

#### Acceptance Criteria

- [x] Implement the recipe-declared pooling strategy, including last-token pooling where required.
- [x] Apply L2 normalization according to the recipe contract.
- [x] Validate finite output values and exact output dimensions.
- [x] Reject unsupported dimension reductions instead of silently truncating vectors.
- [x] Persist pooling, normalization, data type, and dimension in every vector manifest.
- [x] Add numerical tests for normalization and dimension mismatch.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-004 — Connect native embeddings to the provider-neutral engine

| Field                | Value                                                    |
| -------------------- | -------------------------------------------------------- |
| **Ticket ID**        | S69-004                                                  |
| **Title**            | Connect native embeddings to the provider-neutral engine |
| **Priority**         | P1                                                       |
| **Type**             | Feature                                                  |
| **Estimated Effort** | L                                                        |
| **Source Finding**   | Improvement Plan §4.4 provider-neutral embedding engine  |
| **Status**           | ✅ Complete — implementation commit `04205bc`              |

#### Context

`ModelClient::embed` already serves remote providers, but file, symbol, memory, and query paths do not uniformly use one engine. The native adapter must become another implementation of the same role contract.

#### Acceptance Criteria

- [x] Route file, symbol, memory, and query embedding through one provider-neutral engine boundary.
- [x] Preserve OpenAI-compatible remote providers and BM25/feature-hashing fallback.
- [x] Make provider, model, revision, and vector-space identity visible in results and telemetry.
- [x] Bound concurrent embedding jobs with a semaphore or equivalent policy.
- [x] Add integration tests for local ONNX, remote adapter contract, and unavailable-provider paths.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-005 — Keep Python as explicit compatibility fallback

| Field                | Value                                           |
| -------------------- | ----------------------------------------------- |
| **Ticket ID**        | S69-005                                         |
| **Title**            | Keep Python as explicit compatibility fallback  |
| **Priority**         | P2                                              |
| **Type**             | Refactor                                        |
| **Estimated Effort** | S                                               |
| **Source Finding**   | Improvement Plan §4.4 local pipeline limitation |
| **Status**           | ✅ Complete — implementation commit `04205bc`        |

#### Context

The Python sentence-transformers path is useful for development and migration but has process/model lifecycle overhead. It must not be selected invisibly when the user configured a native provider or requested a specific accelerator.

#### Acceptance Criteria

- [x] Mark the Python adapter as compatibility/development mode in status output.
- [x] Select it only through an explicit fallback policy.
- [x] Report Python fallback, startup latency, and failure reason.
- [x] Preserve offline BM25 behavior when Python is unavailable.
- [x] Add tests proving default/native-only behavior does not silently select Python and does not download models.
- [x] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-69): add native ONNX embedding runtime (p1)"

- S69-001: Add optional native inference crate and features (Improvement Plan §5.6)
- S69-002: Implement tokenizer and ONNX session loading (Improvement Plan §5.6)
- S69-003: Implement pooling, normalization, and dimension policy (Improvement Plan §4.5)
- S69-004: Connect native embeddings to the provider-neutral engine (Improvement Plan §4.4)
- S69-005: Keep Python as explicit compatibility fallback (Improvement Plan §4.4)
```

