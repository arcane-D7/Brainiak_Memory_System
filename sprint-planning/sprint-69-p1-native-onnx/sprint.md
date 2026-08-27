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
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 4.1, 4.4, 5.6, and 12 Phase 3 |
| **Depends On**        | Sprint 68                                                                                                                                                 |
| **Status**            | 🔄 Planned                                                                                                                                                |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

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
| **Status**           | 🔄 Planned                                       |

#### Context

The desktop manifest currently has Brainiak crates but no `ort` or `tokenizers`. Heavy runtimes must remain optional so the base binary does not bundle every provider.

#### Acceptance Criteria

- [ ] Add `brainiak-local-models` or `brainiak-inference` with framework-free ports and optional runtime features.
- [ ] Add feature flags for `remote`, `onnx`, `openvino`, `llama-cpp`, and `windows-ai` without enabling all by default.
- [ ] Keep `brainiak-models` independent of runtime-specific types.
- [ ] Verify minimal and ONNX feature builds compile separately.
- [ ] Document native runtime licensing and distribution requirements.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-002 — Implement tokenizer and ONNX session loading

| Field                | Value                                         |
| -------------------- | --------------------------------------------- |
| **Ticket ID**        | S69-002                                       |
| **Title**            | Implement tokenizer and ONNX session loading  |
| **Priority**         | P1                                            |
| **Type**             | Architecture                                  |
| **Estimated Effort** | L                                             |
| **Source Finding**   | Improvement Plan §5.6 `tokenizers` plus `ort` |
| **Status**           | 🔄 Planned                                    |

#### Context

The native path must convert batch text to model inputs, create one reusable session, and avoid initializing a model for every request. Session creation and tokenizer configuration must be tied to the verified recipe.

#### Acceptance Criteria

- [ ] Load tokenizer files and ONNX artifacts only from a verified installation directory.
- [ ] Create a reusable `ort::Session` with configured optimization and execution-provider policy.
- [ ] Support bounded batch size, sequence length, cancellation, and timeout.
- [ ] Reject missing inputs, unsupported tensor shapes, and model/recipe identity mismatches.
- [ ] Expose cold-load, warm-load, unload, and session-health measurements.
- [ ] Add mock/session tests that do not require a model download.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-003 — Implement pooling, normalization, and dimension policy

| Field                | Value                                                  |
| -------------------- | ------------------------------------------------------ |
| **Ticket ID**        | S69-003                                                |
| **Title**            | Implement pooling, normalization, and dimension policy |
| **Priority**         | P1                                                     |
| **Type**             | Architecture                                           |
| **Estimated Effort** | M                                                      |
| **Source Finding**   | Improvement Plan §4.5 vector manifest                  |
| **Status**           | 🔄 Planned                                             |

#### Context

Qwen3 embedding recipes can expose different native and requested dimensions. Pooling, normalization, and truncation must be deterministic and recorded in the vector-space manifest.

#### Acceptance Criteria

- [ ] Implement the recipe-declared pooling strategy, including last-token pooling where required.
- [ ] Apply L2 normalization according to the recipe contract.
- [ ] Validate finite output values and exact output dimensions.
- [ ] Reject unsupported dimension reductions instead of silently truncating vectors.
- [ ] Persist pooling, normalization, data type, and dimension in every vector manifest.
- [ ] Add numerical tests for normalization and dimension mismatch.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-004 — Connect native embeddings to the provider-neutral engine

| Field                | Value                                                    |
| -------------------- | -------------------------------------------------------- |
| **Ticket ID**        | S69-004                                                  |
| **Title**            | Connect native embeddings to the provider-neutral engine |
| **Priority**         | P1                                                       |
| **Type**             | Feature                                                  |
| **Estimated Effort** | L                                                        |
| **Source Finding**   | Improvement Plan §4.4 provider-neutral embedding engine  |
| **Status**           | 🔄 Planned                                               |

#### Context

`ModelClient::embed` already serves remote providers, but file, symbol, memory, and query paths do not uniformly use one engine. The native adapter must become another implementation of the same role contract.

#### Acceptance Criteria

- [ ] Route file, symbol, memory, and query embedding through one provider-neutral engine.
- [ ] Preserve OpenAI-compatible remote providers and BM25/feature-hashing fallback.
- [ ] Make provider, model, revision, and vector-space identity visible in results and telemetry.
- [ ] Bound concurrent embedding jobs with a semaphore or equivalent policy.
- [ ] Add integration tests for local, remote, and unavailable-provider paths.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S69-005 — Keep Python as explicit compatibility fallback

| Field                | Value                                           |
| -------------------- | ----------------------------------------------- |
| **Ticket ID**        | S69-005                                         |
| **Title**            | Keep Python as explicit compatibility fallback  |
| **Priority**         | P2                                              |
| **Type**             | Refactor                                        |
| **Estimated Effort** | S                                               |
| **Source Finding**   | Improvement Plan §4.4 local pipeline limitation |
| **Status**           | 🔄 Planned                                      |

#### Context

The Python sentence-transformers path is useful for development and migration but has process/model lifecycle overhead. It must not be selected invisibly when the user configured a native provider or requested a specific accelerator.

#### Acceptance Criteria

- [ ] Mark the Python adapter as compatibility/development mode in the catalog and status output.
- [ ] Select it only through an explicit fallback policy.
- [ ] Report Python fallback, startup latency, and failure reason.
- [ ] Preserve offline BM25 behavior when Python is unavailable.
- [ ] Add a test proving native-provider failure does not cause silent unreported Python fallback.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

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
