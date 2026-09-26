# Deep AI Architecture Audit — Brainiak Memory System (Sprint 20)

**Auditor:** AI Architecture Specialist (Vercel Ecosystem)
**Date:** 2026-06-13
**Scope:** Full AI pipeline — model providers, memory engine, retrieval/RAG, agents, intent classification, MCP tools, embeddings, and error handling.

---

## Executive Summary

Brainiak Memory System is a well-architected local-first MCP context gateway with a sophisticated multi-stage AI pipeline. The system demonstrates strong engineering fundamentals: clean provider abstractions, a dual-backend memory system (SQLite + JSON), hybrid search with BM25 + cosine + RRF fusion, policy-gated agent execution, and a comprehensive MCP tool registry. However, several critical gaps exist in production readiness — notably the lack of provider failover, an immature embedding strategy relying on Python subprocesses, rudimentary intent classification, and missing retry logic for LLM calls.

**Overall Grade: B+ (Strong architecture, production readiness gaps)**

---

## AI Architecture Strengths

### 1. Model Provider Abstraction (`crates/brainiak-models/src/lib.rs`)

The `ModelClient` trait (line 63) provides a clean async abstraction over multiple provider kinds:

```rust
#[async_trait]
pub trait ModelClient: Send + Sync {
    async fn health_check(&self) -> Result<ProviderHealth>;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse>;
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse>;
    async fn stream_chat(&self, request: ChatRequest, tx: Sender<String>) -> Result<ChatResponse>;
}
```

- **Unified interface**: All providers (OpenAI, Anthropic, Ollama, NVIDIA NIM, OpenRouter, TGI, vLLM) implement the same trait via `OpenAiCompatibleClient` (line 288).
- **Secret resolution**: The `resolve_secret()` function (line 174) supports both `env:` and `keychain:` schemes, with the latter using a file-backed secrets store under `~/.brainiak/secrets/`.
- **Provider validation**: `validate_provider_config()` (line 126) enforces URL schemes, secret ref formats, and certificate pin lengths (64-char hex).
- **Streaming support**: SSE streaming is implemented via `stream_chat()` (line ~600) with proper `data:` prefix parsing and accumulation.

### 2. Memory Engine Dual-Backend Design (`crates/brainiak-memory/src/lib.rs`)

The memory engine has a well-designed dual-backend architecture:

- **SQLite** (relational): For cross-workspace queries, hybrid search, and persistence.
- **JSON** (flat): For fast per-workspace reads and backward compatibility.

The data model is well-layered:
- `RawEvent` (line 12): Single observations, timestamped.
- `Episode` (line 22): Grouped narratives with themes and related events.
- `SemanticFact` (line 33): Atomic knowledge with evidence levels, confidence, and categories.
- `Theme` (line 47): Computed at query time, connecting episodes and graph nodes.

**Key strength**: The `VectorIndex` (line 84) provides an abstraction ready for HNSW integration, with lazy rebuild on `HNSW_REBUILD_THRESHOLD` (100 inserts) and flat-data storage for future graph construction.

### 3. Retrieval/RAG Pipeline (`crates/brainiak-retrieval/src/lib.rs`)

The retrieval engine implements a state-of-the-art hybrid search pipeline:

- **BM25** (`brainiak_search::bm25_rank`): Sparse lexical retrieval with optimal parameters `k1=1.2`, `b=0.75`.
- **Cosine Similarity**: Dense semantic retrieval when embeddings are available.
- **RRF Fusion**: Reciprocal Rank Fusion with `c=60` (near-optimal from Cormack et al. 2009) for merging without score normalization.
- **Token Budgeting**: Greedy drop from the bottom of the ranked list with `POLICY_RESERVE=500` tokens for safety guardrails (line 168).
- **PII Scanning**: Content-level regex-based detection for emails, phone numbers, SSNs, credit cards, and API keys (line 183).
- **Sensitivity Filtering**: Path-based exclusion for `.env`, `secrets`, SSH keys, AWS credentials (line 237).

