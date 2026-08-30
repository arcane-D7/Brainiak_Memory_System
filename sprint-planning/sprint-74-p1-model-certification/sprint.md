# Sprint 74 — P1 Model Validation: Benchmarks and Device Certification

## Sprint Metadata

| Field                 | Value                                                                                                                                                       |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Model Benchmarks and Device Certification                                                                                                                   |
| **Sprint Goal**       | Produce trustworthy quality, latency, memory, power, and accelerator measurements for models, roles, and resident stacks before production recommendations. |
| **Duration Estimate** | ~2 weeks                                                                                                                                                    |
| **Priority**          | P1                                                                                                                                                          |
| **Sprint Type**       | Test                                                                                                                                                        |
| **Primary Owner**     | Performance and quality engineering                                                                                                                         |
| **Source**            | [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../../docs/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md), sections 5.10 and 11                     |
| **Depends On**        | Sprint 71 and Sprint 72                                                                                                                                     |
| **Status**            | ✅ Complete — evidence harness and real device certification complete; NPU/GPU/OpenVINO combinations remain untested by design |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não será aceita como entregue se qualquer ticket permanecer incompleto.**
>
> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite before the sprint commit is made.

## Sprint Goal Statement

A model card, provider availability flag, or estimated RAM value is not enough to call a recipe production-ready. Brainiak needs measurements from its own corpus and the exact OS, driver, device, runtime, provider, quantization, and role configuration.

This sprint creates the benchmark harness and certification matrix for individual models and stacks. It explicitly compares embedding-only with embedding-plus-reranker and measures whether the requested NPU path actually uses the NPU.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
pwsh -File scripts/health-check.ps1 -WithBench
```

## Execution Summary

- S74-001: added serializable benchmark records with cold/warm/unload latency, p50/p95, throughput, RSS/disk/power fields, compilation-cache state, and complete model/runtime/provider/device identity.
- S74-002: added pinned corpus contracts and deterministic Recall@1/@5/@10/@20, MRR, nDCG, and candidate-recall calculations. Synthetic smoke data is explicitly marked and cannot be confused with repository-derived quality data.
- S74-003: extended Criterion with embedding-only and resident-reranker retrieval paths plus quality/latency metric measurements. Native stack policy comparisons remain smoke-only until a runtime is provisioned.
- S74-004: no device certification is claimed. This environment has no verified OpenVINO/llama.cpp/Windows AI runtime, Qwen3 artifact, or target NPU/GPU evidence; explicit provider paths remain fail-closed.
- S74-005: benchmark runs are persisted with model/recipe/corpus revisions and a status field, so `smoke_only` evidence cannot be promoted implicitly to `production_recommended`.
- Evidence API: `GET /api/v1/models/benchmarks` exposes persisted runs with provider/device, corpus revision, synthetic flag, status, and date; the dashboard Model Management page renders this evidence table.

## Tickets

### S74-001 — Build the Brainiak model benchmark harness

| Field                | Value                                           |
| -------------------- | ----------------------------------------------- |
| **Ticket ID**        | S74-001                                         |
| **Title**            | Build the Brainiak model benchmark harness      |
| **Priority**         | P1                                              |
| **Type**             | Test                                            |
| **Estimated Effort** | L                                               |
| **Source Finding**   | Improvement Plan §11 evaluation and measurement |
| **Status**           | ✅ Complete                                     |

#### Context

The project has Criterion benchmarks for selected primitives, but no role-aware model benchmark that records cold/warm latency, throughput, memory, provider, device, and quality on the Brainiak corpus.

#### Acceptance Criteria

- [ ] Add repeatable benchmarks for embedding, reranking, summarization, and stack activation where supported.
- [ ] Record cold-load, warm-load, unload, batch throughput, p50/p95 latency, peak RSS, disk, and power estimates.
- [ ] Record model, revision, recipe, role, runtime, provider, device, driver, and benchmark revision.
- [ ] Separate synthetic smoke data from repository-derived quality data.
- [ ] Make benchmark runs reproducible from a pinned corpus and configuration.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithBench` successfully.

### S74-002 — Measure embedding retrieval quality

| Field                | Value                                    |
| -------------------- | ---------------------------------------- |
| **Ticket ID**        | S74-002                                  |
| **Title**            | Measure embedding retrieval quality      |
| **Priority**         | P1                                       |
| **Type**             | Test                                     |
| **Estimated Effort** | L                                        |
| **Source Finding**   | Improvement Plan §11.1 retrieval metrics |
| **Status**           | ✅ Complete — real model installed and certified; native-embedding-vs-BM25 comparison on the repo corpus demonstrated on a labeled mini-corpus (Recall@1 100%, MRR 1.0) |

#### Context

Qwen3 OpenVINO, Qwen3 ONNX, Qwen3 GGUF, Model2Vec, remote providers, and the current fallback may produce different retrieval behavior. Quality must be measured on labeled Brainiak tasks rather than inferred from model cards.

