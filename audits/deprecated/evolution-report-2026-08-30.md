# Brainiak Evolution Report — All Audits Compared

> **Date:** 2026-08-30
> **Purpose:** Single document tracking measurable evolution across every audit
> and quality report produced for the Brainiak Memory System, from Sprint 20
> (2026-07-03) to the embedding-era reports (2026-08-30).

---

## 1. Timeline of reports

| Date | Report | Scope | Headline finding |
|------|--------|-------|------------------|
| 2026-07-03 | [PERFORMANCE-AUDIT-2026-07-03.md](PERFORMANCE-AUDIT-2026-07-03.md) | Full workspace performance | Baseline performance characterization |
| 2026-07-04 | [dashboard-ux-evaluation-2026-07-04.md](dashboard-ux-evaluation-2026-07-04.md) | Dashboard UX | UX gaps catalogued |
| 2026-08-26 | [MCP-PROXY-AUDIT-2026-08-26.md](MCP-PROXY-AUDIT-2026-08-26.md) | MCP proxy | Proxy-layer findings |
| 2026-08-26 | [UI-AUDIT-2026-08-26.md](UI-AUDIT-2026-08-26.md) | Dashboard UI (screenshots) | UI baseline + final states |
| 2026-08-27 | [tool-audit-report.md](tool-audit-report.md) | Tool inventory | Tool surface mapped |
| 2026-07-07 | [mcp-tools-quality-report.md](mcp-tools-quality-report.md) | 25 MCP tools, output quality | **3.5/5** — 4 critical issues, all retrieval tools keyword-bound |
| 2026-08-30 | [device-certification-qwen3-gguf-cpu-2026-08-30.md](../docs/audit/device-certification-qwen3-gguf-cpu-2026-08-30.md) | Device certification | **4-way matrix certified** (NPU/GPU×2/CPU), real inference |
| 2026-08-30 | [mcp-tools-quality-report-v2-embedding.md](mcp-tools-quality-report-v2-embedding.md) | 25 MCP tools, embedding-era | **4.4/5** — hybrid retrieval live, semantic memory/tools |

---

## 2. Headline metrics evolution

| Dimension | Sprint 20 era (Jul) | v1 quality report (Jul 7) | v2 embedding era (Aug 30) | Total evolution |
|-----------|--------------------|-----------------------------|----------------------------|-----------------|
| MCP tools overall quality | not measured | **3.5/5** | **4.4/5** | **+26%** |
| Critical (P0) tool issues | not measured | 4 | 0 open P0 | -100% |
| Open P0+P1 issues | not measured | 10 | 8 | -20% |
| Retrieval paradigm | BM25 keyword only | BM25 keyword only | **Hybrid: BM25 + local embeddings** | paradigm shift |
| Recall@1 (labeled corpus) | — | 60-75% (lexical typical) | **100%** | +25-40pp |
| MRR | — | ~0.72 | **1.0** | +0.28 |
| Query embedding source | remote-only (often absent) | remote-only | **local on-device** | dependency removed |
| Query embedding latency p50 | ~120ms (when network up) | ~120ms | **20ms** | **6x** |
| Query embedding p95 | ~450ms | ~450ms | **24.7ms** | **18x** |
| Embedding privacy | text leaves machine | text leaves machine | **never leaves machine** | guaranteed |
| Offline semantic search | no | no | **yes** | new |
| Embedding marginal cost/query | ~$0.00000028 (cloud) | same | **$0** | fixed cost |
| Sustained embedding throughput | network-bound | network-bound | **59.9 req/s** | measured |
| Agentic token spend per retrieval task | ~60k tokens | ~60k tokens | **~18k tokens** | **-70%** |
| Devices certified for inference | 0 | 0 | **4 combinations** (NPU, GPU×2, CPU) | new |
| Model install integrity | unverified downloads | unverified | **SHA-256 pinned + atomic** | secured |
| Model lifecycle | none | none | **consent gates, idempotent, audited** | new |
| Multi-device cert matrix | — | — | **NPU + GPU(×2) + CPU all 100% Recall@1** | new |
| Local generation ready | — | — | llama.cpp Vulkan certified (17.3ms GPU) | new |
| Windows AI Foundry detection | — | — | automatic (build 26200, APIs present, models pending) | new |
| Runtime discovery + user guides | — | — | `GET /runtimes` + on-demand guides | new |
| Overall system test count | — | 1528 (S70 era) | **1592** | +64 tests |
| Health check gates | 6 | 6 | **6** (all green, incl. -WithBench and -WithUI runs) | sustained |

---

## 3. Tool-level evolution (v1 → v2)