### 4. Agent Architecture (`crates/brainiak-agents/src/lib.rs`)

Four well-defined agent roles with clear responsibilities:

| Role | Purpose | System Prompt |
|------|---------|---------------|
| `ContextLibrarian` | Find and summarize code context | Search + read + summarize |
| `ErrorLogSummarizer` | Analyze logs, group errors | Group by type + root cause |
| `PatchReviewer` | Review code patches | Security + correctness + style |
| `SafeCoder` | Write code safely | Tests + lint only, no deletes |
| `Custom` | User-defined roles | Generic prompt |

**Safety features**:
- Policy gate on provider access (line 301) via `evaluate_provider_access()`.
- Tool allow/deny lists (line 307).
- Policy evaluation per tool call (line 371).
- Fixed `max_steps` loop with explicit termination via `finish` tool.

### 5. MCP Tool Registry (`crates/brainiak-mcp/src/registry.rs`)

The `ToolRegistry` (line 38) provides a clean handler dispatch system:
- `register()` for async handlers
- `register_sync()` for sync handlers (wrapped in async)
- `meta()` for manifest generation for MCP clients
- `dispatch()` for runtime tool routing

### 6. Search Engine (`crates/brainiak-search/src/lib.rs`)

- **BM25**: Correct Robertson-Sparck Jones IDF with document-length normalization.
- **Cosine similarity**: Clamped to `[-1.0, 1.0]` with zero-length guards.
- **Temporal decay**: Exponential decay with configurable half-life (MemGPT-style).
- **Multilingual tokenization**: CJK character-level, others word-level with stop-word filtering for EN/PT/ES/FR.
- **Token estimation**: Calibrated formula for code (word_count × 1.3 + punct × 0.5 + camelCase × 0.2).

---

## Issues Found

### 🔴 Critical

#### 1. No Provider Failover or Retry Logic
**File:** `crates/brainiak-models/src/lib.rs`, `crates/brainiak-agents/src/lib.rs`
**Lines:** Agent loop line 301-365

The `run_managed_agent()` function makes a single `model_client.chat()` call per step with no retry logic:

```rust
let response = model_client
    .chat(request)
    .await
    .map_err(|e| anyhow!("model call failed at step {step_num}: {e}"))?;
```

If the provider returns a 429, 500, or timeouts, the entire agent run fails. There is no:
- Exponential backoff with jitter
- Fallback to secondary providers
- Circuit breaker pattern
- Retry for transient failures

**Impact:** Any network hiccup or rate limit kills the agent session.

#### 2. Embedding Strategy Relies on Python Subprocess
**File:** `crates/brainiak-models/src/lib.rs`
**Lines:** 722-795 (`LocalEmbeddingPipeline`)

The local embedding pipeline spawns a Python process with sentence-transformers for every embedding batch:

```rust
let output = std::process::Command::new("python")
    .arg("-c")
    .arg(&script)
    .stdin(...)
    .stdout(...)
    .stderr(...)
    .spawn()
```

This is slow (~seconds per batch), unreliable (Python dependency), and insecure (arbitrary code injection via crafted input strings reaching the Python script formatting). The TODO comment says "Replace with tract-onnx once model/tokenizer alignment is verified" but this has been planned since Sprint 17 with no progress.

**Impact:** Semantic search is effectively unusable offline; embedding queries add massive latency.

#### 3. HNSW Vector Index Is a Stub
**File:** `crates/brainiak-memory/src/lib.rs`
**Lines:** 84-165 (`VectorIndex`)

The `AnnIndex` struct is built as a flat array but the `search()` method always falls back to O(N) linear scan:

```rust
pub fn search(&self, query: &[f32], k: usize) -> Vec<(String, f32)> {
    let mut scored: Vec<(String, f32)> = self
        .vectors
        .iter()
        .map(|(id, vec)| {
            let sim = brainiak_search::cosine_similarity(query, vec);
            (id.clone(), sim)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().take(k).collect()
}
```