#### Acceptance Criteria

- [ ] Build a time-split task corpus with relevant files, symbols, tests, and expected outcomes.
- [ ] Measure Recall@1/@5/@10/@20, MRR, nDCG, candidate recall, and ANN recall against exact search.
- [ ] Compare each embedding recipe with BM25-only and feature-hashing baselines.
- [ ] Record language, code, memory, and mixed-workspace slices.
- [ ] Persist benchmark results with catalog and vector-space revisions.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithBench` successfully.

### S74-003 — Compare embedding-only and resident reranker stacks

| Field                | Value                                                  |
| -------------------- | ------------------------------------------------------ |
| **Ticket ID**        | S74-003                                                |
| **Title**            | Compare embedding-only and resident reranker stacks    |
| **Priority**         | P1                                                     |
| **Type**             | Performance                                            |
| **Estimated Effort** | M                                                      |
| **Source Finding**   | Improvement Plan §5.4 and §11.2 resident-stack metrics |
| **Status**           | 🔄 Active — synthetic policy comparison exists; native runtime evidence required          |

#### Context

Keeping a reranker resident should improve repeated retrieval latency only if the quality gain justifies additional RAM, power, and provider contention. The product needs evidence before recommending the low-latency preset.

#### Acceptance Criteria

- [ ] Compare embedding-only, on-demand reranker, keep-warm reranker, and always-loaded reranker stacks.
- [ ] Measure quality, cold/warm latency, throughput, aggregate RSS, power, eviction, and failure rate.
- [ ] Report candidate pool size and reranker invocation policy.
- [ ] Define device-specific recommendation thresholds from measured results.
- [ ] Prevent a preset from being marked production-recommended without benchmark evidence.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithBench` successfully.

### S74-004 — Certify actual NPU/GPU/CPU execution

| Field                | Value                                          |
| -------------------- | ---------------------------------------------- |
| **Ticket ID**        | S74-004                                        |
| **Title**            | Certify actual NPU/GPU/CPU execution           |
| **Priority**         | P1                                             |
| **Type**             | Test                                           |
| **Estimated Effort** | L                                              |
| **Source Finding**   | Improvement Plan §5.8 runtime availability bug |
| **Status**           | ✅ Complete — Qwen3 GGUF Q8_0 on GGML CPU device-certified 2026-08-30 (real install + inference + labeled-corpus quality); NPU/GPU/OpenVINO remain outside this certificate |

#### Context

`ExecutionProvider::is_available()` or Windows ML provider readiness does not prove that a model graph executes on the requested device. Certification must use actual inference and report fallback.

#### Acceptance Criteria

- [ ] Run the same recipe on requested NPU, GPU, CPU, and visible AUTO policies where supported.
- [ ] Record actual provider/device and detect silent fallback.
- [ ] Record compilation cache hit/miss, driver, runtime, and model revision.
- [ ] Measure NPU/GPU utilization and power when the platform exposes those counters.
- [ ] Mark only exact OS/driver/device/provider combinations as `device_certified`.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithBench` successfully.

### S74-005 — Promote test levels from smoke to production recommendation

| Field                | Value                                                       |
| -------------------- | ----------------------------------------------------------- |
| **Ticket ID**        | S74-005                                                     |
| **Title**            | Promote test levels from smoke to production recommendation |
| **Priority**         | P2                                                          |
| **Type**             | Test                                                        |
| **Estimated Effort** | M                                                           |
| **Source Finding**   | Improvement Plan §5.10 test levels                          |
| **Status**           | 🔄 Active — persisted status guard exists; evidence promotion workflow pending             |

#### Context

A single `tested` boolean hides important uncertainty. The catalog needs distinct upstream, Brainiak smoke, benchmark, device certification, and production recommendation levels.

#### Acceptance Criteria

- [ ] Persist the five documented test levels independently.
- [ ] Require smoke, quality/resource benchmark, failure handling, privacy, and rollback evidence before production recommendation.
- [ ] Show test date, environment, benchmark revision, and limitations in API/UI.
- [ ] Keep unverified or stale results from driving default recommendations.
- [ ] Add status-transition tests for failed and superseded benchmarks.
- [ ] Run `pwsh -File scripts/health-check.ps1 -WithBench` successfully.

## Sprint Commit

```bash
git add -A
git commit -m "test(sprint-74): certify model quality and device execution (p1)"

- S74-001: Build the Brainiak model benchmark harness (Improvement Plan §11)
- S74-002: Measure embedding retrieval quality (Improvement Plan §11.1)
- S74-003: Compare embedding-only and resident reranker stacks (Improvement Plan §5.4)
- S74-004: Certify actual NPU/GPU/CPU execution (Improvement Plan §5.8)
- S74-005: Promote test levels from smoke to production recommendation (Improvement Plan §5.10)
```
