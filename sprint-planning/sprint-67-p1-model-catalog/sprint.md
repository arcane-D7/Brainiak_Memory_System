# Sprint 67 — P1 Model Contracts and Catalog: Capability-Aware Foundation

## Sprint Metadata

| Field                 | Value                                                                                                                                                                           |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Model Contracts and Catalog                                                                                                                                                     |
| **Sprint Goal**       | Establish typed model capabilities, role contracts, vector-space manifests, and a pinned catalog that can describe local and remote models without downloading or loading them. |
| **Duration Estimate** | ~2 weeks                                                                                                                                                                        |
| **Priority**          | P1                                                                                                                                                                              |
| **Sprint Type**       | Architecture                                                                                                                                                                    |
| **Primary Owner**     | Rust platform                                                                                                                                                                   |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 4.5 and 5.1-5.3                                     |
| **Depends On**        | Sprint 66                                                                                                                                                                       |
| **Status**            | 🔄 Planned                                                                                                                                                                      |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

The improvement plan identifies that Brainiak has an embedding contract but no capability-aware catalog. A model must be distinguishable as an embedding provider, reranker, generator, summarizer, classifier, router, or an explicitly tested combination of roles. Without that metadata, the UI cannot explain model scope and the runtime can bind an incompatible model to a role.

This sprint introduces the framework-free model domain used by later installer, runtime, stack, NPU, and dashboard work. It also extends vector-space identity so changing model, revision, dimension, pooling, normalization, or runtime cannot silently mix incompatible vectors. No model artifact is downloaded or loaded in this sprint.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S67-001 — Add capability and role contracts

| Field                | Value                                     |
| -------------------- | ----------------------------------------- |
| **Ticket ID**        | S67-001                                   |
| **Title**            | Add capability and role contracts         |
| **Priority**         | P1                                        |
| **Type**             | Architecture                              |
| **Estimated Effort** | M                                         |
| **Source Finding**   | Improvement Plan §5.1 capability taxonomy |
| **Status**           | 🔄 Planned                                |

#### Context

`crates/brainiak-models/src/lib.rs` currently exposes `ModelClient::embed`, while the improvement plan requires independent embedding, reranking, generation, summarization, classification, and routing contracts. A model family name is not sufficient evidence that a model supports every role.

#### Acceptance Criteria

- [ ] Add a serializable `ModelCapability` enum covering embedding, reranker, generation, summarization, classifier, and router.
- [ ] Add a `BrainiakRole` enum with independent role bindings for those capabilities.
- [ ] Add role-specific provider traits without importing HTTP, SQLite, Tauri, or runtime-specific types into the core contract module.
- [ ] Reject a role binding when the selected descriptor does not declare that capability.
- [ ] Preserve `ModelClient::embed` compatibility for existing remote providers.
- [ ] Add unit tests for valid multi-capability models and invalid role assignments.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S67-002 — Define model descriptors and installation recipes

| Field                | Value                                             |
| -------------------- | ------------------------------------------------- |
| **Ticket ID**        | S67-002                                           |
| **Title**            | Define model descriptors and installation recipes |
| **Priority**         | P1                                                |
| **Type**             | Architecture                                      |
| **Estimated Effort** | L                                                 |
| **Source Finding**   | Improvement Plan §5.2 model descriptor and recipe |
| **Status**           | 🔄 Planned                                        |

#### Context

The catalog must expose capability, language, code support, parameters, context, dimensions, pooling, normalization, quantization, license, limitations, runtime, hardware, disk, and RAM data. These facts must be separated from the artifact recipe so one descriptor can have platform-specific recipes.

#### Acceptance Criteria

- [ ] Add `ModelDescriptor` with the documented capability, language, quality, limitation, and license fields.
- [ ] Add `ModelRecipe` with format, revision, artifact hashes, runtime, execution providers, sizes, and hardware requirements.
- [ ] Represent RAM and disk values as estimates with units and provenance.
- [ ] Represent upstream, Brainiak smoke, Brainiak benchmark, device-certified, and production-recommended statuses separately.
- [ ] Serialize and deserialize descriptors and recipes with backward-compatible schema versioning.
- [ ] Add fixtures for Qwen3 OpenVINO INT8, Qwen3 ONNX INT8, Qwen3 GGUF, Model2Vec, and OpenAI-compatible recipes.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S67-003 — Add vector-space manifest identity