The TODO says "Sprint 22: HNSW fast path" but the threshold logic (`HNSW_REBUILD_THRESHOLD: 100`) is already wired. For N > 10,000 episodes, this O(N) scan will be slow.

**Impact:** Semantic search does not scale beyond small workspaces.

#### 4. No Consolidation Intelligence — Events Grouped Naively by Type
**File:** `crates/brainiak-mcp/src/tools/memory.rs`
**Lines:** 260-340 (`consolidate_memory_tool`)

The `consolidate_memory_tool` groups raw events only by `event_type` string, creating per-type episodes:

```rust
for (event_type, evs) in &by_type {
    let title = format!("{} ({})", event_type, evs.len());
    let summary = evs.iter().map(|e| format!("• {}", content)).collect::<Vec<_>>().join("\n");
```

This produces low-quality episodes (e.g., "decision (15)", "observation (8)") with no semantic clustering, no temporal windowing, no deduplication at the semantic level, and no theme extraction via LLM.

**Impact:** Memory consolidation creates shallow, noisy episodes that don't capture true semantic groupings.

---

### 🟡 High

#### 5. BitNet Intent Classification Is Purely Heuristic
**File:** `crates/brainiak-bitnet/src/lib.rs`
**Lines:** 1-250

The `LexicalIntentClassifier` (former `BitNetInference`) uses keyword matching with hardcoded English patterns:

```rust
fn classify_task_keywords(task: &str) -> (String, f32) {
    let low = task.to_lowercase();
    // Hardcoded keyword lists for each intent
    let perf_score = words.iter().filter(|&&w| w == "perf" || w == "slow" || ...).count();
    // ...
}
```

- No DistilBERT-ONNX integration despite the `classifier_model_path()` function existing.
- Platt scaling (`sigmoid(1.2x - 0.3)`) is synthetic and not fitted on real data.
- Only 8 intent labels; no support for domain-specific intents.
- Disabled by default (`BRAINIAK_BITNET_ENABLED` must be set).

**Impact:** Intent routing is brittle; miscategorizes subtle or multi-faceted tasks.

#### 6. Agent Tool Loop Has No Max Token Enforcement Per Step
**File:** `crates/brainiak-agents/src/lib.rs`
**Lines:** 326-335

```rust
let request = ChatRequest {
    model: profile.model_id.clone(),
    messages: messages.clone(),
    max_tokens: Some(profile.max_context_tokens.min(4096)),
    tools: Some(available_tools.clone()),
    tool_choice: Some("auto".to_string()),
    ..Default::default()
};
```

The agent loop caps `max_tokens` at 4096 but does not enforce a maximum on the accumulated message history, which grows with each tool call: system → user → assistant + N tool calls + N tool results. At `max_steps=10`, the context could exceed the model's window.

#### 7. MCP Tool Registry Has Meta/Handler Mismatch
**File:** `crates/brainiak-mcp/src/registry.rs`
**Lines:** 100-120 (`meta()`)

The `meta()` function registers metadata but does NOT bind it to the handler name:

```rust
pub fn meta(&mut self, name: impl Into<String>, ...) {
    self.meta.insert(name.into(), ToolMeta { name: String::new(), ... });
    //                                     ^^^^^^^^^^^^^^^ empty!
}
```

`ToolMeta.name` is set to `String::new()` — it should be the actual tool name. The `manifest()` method uses the hashmap key as the name, which works, but the `ToolMeta` struct field is unused and confusing.

#### 8. Context Pack Token Estimator Uses Dummy Snippets
**File:** `crates/brainiak-retrieval/src/lib.rs`
**Lines:** 140-175

```rust
let dummy_snippets: Vec<RetrievedSnippet> = files.iter().map(|rf| RetrievedSnippet {
    file: rf.path.clone(),
    start_line: 1,
    content: String::new(), // placeholder — real content estimated below
    reason: rf.reasons.join(", "),
}).collect();
```

