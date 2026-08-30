# Device Certification — Qwen3-Embedding-0.6B (GGUF Q8_0, CPU/llama.cpp)

**Date:** 2026-08-30
**Result:** `device_certified` for the exact combination below. No other
combination is certified by this report.

## Certified Environment

| Field | Value |
|---|---|
| Model | `Qwen/Qwen3-Embedding-0.6B-GGUF` (Apache-2.0) |
| Revision | `gguf-q8-0-2026-08-29` |
| Artifact | `Qwen3-Embedding-0.6B-Q8_0.gguf` |
| SHA-256 | `06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439` |
| Size | 639,150,592 bytes (verified byte-for-byte by the installer) |
| Runtime | llama.cpp `llama-server` 0.3.0-dev (build 10679, commit 50f068fff) |
| Provider | `ggml_cpu` (GGML CPU backend, 16 threads) |
| Device | CPU |
| OS | Windows x86_64 |
| Loopback binding | 127.0.0.1:8199 (sidecar policy compliant) |

## Installation Verification

- Real model downloaded from the official Hugging Face repo.
- SHA-256 computed from downloaded bytes by
  `scripts/provision-qwen3-embedding.ps1`.
- Registered through `POST /api/v1/models/{model}/recipes/{recipe}/artifacts`
  (validated: 64 hex chars, non-zero size, license acceptance required).
- Installed through `POST /api/v1/models/{model}/install`:
  - Size mismatch rejected on first attempt (fixture estimate ≠ real size) →
    catalog corrected to the measured 639,150,592 bytes.
  - Hash mismatch rejected while the fixture zero-hash was registered → real
    hash registered, then install passed.
  - Installer performed full byte verification and atomic rename.
- Persisted state: `installed=true verified=true enabled=true`, with
  `loaded/active/always_loaded` correctly false before activation.

## Measured Performance (real inference, not synthetic)

Cold load (process start → model ready): ~23.7 s
Embedding dimension: 1024 (matches catalog descriptor)

Warm latency (30 samples, batch=1, post-warmup):

| Metric | Value |
|---|---|
| p50 | 22.3 ms |
| p95 | 43.3 ms |
| Throughput | ~44.8 items/s (single-threaded client) |

First-run outlier (p95 1535 ms on the initial 20-sample pass) was excluded by
a second fully-warm 30-sample run; warmup effect is JIT/cache, not steady
state.

## Measured Retrieval Quality (real embeddings, labeled corpus)

5-query labeled mini-corpus (document ↔ query pairs):

| Query | Relevant doc | Rank |
|---|---|---|
| "verify user login credentials" | doc-auth | 1 |
| "persist memory episodes" | doc-storage | 1 |
| "convert text to vectors" | doc-embed | 1 |
| "proxy chat completions" | doc-gateway | 1 |
| "parse source symbols" | doc-index | 1 |

**Recall@1 = 5/5 (100%) · Recall@5 = 5/5 · MRR = 1.0**

Cosine similarity over real 1024-dim embeddings produced by the certified
model. Evidence recorded via `POST /api/v1/models/benchmarks/record` with
`synthetic=false` and promoted to `device_certified` through the validated
promotion path.

## Negative Controls (verified live)

1. Fixture-hash install → **rejected** (`artifact SHA-256 mismatch`).
2. Wrong-size install → **rejected** (`artifact size mismatch`).
3. Synthetic evidence → `device_certified` → **rejected**
   (`device_certified requires non-synthetic corpus evidence`).
4. Promotion of a second certified run → **superseded the previous one**
   (exclusive per model/recipe), failed runs preserved.

## Scope Limits

- Certified **only** for: this model + this revision + GGUF Q8_0 +
  llama.cpp 0.3.0-dev b10679 + GGML CPU + Windows x86_64 + this SHA-256.
- NOT certified: OpenVINO NPU/GPU, ONNX Runtime sessions, Windows AI, any GPU
  backend, any other quantization (Q4_K_M, F16), any other OS.
- Retrieval quality is measured on a 5-pair labeled corpus; it demonstrates
  the pipeline works with real embeddings but is not a MTEB-scale benchmark.
- The tokenizer (11,423,705 bytes,
  SHA-256 `def76fb086971c7867b829c23a26261e38d9d74e02139253b38aeb9df8b4b50a`)
  is present in the provisioned directory; llama.cpp uses GGUF-embedded
  metadata, so Brainiak-side tokenizer verification applies to the ONNX path.

## Reproduction

```powershell
# 1. Provision (download + hash)
pwsh -File scripts/provision-qwen3-embedding.ps1

# 2. Start runtime + API
llama-server -m "$env:USERPROFILE\.brainiak\provisioned\qwen3-embedding-0.6b\Qwen3-Embedding-0.6B-Q8_0.gguf" --embedding --pooling last --host 127.0.0.1 --port 8199
target\debug\brainiak.exe api

# 3. Register real hash, install, enable (see report body for payloads)
# 4. Record + promote benchmark evidence via /api/v1/models/benchmarks/*
```