| Field                | Value                                             |
| -------------------- | ------------------------------------------------- |
| **Ticket ID**        | S67-003                                           |
| **Title**            | Add vector-space manifest identity                |
| **Priority**         | P1                                                |
| **Type**             | Architecture                                      |
| **Estimated Effort** | M                                                 |
| **Source Finding**   | Improvement Plan §4.5 required embedding manifest |
| **Status**           | 🔄 Planned                                        |

#### Context

The current vector metadata is insufficient for multiple models and dimensions. The plan requires provider, model revision, quantization, dimension, metric, normalization, instruction template, chunking revision, source hash, workspace, and index generation to identify a vector generation.

#### Acceptance Criteria

- [ ] Add a versioned `VectorSpaceManifest` containing provider, model, revision, quantization, dimension, pooling, normalization, and vector-space ID.
- [ ] Include chunking/parser revision, distance metric, instruction template, workspace, and index generation in the manifest.
- [ ] Persist the manifest with every vector index generation and embedding cache key.
- [ ] Reject writes and queries with incompatible manifests before vector arithmetic occurs.
- [ ] Add migration and compatibility tests for existing vectors that lack the new fields.
- [ ] Preserve an explicit migration path for the current 384-dimensional feature-hashing fallback.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S67-004 — Validate and pin catalog revisions

| Field                | Value                                   |
| -------------------- | --------------------------------------- |
| **Ticket ID**        | S67-004                                 |
| **Title**            | Validate and pin catalog revisions      |
| **Priority**         | P1                                      |
| **Type**             | Security                                |
| **Estimated Effort** | M                                       |
| **Source Finding**   | Improvement Plan §5.2 catalog integrity |
| **Status**           | 🔄 Planned                              |

#### Context

A remote model card must not become executable runtime configuration. Catalog data needs a pinned revision, schema validation, and a trust boundary before recipes are exposed to installation or runtime code.

#### Acceptance Criteria

- [ ] Add catalog schema validation with explicit supported versions.
- [ ] Pin catalog loading to an application-approved revision or signature.
- [ ] Reject missing hashes, unsupported formats, duplicate IDs, and malformed capability declarations.
- [ ] Keep untrusted catalog text out of runtime command, path, and environment construction.
- [ ] Add tests for tampered, stale, duplicate, and unsupported catalog entries.
- [ ] Return actionable validation errors without exposing secrets.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

### S67-005 — Preserve remote provider role configuration

| Field                | Value                                                      |
| -------------------- | ---------------------------------------------------------- |
| **Ticket ID**        | S67-005                                                    |
| **Title**            | Preserve remote provider role configuration                |
| **Priority**         | P1                                                         |
| **Type**             | Architecture                                               |
| **Estimated Effort** | S                                                          |
| **Source Finding**   | Improvement Plan §4.2 and §5.7 OpenAI-compatible providers |
| **Status**           | 🔄 Planned                                                 |

#### Context

OpenAI-compatible embedding providers already work through `ModelClient::embed`. The new catalog and role system must not force users to install local models or break existing provider configuration.

#### Acceptance Criteria

- [ ] Represent OpenAI-compatible providers as catalog-compatible remote recipes without local artifacts.
- [ ] Bind remote embedding, reranking, or generation roles only when the provider contract declares support.
- [ ] Preserve secret references such as `env:EMBEDDING_API_KEY` without persisting raw keys.
- [ ] Keep remote-only operation functional when no local runtime is installed.
- [ ] Add regression tests for provider registration, embedding configuration, and role selection.
- [ ] Run `pwsh -File scripts/health-check.ps1` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-67): add capability-aware model contracts and catalog (p1)"

- S67-001: Add capability and role contracts (Improvement Plan §5.1)
- S67-002: Define model descriptors and installation recipes (Improvement Plan §5.2)
- S67-003: Add vector-space manifest identity (Improvement Plan §4.5)
- S67-004: Validate and pin catalog revisions (Improvement Plan §5.2)
- S67-005: Preserve remote provider role configuration (Improvement Plan §4.2)
```