The `enforce_budget_with_greedy_drop()` function estimates tokens using empty snippet content (just paths at ~15 tokens each). The actual snippet content is not known until extraction. The greedy drop may remove files that would have been cheap or keep files that are token-heavy.

---

### 🟢 Medium

#### 9. `estimate_tokens` Formula Is Not Calibrated Against Real Tokenizers
**File:** `crates/brainiak-search/src/lib.rs`
**Lines:** 370-385

```rust
pub fn estimate_tokens(text: &str) -> usize {
    let word_count = text.split_whitespace().count();
    let punct_count = text.chars().filter(|c| !c.is_alphanumeric() && !c.is_whitespace()).count();
    let camel_count = text.chars().filter(|c| c.is_uppercase()).count();
    let tokens = (word_count as f64 * 1.3 + punct_count as f64 * 0.5 + camel_count as f64 * 0.2) as usize;
    tokens.max(1)
}
```

The constants (1.3, 0.5, 0.2) are described as "empirically calibrated against cl100k" but there is no calibration methodology documented, no test against tiktoken, and no adjustment for different tokenizers (e.g., Llama, Gemini, Qwen).

#### 10. Certificate Pinning Is Validated but Not Enforced
**File:** `crates/brainiak-models/src/lib.rs`
**Lines:** 263-275

```rust
let pinning_verifier = PinningVerifier::new(&config.certificate_pins);
if pinning_verifier.is_active() {
    eprintln!("brainiak-models: certificate pinning active for provider {}", config.id);
}
```

The `PinningVerifier` validates pin format but does NOT integrate with reqwest's TLS connector. The TODO references `crates/brainiak-core/src/tls.rs` but pinning is not enforced in the actual HTTPS handshake.

#### 11. `memory.rs` Secret Scrubbing Is Fragile
**File:** `crates/brainiak-mcp/src/tools/memory.rs`
**Lines:** 190-215

The `record_memory_event_tool` uses a simple substring search with 30-char truncation for secret scrubbing:

```rust
for keyword in &sensitive_keywords {
    if let Some(pos) = scrubbed_content.find(keyword) {
        let start = pos + keyword.len();
        // ... truncates to max 30 chars after keyword
    }
}
```

This is fragile and won't catch base64-encoded secrets, environment variable patterns like `${SECRET}`, or secrets without known prefixes. A proper PII scanner from `brainiak_core::pii` should be used instead.

#### 12. No Embedding Pre-computation Pipeline
**File:** `crates/brainiak-memory/src/lib.rs`
**Lines:** 1040-1080

Embeddings are only computed at query time via `try_embed_query()` in the MCP layer. There is no background job that pre-computes and stores embeddings for new episodes/facts. This means:
- First semantic search for a workspace is slow (all embeddings computed on-the-fly).
- No batch embedding optimization.
- SQLite `embedding` and `embedding_model` columns are often NULL.

---

## Recommendations for Improvement

### Immediate (Sprint 21)

1. **Add provider failover in agent loop**
   ```rust
   // In run_managed_agent(), wrap model_client.chat() with retry + fallback
   let response = retry_with_backoff(3, || {
       model_client.chat(request.clone())
   }).await?;
   ```
   Consider a `MultiProviderClient` that attempts primary → fallback → local on failure.

2. **Fix `ToolMeta.name` assignment**
   In `registry.rs` line 111, change:
   ```rust
   name: String::new(),  // → name: name.into()
   ```

3. **Improve token estimation in budget enforcement**
   Either (a) pre-extract a small preview of each file before greedy drop, or (b) use file size as a proxy weight in the scoring function.

### Short-term (Sprint 22)

4. **Integrate HNSW for vector search**
   The `VectorIndex` API is already designed for this. Use the `hnsw` crate or `faiss-rs` to replace the O(N) linear scan in `search()`.