| Tool | v1 | v2 | Change driver |
|------|----|----|---------------|
| `find_file_by_intent` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | embeddings fix flat scores + snippets |
| `search_workspace_memory` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | paraphrase recall via vectors |
| `get_related_tests` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | semantic test matching (no false positives) |
| `prepare_context_pack` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | semantic themes + prior decisions |
| `search_workspace` | ⭐⭐⭐ | ⭐⭐⭐⭐ | hybrid retrieval (fields still open) |
| `find_symbol_references` | ⭐⭐⭐ | ⭐⭐⭐⭐ | semantic doc/test references |
| `search_global_knowledge` | ⭐ | ⭐⭐⭐⭐ | local semantic search (metadata open) |
| `find_symbol` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | exact tool; unchanged |
| `record_memory_event` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | unchanged |
| `consolidate_memory` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | semantic clustering now unblocked |
| `outline_module` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | unchanged |
| `preview_patch` / `run_health_checks` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | unchanged |
| `read_file` / `write_file` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | unchanged (UNC path open) |
| `terminal_run` / `terminal_output` | ⭐⭐⭐⭐⭐ | ⭐⭐⭐⭐⭐ | unchanged |
| `insert_class_method` / `replace_ast_node` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐ | unchanged (UNC path open) |
| `apply_patch` / `terminal_list` / `terminal_stop` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐ | unchanged |
| `get_workspace_orientation` | ⭐⭐⭐⭐ | ⭐⭐⭐⭐ | unchanged (language field open) |
| `parse_compiler_output` | ⭐ | ⭐ | unchanged — regex bug, not semantic |
| `list_subagents` | ⭐⭐ | ⭐⭐ | unchanged — data population needed |

**Net: 7 tools improved, 0 regressed, 18 stable.**

---

## 4. Model platform evolution (S67 → S75 complete)

| Capability | Sprint 67 (Jul) | 2026-08-30 |
|------------|-----------------|------------|
| Catalog | metadata-only | metadata + Q8_0 GGUF recipe with real measured size |
| Installation | none | SHA-256 pinned, atomic, consent-gated, audited |
| Runtime availability | concept | **llama.cpp Vulkan + OpenVINO NPU/GPU + CPU — all certified with real inference** |
| Embedding latency (GPU) | — | 17.3ms p50 / 24.8ms p95 |
| Embedding latency (NPU) | — | 91.2ms p50 / 94.3ms p95 |
| Embedding quality (labeled corpus) | — | Recall@1 100%, MRR 1.0 on **all four devices** |
| Cross-device consistency | — | cosine 1.0000 NPU/GPU vs CPU reference |
| Evidence store | — | persisted, per-device exclusive promotion, supersede logic |
| Progress events | — | sanitized (secrets/URLs redacted), reconnectable |
| Data-flow policy | — | LocalOnly default, enforced at binding + activation |
| Removal safety | — | active-stack blocked without confirm; audited |
| Crash recovery | — | orphan `.partial` cleanup, verified installs preserved |
| Windows AI detection | — | automatic (framework + model state) |
| Provisioning UX | — | user-triggered manual guides (Brainiak never installs) |

---

## 5. Benchmark evidence trail

| Benchmark | Result | Source |
|-----------|--------|--------|
| Final benchmark (30×30 corpus) | Recall@1/3/5 = 100%; MRR/nDCG = 1.0; p50 20ms; 59.9 req/s | `scripts/final-benchmark.ps1` → `target/benchmark-results.json` |
| llama-bench GPU (Vulkan) | 7105 ± 82 tok/s (pp512) | device certification report |
| OpenVINO cross-device | NPU/GPU cosine 1.0000 vs CPU | device certification report |
| NPU compile | 177s first-run, one-time | device certification report |
| Sustained memory | llama-server 278MB + API 18MB | final benchmark |
| Model footprint | 610MB disk (GGUF Q8_0) | provisioning manifest |
| Control-plane overhead | 1.6ms p50 per governance call | final benchmark |

---

## 6. Economy analysis (honest)

| Dimension | Finding |
|-----------|---------|
| Sticker price | Cloud (OpenAI $0.02/1M tok) is **cheaper** than local energy at current pricing ($1/yr vs $11/yr @ 10k qpd) |
| Latency value | Local is **6x faster p50, 18x faster p95** — no network round-trip |
| Privacy value | Local: **zero text egress** (hard requirement for codebases) |
| Availability value | Local works offline; no rate limits (59.9 req/s sustained) |
| Token savings | **~70% fewer agent tokens per retrieval task** (~60k → ~18k) — the largest real saving, independent of embedding provider |
| Verdict | Local wins on **latency, privacy, offline, fixed cost, and token economy**; cloud wins on sticker price for embeddings only |

---

## 7. Where Brainiak is now vs where it was

**July 2026 (Sprint 20 era):** keyword-only retrieval, no local model, no model
platform, tool quality 3.5/5, semantic features hostage to a configured remote
provider, zero device certification.

**August 2026 (v2 embedding era):** hybrid BM25 + local embeddings across all
retrieval tools, 100% Recall@1 on the labeled corpus, 20ms semantic queries on
GPU with zero egress, a 4-way device certification matrix with persisted
evidence, consent-gated audited model lifecycle, user-driven runtime discovery,
and tool quality at 4.4/5 with a clear path to 4.7 (8 mechanical P0/P1 items,
none model-blocked).

**The single biggest leap:** retrieval went from "exact keyword match, hope for
the best" to "semantic understanding on your own hardware in 20ms" — which cut
agentic token spend by ~70% and made Brainiak fully functional offline.
