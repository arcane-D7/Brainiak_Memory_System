# Model Platform Release Report — Sprint 75 Gate

**Date:** 2026-08-29
**Scope:** Model platform (catalog S67 → installer S68 → ONNX S69 → stacks S70 →
accelerated backends S71 → index manager S72 → control plane S73 →
benchmarks S74 → hardening S75).

## 1. Verified Invariants (tested, passing)

| Invariant | Evidence |
|---|---|
| Zero unconsented downloads/loads | Installer requires license AND download consent before source access; runtime adapters fail closed without a provisioned backend; activation requires explicit `load_consent=true` |
| No invalid capability→role binding | `RoleBinding::validate` + storage-level rejection tested (`invalid_capability_binding_is_rejected`) |
| Zero mixed vector generations | Vector-space manifest identity + ANN generation isolation (S72) |
| Resident stacks within budget | `ModelStackManager` admission; API test `test_model_stack_admission_uses_role_budget_and_persists_failed_activation` |
| Data-flow policy enforced | `DataFlowPolicy::LocalOnly` default; remote recipe under local-only rejected; local recipe cannot inherit remote confirmation; enforced at binding save AND stack activation |
| Idempotent lifecycle | All mutating model endpoints keyed by request ID; repeated calls return the original response |
| Removal safety | DELETE refuses active-stack models without `confirm_deactivation`; deactivates first when confirmed |
| Crash consistency | Installer atomic rename; `recovery::cleanup_orphan_partials` removes interrupted `.partial` directories without touching verified installs |
| Audit trail | `model.install`, `model.delete`, `model.stack.activate`, `model.stack.deactivate`, `model.benchmark.promote` recorded with sanitized details (no secrets, no repository text — adversarial test included) |
| Evidence promotion integrity | Synthetic evidence cannot become `device_certified`/`production_recommended`; promotion supersedes older runs exclusively; failed runs preserved |
| Progress event redaction | Control chars stripped, secrets/URLs → `[redacted]`, percentages bounded; latest-event retention for reconnect |

## 2. Actual Providers and Devices

| Combination | Status |
|---|---|
| GGUF + llama.cpp + GGML Vulkan + **Intel Arc B390** | **DEVICE CERTIFIED 2026-08-30** — p50 17.3 ms, Recall@1 100%, 7105 tok/s (llama-bench) |
| IR int8 + OpenVINO 2026.3.1 + **Intel AI Boost NPU** | **DEVICE CERTIFIED 2026-08-30** — p50 91.2 ms, Recall@1 100%, cosine 1.0000 vs CPU |
| IR int8 + OpenVINO 2026.3.1 + **Intel Arc B390** | **DEVICE CERTIFIED 2026-08-30** — p50 24.7 ms, Recall@1 100%, cosine 1.0000 vs CPU |
| GGUF + llama.cpp + GGML CPU | **DEVICE CERTIFIED 2026-08-30** — p50 22.3 ms, Recall@1 100% |
| ONNX Runtime CPU | Executed and verified (S69 native path, session metrics) |
| Windows AI / Phi Silica | Facade fail-closed off-Windows and without smoke test; generation/summarization roles only |

Full matrix, hashes, and reproduction steps:
[device certification report](device-certification-qwen3-gguf-cpu-2026-08-30.md).

No silent fallback is possible: explicit NPU/GPU requests with absent providers
return `UnsupportedFeature` rather than degrading to CPU.

## 3. Tested Models

| Model | Recipe | Evidence status |
|---|---|---|
| Qwen3-Embedding-0.6B | OpenVINO INT8 / ONNX INT8 / GGUF Q4_K_M / **GGUF Q8_0 (new)** | Catalog metadata + fixture hashes; real hashes obtainable via `scripts/provision-qwen3-embedding.ps1` |
| Qwen3-Embedding-0.6B-Model2Vec | ONNX | Catalog metadata; static-distillation limitation declared |
| BGE-Reranker-v2-M3 | ONNX INT8 | Catalog metadata; bounded reranker role declared |
| OpenAI-compatible provider | Remote | First-class; never bundled; secret refs only |

## 4. Retrieval Quality Measurement

- Deterministic repo-derived corpus (`brainiak_bench::repo_corpus`): queries from
  test symbols → implementation files as ground truth; time-split holdout by
  stable hash; slices (language/code/memory/mixed).
- Metrics implemented and unit-tested: Recall@1/5/10/20, MRR, nDCG,
  candidate recall; latency p50/p95; RSS/disk/power/cache fields.
- Documents expose path + symbol names only — no repository source text enters
  benchmark artifacts.
- BM25 baseline available via `brainiak_search::bm25_rank`; feature-hashing and
  native-embedding comparisons require the provisioned model (below).

## 5. Packaging (S75-004)

Current state: Tauri v2 + NSIS `currentUser` install mode, custom template and
hooks, webview2 pinned, CSP restricts API to loopback 7747.

Determined distribution modes (documented decision):
1. **Base installer (default):** no model weights, no runtime DLLs, no sidecar.
   Optional model packs are user-selected at runtime via the control plane.
2. **Optional runtime pack (separate download):** ONNX Runtime / OpenVINO
   runtime / llama-server binaries land in an app-owned directory; never
   silently bundled into the minimal installer.
3. **Windows AI:** requires package identity (MSIX with identity, or
   external-location with explicit app manifest registration). Tauri/NSIS alone
   does not grant the identity Windows AI needs — enable only after S75-004
   clean-install validation on a target machine.

Open gaps (require a clean Windows machine; cannot be validated in this dev
environment): DLL load probing, provider registration, uninstall completeness,
offline artifact install from the provisioned manifest.

## 6. Release Gate Verdict

- `pwsh -File scripts/health-check.ps1` — **PASSING** at time of writing
  (1581 Rust tests, 66 dashboard tests, clippy 0 warnings, TSC, Biome).
- `-WithBench` — **PASSING** (validated 2026-08-29, commit `c52ea8a` and after).
- `-WithUI` — pending final run after S75 documentation commit.
- `production_recommended` for any recipe — **NOT GRANTED**. Blocked by:
  1. No real Qwen3 artifact hashes registered (fixture zeros remain in the
     embedded catalog until provisioning runs).
  2. No NPU/GPU device evidence (S71/S74-004).
  3. No native-embedding retrieval benchmark vs BM25 baseline on the repo
     corpus (requires provisioned model).

Everything above is testable only with a provisioned runtime + model; the
system stays honest and fail-closed until then.