5. **Replace Python subprocess embedding with ONNX**
   Complete the `tract-onnx` integration. The `classifier_model_path()` and `LocalEmbeddingPipeline` scaffolding suggest this was planned. All-MiniLM-L6-v2 (384-dim) is a good default; consider supporting `nomic-embed-text` (768-dim) for higher quality.

6. **Implement intelligent memory consolidation**
   Instead of grouping by `event_type`, use:
   - Temporal windowing (events within 30 minutes)
   - Semantic clustering (embedding-based grouping)
   - LLM-generated episode summaries (one-shot `generateText` call)
   - Deduplication via semantic similarity threshold

7. **Add embedding pre-computation job**
   After `record_event_db()`, queue an async task to compute and store the embedding. This keeps semantic search fast and ensures the `embedding` column is populated.

### Medium-term (Sprint 23+)

8. **Enhance intent classification**
   - Complete the DistilBERT-ONNX integration.
   - Or use a lightweight LLM call (`gpt-5.2` or `gemini-3-flash`) for few-shot intent classification.
   - Support custom intent labels per workspace via a config file.

9. **Add per-step context window management**
   - Track running token count of `messages` vector.
   - Summarize oldest messages when approaching model limit.
   - Use `max_context_tokens` dynamically, not just for the request.

10. **Implement real certificate pinning**
    Integrate `PinningVerifier` with `reqwest`'s `Certificate` or custom TLS connector (rustls). The current validation-only approach provides false confidence.

11. **Standardize PII scanning**
    Use `brainiak_core::pii` module (if it exists) or import a proper redaction library. Replace the fragile substring-based scrubbing in `memory.rs`.

12. **Add telemetry for AI calls**
    Track per-provider latency, cost, error rates, and token usage. Export to dashboard or Prometheus for observability.

---

## Files Referenced

| File | Lines | Purpose |
|------|-------|---------|
| `crates/brainiak-models/src/lib.rs` | 1-900 | Model provider abstraction, OpenAI client, local embedding |
| `crates/brainiak-memory/src/lib.rs` | 1-1600+ | Memory engine, dual backend, vector index, hybrid search |
| `crates/brainiak-retrieval/src/lib.rs` | 1-300+ | Context pack generation, ranking, budget enforcement |
| `crates/brainiak-search/src/lib.rs` | 1-420 | BM25, cosine, RRF, token estimation, multilingual tokenization |
| `crates/brainiak-agents/src/lib.rs` | 1-600 | Agent roles, tool loop, policy gating |
| `crates/brainiak-bitnet/src/lib.rs` | 1-400+ | Intent classification (heuristic) |
| `crates/brainiak-mcp/src/lib.rs` | 1-450+ | Tool registry builder, handler binding |
| `crates/brainiak-mcp/src/registry.rs` | 1-200 | ToolRegistry dispatch and manifest |
| `crates/brainiak-mcp/src/tools/memory.rs` | 1-450+ | Memory MCP tools, consolidation, scrubbing |
| `crates/brainiak-mcp/src/tools/context.rs` | 1-300+ | Context pack preparation, orientation |
| `crates/brainiak-mcp/src/tools/search.rs` | 1-200+ | Search tools (BM25, symbol, intent) |
| `docs/memory-engine.md` | — | Memory engine documentation |
| `docs/retrieval-engine.md` | — | Retrieval pipeline documentation |
| `docs/mcp-tools.md` | — | MCP tool schemas (15 public tools) |

---

## Cross-Review

*This section will be filled by other audit agents (Security, Performance, UX) during the cross-review phase. Please append findings below without modifying the sections above.*

### Security Cross-Review (by SE: Security)

**Date:** 2026-06-13

#### 🔴 CRITICAL: Python Subprocess Is a Code Injection Vector (Finding #2)
The `LocalEmbeddingPipeline` spawning `python -c` with formatted strings is **not just a performance issue** — it is a **command injection vulnerability** (CWE-78, CWE-94). If user-controlled content reaches the `script` variable (e.g., via a crafted memory event or workspace name that flows into an embedding query), an attacker can inject arbitrary Python code. The current implementation uses `format!` to build the Python script:
```rust
.arg("-c")
.arg(&script)
```
Even though the input may seem controlled, any path from user input → embedding text → `script` formatting is exploitable. **Mitigation:** (1) Replace with `tract-onnx` as planned; (2) As an interim hardening measure, escape all user input before embedding it in the script, or use `serde_json` to pass data as JSON through stdin rather than string interpolation.

#### 🔴 CRITICAL: Certificate Pinning Is Validated But Not Enforced (Finding #10)
The `PinningVerifier` validates pin format but **does not integrate with `reqwest`'s TLS connector**. This is a **false-confidence security control** — it logs "pinning active" but does not actually prevent man-in-the-middle attacks against model provider APIs. If an attacker intercepts traffic to OpenAI/Anthropic, the pinning verifier will not reject the connection. **Mitigation:** Integrate `PinningVerifier` with `reqwest`'s `ClientBuilder::add_root_certificate()` or implement a custom `rustls::ClientConfig` with certificate pinning. This must be completed before any production deployment that handles API keys.

#### 🔴 HIGH: No Provider Failover + No Retry = Availability Risk with Budget Implications
The lack of retry logic (Finding #1) has a security dimension: if an attacker causes a provider outage (e.g., via a distributed rate-limit exhaustion attack against a shared API key), Brainiak has no resilience. More critically, if the *local* model endpoint (Ollama) is poisoned with a malicious model, the system will silently use it without an integrity check. **Mitigation:** Implement provider failover with model checksum validation for local models (e.g., verify Ollama model hash against a known-good list).

#### 🟡 HIGH: Secret Scrubbing in `memory.rs` Is Fragile (Finding #11)
The substring-based secret scrubbing (`find(keyword)` + 30-char truncation) misses base64-encoded secrets, URL-encoded secrets, `env:` secrets without keywords, and `keychain:` references. This is a **PII disclosure risk** in the memory pipeline — events that contain secrets may be stored in plaintext if they don't match the keyword list. **Mitigation:** Replace with the `brainiak_core::pii` regex scanner (which has proper patterns for OpenAI keys, GitHub PATs, etc.) before any `record_memory_event_tool` call. This is a broken defense-in-depth control.

#### 🟡 HIGH: Agent Tool Loop Has No Max Token Enforcement (Finding #6)
While framed as a performance issue, exceeding the model's context window can cause **prompt injection via context overflow** or **instruction misalignment**. Some LLMs will ignore system prompts when the context is flooded with tool results, enabling **indirect prompt injection** via malicious tool outputs. **Mitigation:** Track running token count and summarize/rotate old messages before each step. Implement `tokio::time::timeout` on model calls to prevent hanging agents.

#### 🟡 MEDIUM: HNSW Vector Index Is a Stub (Finding #3)
The O(N) linear scan on embeddings is a **side-channel risk** — query timing correlates with workspace size. An attacker with timing visibility could infer the number of episodes or facts stored. **Mitigation:** Implement HNSW or at least add deterministic padding to search timing to prevent timing side channels.

#### 🟡 MEDIUM: `memory.rs` Secret Scrubbing Uses Simple Substring Search
As noted in Finding #11, the keyword-based approach is insufficient. The `brainiak-core/src/pii.rs` scanner exists and is well-implemented (7 regex patterns) — but `memory.rs` does NOT use it. This is a control integration failure.

#### 🟢 LOW: No Embedding Pre-computation Pipeline (Finding #12)
Stalled embedding computation means sensitive content may sit in a "to-be-embedded" queue for longer, increasing the window for data extraction. **Mitigation:** Background pre-computation job with appropriate sandboxing.

**Security Verdict:** Two Critical findings (Python subprocess injection, certificate pinning placebo) and one High (agent token overflow) require Sprint 21 action before production use.
