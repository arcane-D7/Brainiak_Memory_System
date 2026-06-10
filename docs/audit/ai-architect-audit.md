# AI Architecture Audit — Brainiak Memory System

**Date:** 2026-06-09  
**Auditor:** AI Architect (Vercel AI ecosystem specialist)  
**Scope:** Retrieval architecture, context packing, embeddings, memory system, model provider integration, prompt engineering, AI safety, scalability.  
**Methodology:** Static code review of core crates (`brainiak-search`, `brainiak-retrieval`, `brainiak-memory`, `brainiak-models`, `brainiak-mcp`, `brainiak-core`, `brainiak-bitnet`, `brainiak-policy`, `brainiak-agents`) plus architectural documents.

---

## 1. Retrieval Architecture

### 1.1 Hybrid BM25 + Embedding Search

| Aspect | Assessment | Details |
|--------|-----------|---------|
| **Sparse retrieval** | ✅ Strong | BM25 with `k1=1.2`, `b=0.75` on tokenized file paths + symbol names + episode text. Unit-tested. |
| **Dense retrieval** | ⚠️ Good but gated | Cosine similarity on stored f32 BLOB embeddings; requires provider config. Non-fatal fallback always active. |
| **Fusion** | ✅ Correct | Reciprocal Rank Fusion (`c=60`) with provably near-optimal weighting without tuning. Separate code path for edge cases (cosine absent → BM25-only, no hard failures). |
| **Temporal decay** | ✅ Present | Exponential decay with configurable half-life (inspired by MemGPT/CoALA research but not yet wired into `prepare_context_pack`). |
| **Tokenization** | ⚠️ Basic | Custom tokenizer: lowercase → alphanumeric split → 2-char minimum filter → English stop-word list. No code-aware tokenization (e.g., `snake_case` vs `camelCase`), no multi-language support. |
| **Index coverage** | ✅ Solid | File paths, symbol names, episode titles/summaries/themes, raw events (bridged), facts. Symbol proximity and git recency are additional signals. |

**Key Finding:** The hybrid pipeline in `brainiak_search::rrf_fuse_default` is well-implemented and academically grounded. The weak point is that **embeddings are not pre-computed for files/symbols** — only episodes and facts store embeddings. This means dense retrieval is currently only used for memory, not for the primary code context.

---

### 1.2 Ranking Algorithms

| Signal | Implementation | Weight | Quality |
|--------|-------------|--------|---------|
| BM25 score | `bm25_rank()` in `brainiak-search` | Principal | ✅ Gold-standard, parameterized correctly |
| Symbol proximity | `find_symbol()` count per file | ×1.5 per match | ⚠️ Coarse — just counts, no semantic match |
| Git recency | Binary hit (recent_changes) | +2.0 flat | ⚠️ Binary; no recency gradation (e.g., more recent = higher boost) |
| Indexer intent | `find_files_by_intent()` | Not directly in `hybrid_rank` | ❌ Unused in the core ranking — disconnected |

**Gap:** The `brainiak_indexer::find_files_by_intent` function exists but is **not integrated** into the `hybrid_rank()` pipeline in `brainiak-retrieval`. This represents a lost signal for task-aware retrieval.

---

## 2. Context Pack Generation (`prepare_context_pack`)

### 2.1 How Well Does the System Select Relevant Context?

**Strengths:**
- **Multi-signal ensemble:** BM25 + symbolic proximity + git recency + graph nodes + prior memory episodes + related tests
- **Project scoping:** CWD-derived project detection + root prefix filtering prevents cross-project leakage
- **Sensitivity filtering:** Hard-blocked path patterns (`.env`, `.ssh/`, `.aws/`, `id_rsa`, etc.) with audit trail
- **Memory enrichment:** Prior decisions are pulled via hybrid search and injected into the pack
- **Symbol extraction:** Up to 20 symbols related to the task are included with file::name(kind:line) format

**Weaknesses:**
- **No cross-reference chasing:** The system does not follow import chains from top-ranked files to discover transitive dependencies. It ranks files individually, not as a subgraph.
- **Static snippet extraction:** Snippets are always lines 1–`max_snippet_lines` (`brainiak_indexer::extract_snippet` with fixed offsets). No AST-aware extraction of relevant functions/classes.
- **No query expansion:** The task text is used verbatim; no synonym expansion or pseudocode→symbol mapping.
- **Confidence is heuristic:** `confidence = scored_count / total_files` (fraction of files with non-zero BM25 score). Not a calibrated probability.

### 2.2 Token Budget Management

| Element | Default | Enforced? | Gap |
|---------|---------|-----------|-----|
| `max_tokens` | 12,000 | ⚠️ Estimated only — not hard-clipped | `estimate_tokens()` computes a number but `ContextPack` is not truncated to fit |
| `max_files` | 8 | ✅ Hard via `enforce_budget` | Good |
| `max_snippet_lines` | 80 | ✅ Hard via `extract_snippets` | Good |

**Critical Gap:** `estimate_tokens()` returns an estimated number, but there is **no enforcement step** that ensures the final serialized `ContextPack` fits within `max_tokens`. In practice, a large workspace with many symbols and long snippets can exceed 12K tokens easily. The doc in `retrieval-engine.md` claims a 4K default, but the code has 12K — a documentation drift.

**Recommendation:** Implement a hard token budget enforcer in `prepare_context_pack` that greedily drops the lowest-scored snippets until `estimated_tokens <= max_tokens`.

---

## 3. Embedding Pipeline

### 3.1 How Are Embeddings Generated?

| Step | Implementation | Assessment |
|------|---------------|------------|
| **Provider config** | SQLite `auth.db` → `brainiak_storage::get_embedding_provider_id()` + `get_embedding_model()` | ✅ Configurable per-workspace |
| **Generation** | `EmbeddingRequest` via `OpenAiCompatibleClient::embed()` → OpenAI `/embeddings` endpoint | ✅ Standard, batch-capable |
| **Storage** | Little-endian f32 BLOBs in SQLite (`memory_episodes.embedding`, `memory_facts.embedding`) | ✅ Compact, portable |
| **Query embedding** | `try_embed_query()` — on-demand per query, async, non-fatal fallback | ⚠️ Adds latency per call; no caching |

### 3.2 Provider Support & Fallback

| Provider Kind | Status | Notes |
|--------------|--------|-------|
| OpenAI-compatible | ✅ Full | Chat + embeddings + streaming + tool calls |
| Ollama | ✅ OpenAI-compatible | Local, no API key needed |
| NVIDIA NIM | ✅ OpenAI-compatible | Enterprise GPU inference |
| OpenRouter | ✅ OpenAI-compatible | Multi-provider gateway |
| TGI / vLLM | ✅ OpenAI-compatible | Self-hosted LLM servers |
| Custom HTTP | ✅ OpenAI-compatible | Generic fallback |

**Fallback strategy:**
1. If embedding config is missing → BM25-only (silent, no error)
2. If provider call fails → `.await.ok()?` → BM25-only
3. No provider rotation or health-based fallback for embeddings.

### 3.3 Key Gaps

- **Embeddings are only for memory (episodes/facts), NOT for code.** Files and symbols have no pre-computed embeddings. Dense semantic search of codebase is impossible today.
- **No embedding cache:** Every `prepare_context_pack` that triggers memory search re-embeds the task text. For a 12K-token task, this is a redundant API call.
- **No local embedding model:** The system relies entirely on remote providers. No ONNX/tract integration for `all-MiniLM-L6-v2` or similar local embedders.
- **Single embedding model per workspace:** No multi-model ensemble (e.g., code-specific + natural-language embedders).

---

## 4. Memory System

### 4.1 Episode / Fact / Event Model

| Concept | Storage | Quality |
|---------|---------|---------|
| **Raw Event** | SQLite `memory_raw_events` + JSON mirror | ✅ Immutable audit trail |
| **Episode** | SQLite + BLOB embedding | ✅ Grouped narrative with themes |
| **Fact** | SQLite + BLOB embedding | ✅ Atomic, confidence-scored |
| **Theme** | Ephemeral (computed at query) | ⚠️ Not persisted; computed by token overlap |

### 4.2 Extraction Quality

**Events → Episodes:** The `consolidate_memory` tool groups raw events by `event_type` and concatenates their `content` payloads. There is **no AI-driven summarization** — the episode summary is a naive bullet list. No NLP extraction of themes, no deduplication of semantically equivalent events.

**Facts:** Facts are manually created via `add_fact` or auto-created during consolidation. Confidence is hardcoded to `0.9` for auto-generated facts. No evidence accumulation (e.g., "3 events agree → confidence 0.95").

**Semantic deduplication:** `find_duplicate_facts_db()` finds exact string duplicates of `fact` text. No fuzzy/embedding-based deduplication.

### 4.3 Consolidation

The `consolidate_memory` MCP tool batches raw events into episodes + facts by `event_type`. It is **rule-based, not learned**:
- Groups by exact `event_type` string match
- Uses the first non-"public" sensitivity level
- No temporal clustering (e.g., events within 1 hour should merge)
- No topic modeling (LDA or neural topic)

**Recommendation:** Replace or augment `consolidate_memory` with a lightweight LLM call (e.g., via a local model) to generate high-quality episode summaries and theme extraction.

---

## 5. Model Provider Integration

### 5.1 Architecture

The `brainiak-models` crate defines a uniform `ModelClient` trait with async methods: `health_check`, `list_models`, `chat`, `embed`, `stream_chat`. The `OpenAiCompatibleClient` implements this for all OpenAI-compatible providers.

```
ModelClient (trait)
└── OpenAiCompatibleClient
    ├── health_check  → GET /models   (or configurable)
    ├── list_models   → GET /models   (data[] or models[])
    ├── chat          → POST /chat/completions
    ├── embed         → POST /embeddings
    └── stream_chat   → SSE parsing  (manual buf+newline, not EventSource library)
```

### 5.2 Strengths

- **Single client for 7 provider kinds** via OpenAI compatibility — pragmatic and effective
- **Secret resolution abstraction** (`env:` and `keychain:` schemes) prevents hardcoded keys
- **Streaming support** with manual SSE parsing (works with non-standard providers)
- **JSON mode support** via `response_format: json_object`
- **Tool call parsing** from assistant message → `ModelToolCall` structs

### 5.3 Weaknesses

- **No provider health auto-failover:** If provider A is down, the system does not automatically try provider B. `brainiak-policy` has `approved_model_providers`, but no runtime failover logic.
- **No cost tracking per call:** `TokenUsage` is parsed from responses but not aggregated per workspace or provider. No budget caps.
- **SSE parsing is hand-rolled:** `stream_chat` manually buffers bytes and splits on `\n`. No integration with `eventsource` or `reqwest-eventsource` crates. Edge cases (multi-byte UTF-8 split across chunks) are risky.
- **No structured output schema:** `ChatRequest.response_format` is a string (`"json"`), not a JSON schema. No validation of model output against a Zod/jsonschema.
- **Embeddings missing dimension parameter:** No `dimensions` reduction (e.g., OpenAI's `text-embedding-3-large` supports 256 dimensions). All embeddings stored at full size.

---

## 6. Prompt Engineering

### 6.1 Prompt Templates

| Template | Location | Assessment |
|----------|----------|------------|
| **Managed agent system prompts** | `brainiak-agents/src/lib.rs` — `default_system_prompt()` | ⚠️ Minimal 1–2 sentence prompts per role. No few-shot examples, no chain-of-thought instruction. |
| **Context pack formatting** | `ContextPack` struct → `serde_json` serialization | ⚠️ Raw JSON sent to model; no human-readable preamble or structured markdown formatting. |
| **Tool descriptions** | Hardcoded in `built_in_tools()` | ⚠️ Basic OpenAI function descriptions. No dynamic tool discovery from indexed symbols. |
| **Workspace orientation** | `get_workspace_orientation` → JSON | ⚠️ Machine-oriented JSON, not optimized for LLM parsing. |

**Finding:** Brainiak is **not investing in prompt engineering**. The system generates JSON context packs and lets the downstream IDE/model handle interpretation. There are no prompt templates, no few-shot examples, no chain-of-thought wrappers, and no A/B testing infrastructure for prompt variants.

### 6.2 Context Formatting for Providers

The `ContextPack` is serialized as JSON and sent via MCP to the IDE. The IDE (VS Code Copilot, Claude Code, etc.) is responsible for formatting it into its own prompt. Brainiak does not control the final prompt sent to the LLM.

**Risk:** Different IDEs format the same JSON differently, leading to inconsistent model behavior. There is no "canonical prompt" that Brainiak validates.

---

## 7. AI Safety Guardrails

### 7.1 Content Filtering BEFORE Sending to Providers

| Filter | Implementation | Status |
|--------|---------------|--------|
| **Sensitive path exclusion** | `sensitivity_filter()` — hardcoded path strings | ✅ Active, audited |
| **Task keyword redaction** | Automatic `redacted=true` if task contains "secret", "password", etc. | ⚠️ Shallow — keyword-based, not semantic |
| **Prompt injection scanning** | `sensitivity_filter` in `brainiak-mcp` — stub that always returns safe | ❌ Not implemented per `security-model.md` |
| **Content moderation** | None | ❌ No pre-send moderation API call |
| **PII detection** | None | ❌ No regex or NER for PII in snippets |

### 7.2 Response Validation

| Check | Implementation | Status |
|-------|---------------|--------|
| **JSON schema validation** | `serde_json::from_str` after model response | ⚠️ Only for tool calls; no schema enforcement for chat |
| **Tool call name validation** | Not present — model can hallucinate tool names | ❌ No whitelist check before dispatch |
| **Output length limits** | `max_tokens` in request | ✅ Standard, but not post-validated |
| **Harmful content blocking** | None | ❌ No post-response safety check |

### 7.3 Policy Engine (`brainiak-policy`)

| Layer | Assessment |
|-------|-----------|
| **Tool allow/deny lists** | ✅ Explicit per-workspace |
| **Provider allow/deny lists** | ✅ `approved_model_providers` + `deny_all_remote_providers` |
| **Path confinement** | ✅ `allowed_roots` + `canonicalize_best_effort` |
| **Task evaluation** | ✅ `evaluate_task()` — regex-based, not semantic |
| **Audit trail** | ✅ Every deny is logged to SQLite + flat file |

**Overall Safety Grade: C+**
- Good structural controls (policy engine, path filtering, audit)
- Weak content-level controls (no prompt injection detection, no PII scrubbing in snippets, no response moderation)
- The `record_memory_event` tool does perform keyword-based secret scrubbing (redacts after keywords like `api_key`, `password`) — this is the only content-level safety feature

---

## 8. Scalability of AI Features

### 8.1 Embedding Scalability

| Bottleneck | Current Limit | Risk |
|-----------|--------------|------|
| **SQLite BLOB storage** | Single file per workspace | High — file sizes grow with embeddings; no sharding |
| **No vector index** | Full scan cosine on all episodes/facts | High — O(N) per query, no HNSW/IVF |
| **Embedding dimension** | Full model output (1536 for text-embedding-3-small, 3072 for large) | Medium — no dimension reduction |
| **No incremental indexing** | Every query loads 500 most recent episodes | ⚠️ Will miss older relevant episodes |

**Critical Finding:** Brainiak uses **SQLite BLOBs for embeddings with no approximate nearest neighbor (ANN) index**. As memory grows beyond ~10K episodes, cosine similarity will become a bottleneck. The system only loads the 500 most recent episodes for hybrid search, which means **relevant but older episodes are silently excluded**.

### 8.2 BM25 Scalability

- BM25 is computed in-memory on every query. For a 10K-file workspace, this is still fast (<10ms).
- No inverted index is persisted. Every `prepare_context_pack` re-tokenizes all files.
- For 100K+ file workspaces, this will become a latency issue.

### 8.3 Context Pack Size

- Default `max_files=8` and `max_snippet_lines=80` limits the blast radius, but `symbols` (up to 20) and `prior_decisions` (up to 5) can still bloat the pack.
- No dynamic budget allocation (e.g., "this task needs 15 files, this one needs 3"). All budgets are fixed defaults.

### 8.4 Multi-Project Workspaces

- Project scoping via CWD detection is a recent addition and works well.
- However, cross-project dependencies are not modeled. If project A imports from project B, the context pack for A won't include B's files unless they happen to rank high on BM25.

---

## 9. Strengths

| Strength | Evidence |
|----------|----------|
| **Mature retrieval pipeline** | BM25 + cosine + RRF is academically sound and correctly implemented. Test coverage includes BM25 ranking, cosine orthogonality, RRF merging, codec roundtrip, temporal decay. |
| **Graceful degradation** | Every embedding call is wrapped in `Option` / `.ok()?` — system never crashes when provider is missing. |
| **Rich provider support** | 7 provider kinds via single OpenAI-compatible client. Streaming, tool calls, embeddings all supported. |
| **Strong policy engine** | Per-workspace tool allow/deny lists, provider whitelists, path confinement, audit trail. |
| **Dual memory backend** | JSON + SQLite with WAL mode. Fast reads, durable writes, concurrent access. |
| **Local-first by default** | Ollama is the implied default; remote providers require explicit opt-in. |
| **Project scoping** | Multi-project workspace support with CWD auto-detection prevents context leakage. |
| **Agent framework** | `ManagedAgentProfile` with role-specific system prompts, tool filtering, max steps, and policy gating. |
| **Staging + health checks** | `preview_patch` stages changes before apply; `run_health_checks` validates before promotion. |
| **Telemetry** | `brainiak-telemetry` tracks tool calls and LLM token usage for observability. |

---

## 10. Weaknesses

| Weakness | Severity | Evidence |
|----------|----------|----------|
| **Embeddings only for memory, not code** | 🔴 High | `prepare_context_pack` uses BM25 for files/symbols; embeddings are only queried for `memory_episodes` and `memory_facts`. Dense code retrieval is impossible. |
| **No ANN vector index** | 🔴 High | SQLite BLOB + full cosine scan. Will not scale beyond ~10K items. Loading only 500 recent episodes is a band-aid. |
| **Token budget is estimated, not enforced** | 🔴 High | `estimate_tokens()` returns a number but the pack is not truncated. Large workspaces will exceed provider context windows. |
| **Static snippet extraction** | 🟡 Medium | `extract_snippet(path, 1, max_lines)` — no AST-aware extraction. Always reads from line 1. |
| **No local embedding model** | 🟡 Medium | Requires network call to remote provider for every task embedding. No ONNX/tract fallback. |
| **No query expansion / rewriting** | 🟡 Medium | Task text used verbatim. No synonym mapping, no pseudocode→symbol expansion. |
| **Minimal prompt engineering** | 🟡 Medium | System prompts are 1–2 sentences. No few-shot, no CoT, no prompt versioning. |
| **BitNet is a heuristic stub** | 🟡 Medium | `BRAINIAK_BITNET_ENABLED` triggers keyword matching (`task.contains("fix")`), not a real local LLM. |
| **No provider failover / health rotation** | 🟡 Medium | `approved_model_providers` is a list, but no runtime failover logic. |
| **No prompt injection detection** | 🟡 Medium | `security-model.md` explicitly calls this out as a stub. |
| **Consolidation is rule-based** | 🟢 Low | Groups by exact `event_type` match. No semantic clustering, no LLM summarization. |
| **Embedding cache missing** | 🟢 Low | `try_embed_query` re-embeds every time. No LRU or KV cache for repeated tasks. |

---

## 11. Recommendations (Prioritized)

### 🔴 P0 — Critical

1. **Implement hard token budget enforcement in `prepare_context_pack`**
   - After snippet extraction, greedily drop lowest-scored snippets until `estimated_tokens <= max_tokens`.
   - Prevents context window overflow on large workspaces.

2. **Add vector index for embeddings**
   - Integrate `faiss-rs`, `usearch`, or `pgvector` (if migrating to Postgres) for approximate nearest neighbor search.
   - Eliminate the 500-episode limit and enable O(log N) semantic search.

3. **Compute and store embeddings for files and symbols**
   - During workspace indexing, embed file content (or summaries) and symbol definitions.
   - Enable dense semantic search for code, not just memory.

### 🟡 P1 — High Impact

4. **Add local embedding fallback (ONNX/tract)**
   - Bundle a lightweight model like `all-MiniLM-L6-v2` (22MB) via `ort` or `tract-onnx`.
   - Enables offline semantic search without provider config.

5. **Implement AST-aware snippet extraction**
   - Use `tree-sitter` to extract only relevant functions/structs matching the task, rather than lines 1–80.
   - Dramatically improves signal-to-noise ratio.

6. **Add query expansion / rewriting**
   - Expand task keywords using indexed symbol names (e.g., "fix login" → "authentication session login handler").
   - Consider a lightweight local model for query rewriting.

7. **Implement provider health-based failover**
   - Track provider health (latency, error rate) and rotate to next in `approved_model_providers` list.
   - Prevents downtime when a single provider fails.

8. **Add embedding cache with TTL**
   - Cache task embeddings in-memory or in SQLite (`query_embedding_cache` table with TTL).
   - Reduces redundant API calls.

### 🟢 P2 — Medium Impact

9. **Invest in prompt engineering**
   - Create richer system prompts with few-shot examples for `SafeCoder`, `PatchReviewer`, `ContextLibrarian`.
   - Add prompt versioning (store in `memory_raw_events` with `prompt_template` type).

10. **Implement semantic consolidation**
    - Replace `consolidate_memory` rule-based grouping with an LLM call (local or approved remote) to generate episode summaries and extract themes.

11. **Add prompt injection detection**
    - Implement a lightweight regex + heuristic scanner for injection patterns in indexed file content before inclusion in context packs.

12. **Add PII detection in snippets**
    - Scan extracted snippets for email, SSN, credit card, API key patterns before inclusion. Redact or flag.

13. **Add alert embedding compression**
    - Support OpenAI's `dimensions` parameter to reduce embedding size (e.g., 256d instead of 1536d).
    - Halves storage and improves cosine speed.

14. **Implement cross-reference chasing**
    - After ranking, follow import edges from top files to discover transitive dependencies and add them to the pack.

---

## Appendix: Architecture Diagram

```
┌─────────────────────────────────────────────────────────────┐
│                    Brainiak AI Pipeline                      │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│  User Task  ──►  classify_intent()  ──►  prepare_context_pack│
│       │                           │                         │
│       │                           ▼                         │
│       │                    [bitnet stub]                     │
│       │                           │                         │
│       ▼                           ▼                         │
│  ┌────────────┐  ┌──────────────┐  ┌──────────────┐       │
│  │ BM25 Rank  │  │ Symbol Search│  │ Hybrid Memory│       │
│  │  (files)   │  │  (index)     │  │  (episodes)  │       │
│  └─────┬──────┘  └──────┬───────┘  └──────┬───────┘       │
│       │                 │                  │               │
│       └────────┬────────┘                  │               │
│                ▼                            │               │
│         hybrid_rank()  ──►  enforce_budget  │               │
│                │                            │               │
│                ▼                            ▼               │
│         extract_snippets()          try_embed_query()        │
│                │                            │               │
│                ▼                            ▼               │
│    ┌─────────────────────────────────────────────┐         │
│    │          ContextPack (JSON)                  │         │
│    │  files, symbols, snippets, memory, policy    │         │
│    └────────────────────┬──────────────────────────┘         │
│                         │                                   │
│                         ▼                                   │
│              [MCP → IDE → Remote LLM]                        │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

---

## Architect Review (SE: Architect)

**Reviewed by**: SE: Architect  
**Date**: 2026-06-09

### Architectural Perspective on This Report

The AI Architecture audit is outstanding — it merges academic rigor with practical code-level observations. I concur with all findings and want to amplify three areas where the architectural and AI-specific concerns intersect.

First, the **absence of embeddings for code** (Weakness #1, P0) is not just a missing feature — it is an architectural limitation that constrains the entire retrieval pipeline. The current design embeds only episodes and facts (memory), not files and symbols (code). This means `prepare_context_pack` can never do semantic search over the codebase — only keyword search. For a system whose primary purpose is giving AI agents relevant code context, this is a fundamental architectural gap. The storage schema already has a `project_index_status` table; it should be extended with `file_embeddings` and `symbol_embeddings` BLOB columns. The architecture audit's recommendation for connection pooling (R8) is a prerequisite here: embedding 10K files at index time requires sustained database writes that a single connection cannot handle.

Second, the **token budget estimation without enforcement** (Weakness #2, P0) is a stability risk that the architecture audit independently flagged. The AI Architect correctly notes that `estimate_tokens()` is heuristic and not enforced. From an architecture perspective, this is a missing "circuit breaker" — the system should refuse to produce a context pack that exceeds the provider's context window, rather than silently sending an oversized payload that the provider will truncate unpredictably. The right architectural pattern is a `BudgetEnforcer` that runs after snippet extraction and before serialization, dropping lowest-scored snippets until the pack fits.

Third, the **BitNet heuristic stub** (Weakness #8) and the **absence of local embedding models** (Weakness #5) are related architectural concerns. The system needs a "local inference tier" for two reasons: (1) offline operation, and (2) privacy-preserving classification. Currently, the only local model is a non-functional heuristic. The architecture should reserve a well-defined slot — `brainiak-bitnet` or a new `brainiak-local-llm` crate — with a trait interface (`LocalModel: classify + embed + summarize`) and a fallback chain: local ONNX → local GGML → remote provider. Without this tier, every classification, embedding, and summarization task requires a network call, which is both a privacy risk (per the Responsible AI audit) and a latency problem.

### Cross-Cutting Architectural Concerns

1. **No ANN index for embeddings is a scalability blocker shared with the architecture audit:** The AI Architect P0 recommendation to add a vector index (FAISS, usearch) aligns with the architecture audit's concern about SQLite BLOB scalability. The two audits together make a strong case for a dedicated `brainiak-vector` crate that abstracts over HNSW/IVF backends, with SQLite as the default and FAISS as an optional dependency. This crate would serve both memory embeddings (facts/episodes) and future file embeddings.

2. **SSE parsing and hand-rolled JSON mode are security-adjacent:** The AI Architect flags SSE parsing as hand-rolled and JSON mode as unvalidated. The Security audit found no certificate pinning on model provider HTTP calls. Together, these mean that a MITM attacker could inject malformed SSE events or invalid JSON that crashes the parser — a DoS vector. The architecture should adopt `reqwest-eventsource` or `eventsource-client` for SSE, and add JSON schema validation using `schemars` + `validator` before accepting model outputs.

3. **Prompt engineering investment is a documentation concern too:** The AI Architect notes that prompt templates are minimal. The documentation audit found no architecture doc, no MCP tool output schemas, and no integration examples. These are connected: without documented output schemas, no one can write good prompts that consume Brainiak context packs. The architectural investment in prompt engineering requires an investment in documentation — the two are mutually dependent.

### Priority Adjustments

- **Merge P0-3 (file/symbol embeddings) with architecture R4 (service traits)** — file embeddings should be inserted behind a `FileEmbeddingService` trait. This way, the initial implementation can use a remote provider, and a future local ONNX fallback can be swapped in without changing callers.
- **Add a new Architecture Recommendation R12: "Local Inference Tier with Trait Interface"** — this directly addresses BitNet + local embeddings. It should define a `LocalModel` trait with `classify`, `embed`, `summarize`, and `safety_check` methods, plus an `InferenceRouter` that tries local first, remote second.
- **Add a new Architecture Recommendation R13: "Context Budget Circuit Breaker"** — separate from token budget estimation, this should be a hard enforcement layer that rejects packs exceeding `max_tokens` and provides a `TrunContextPack` response with dropped files documented in `excluded`.
- **Deprioritize P2-9 (prompt engineering) until R1 (modularize MCP) is complete** — rich prompt templates need a registry infrastructure, and the current `brainiak-mcp` god crate cannot support a prompt versioning system. Prompt engineering is blocked on architecture.

---

*This Architect Review provides a system-level perspective on the AI Architecture audit findings. It should be read alongside the original AI Architect report.*

---

*End of audit.*

---

## Security Review (SE: Security)

**Reviewed by**: SE: Security  
**Date**: 2026-06-09

### Security Perspective on This Report

The AI Architecture audit is technically excellent, but it systematically underweights security and overweights functionality. Every "good but gated" or "weak point" in the AI architecture is simultaneously a security risk — and several of the AI-focused recommendations, if implemented without security guardrails, would create new attack surfaces.

The most significant underweighted risk is the **absence of embeddings for code** combined with the **no ANN vector index** finding. The AI Architect frames these as feature gaps ("dense semantic search of codebase is impossible today"), but from a security perspective, the fact that Brainiak sends text-based code snippets to remote embedding providers is already a data-leakage event. If the system had local embeddings via ONNX/tract (Recommendation P0-3), it could keep code entirely on-device. Conversely, the recommendation to compute file embeddings and send them to remote providers is a privacy expansion: it increases the volume of data leaving the machine, rather than decreasing it. Any "local model" recommendation must be coupled with a "default-off for remote providers" policy.

The **hand-rolled SSE parsing** is another architecturally "medium" severity that is actually a security concern. The Security audit identified no certificate pinning on `reqwest` calls. Together, these mean that a MITM attacker (exploiting the lack of pinning) could inject malformed SSE chunks that crash the parser or cause the system to accept tampered model outputs. A malformed SSE event that injects a fake `tool_calls` directive could trigger unauthorized file reads through the MCP layer.

The token budget "Critical Gap" (unenforced `estimate_tokens`) also has a security dimension. When context packs exceed the provider's context window, the provider silently truncates from the tail. In a worst-case scenario, this could drop the policy notes and `excluded` items from the end of the prompt, leaving the model with a context pack that lacks context about what it is NOT allowed to do. This is an indirect prompt injection vector: the user overfills the context window, the guardrails fall off, and the model becomes more manipulable.

### Security-Cross-Cutting Concerns

1. **Embedding scalability without security review creates data exposure risk:** The AI Architect recommends computing file embeddings and sending them to remote providers. If done without the Responsible AI audit's content scanning (REC-1), this means entire files — including those with secrets — are sent to embedding providers. The embedding call is silent (BM25-only fallback), so users may not realize their data is leaving the machine.

2. **Prompt injection scanning is under-prioritized as P2:** The AI Architect rates this "medium" but the Security audit rates it P1 (Critical). This is a serious priority disagreement. Prompt injection through indexed files is not a theoretical concern; it is a demonstrated attack pattern. Before adding any new AI features (embeddings for code, query expansion, provider failover), the system must have a content scanning layer in place.

3. **Provider failover without TLS pinning is a security trap:** The recommendation to add provider health-based failover (P1-7) is functionally correct but security-blind. If provider A is down and the system rotates to provider B, and neither has certificate pinning, an active MITM can intercept both. Failover logic should validate certificates on every rotation, not assume the first connection was secure.

4. **BitNet stub creates a security anti-pattern:** The heuristic `BRAINIAK_BITNET_ENABLED` keyword-matching stub gives users false confidence in local inference. If a user sees "BitNet" in the codebase, they may believe their data never leaves the machine. The Security audit recommends removing the stub entirely until a real local model is available.

### Priority Adjustments from Security Viewpoint

- **Retain P0-1 (hard token budget enforcement) at P0** — but add a security requirement: during truncation, policy notes and excluded items MUST be preserved at the front of the context, never dropped. This prevents guardrail stripping.
- **Demote P0-3 (file/symbol embeddings) to P1 unless coupled with local-only embedding** — sending file content to remote providers for embedding is a privacy regression, not a feature. The Security audit recommends a local ONNX fallback as a prerequisite for any file embedding.
- **Raise P2-11 (prompt injection detection) to P0** — this is the highest-impact security fix for the AI pipeline. It should block all other context-pack enhancements until it is implemented.
- **Add a new Security recommendation: "TLS Certificate Pinning for All Model Providers"** — every provider rotation (failover or primary) should validate against a pinned SPKI hash. This closes the gap between provider failover (reliability) and MITM risk (security).

---

## Responsible AI Review (SE: Responsible AI)

**Reviewed by**: SE: Responsible AI  
**Date**: 2026-06-09

### Responsible AI Perspective on This Report

The AI Architecture audit is the most technically detailed of the four reports, and its findings have profound Responsible AI implications that the original auditor partially acknowledged but did not fully explore. The audit correctly identifies that embeddings exist only for memory (episodes/facts), not for code (files/symbols), and frames this as a feature gap. From an RAI perspective, this gap is actually a **privacy protection by default** — the system currently does NOT send source code content to remote embedding providers. The P0 recommendation to "compute and store embeddings for files and symbols" would, if implemented using remote providers, create a massive new data egress channel: entire file contents would be sent to embedding APIs for vectorization. Before any file embedding feature ships, the system must have content scanning (RAI REC-1), PII redaction (RAI REC-8), and consent enforcement (RAI REC-4) in place. The AI Architect's recommendation is correct in direction but dangerous in sequencing — embedding code before building the data egress gateway would be a privacy regression, not an improvement.

The **token budget enforcement gap** (P0-1) has an RAI dimension that goes beyond stability. When a context pack exceeds the provider's context window, the provider silently truncates from the tail. In the current `ContextPack` structure, policy notes and excluded-item documentation appear at the end of the serialized JSON. This means truncation is most likely to drop the very information that tells the model what it is NOT allowed to do — a form of **guardrail stripping**. An attacker who can inflate the context pack (by adding large files to a workspace) can cause the model to lose its safety instructions. The fix is not just to enforce the token budget, but to ensure that policy notes and safety instructions are always placed at the **beginning** of the context pack, never at the tail. This is a Responsible AI requirement that the AI Architect's recommendation does not address.

The **memory consolidation weakness** (Section 4.3) — that `consolidate_memory` is rule-based rather than AI-driven — has an RAI angle that cuts both ways. On one hand, rule-based consolidation is more predictable, more transparent, and easier to audit than LLM-driven summarization. It avoids the risk of an LLM hallucinating false memories or introducing bias into episode summaries. On the other hand, it produces low-quality summaries that may misrepresent the original events, which is itself a form of inaccuracy. The RAI-optimal path is a **hybrid approach**: use rule-based grouping for determinism and auditability, but add an optional LLM summarization step that is clearly labeled as "AI-generated summary" (not ground truth) and can be disabled per workspace. This preserves transparency while improving quality.

The **BitNet heuristic stub** (Weakness #8) is an RAI concern because it creates **false confidence in local inference**. If a user sees "BitNet" in the codebase and believes their data never leaves the machine, they may share more sensitive information than they would with a remote provider. The stub's keyword-matching (`task.contains("fix")`) is not just technically inadequate — it is misleading. The Responsible AI fix is to either remove the stub entirely and replace it with a clear "no local model available" message, or to implement a real local inference tier with the `LocalModel` trait that the Architecture audit's review proposed.

### Cross-Cutting RAI Concerns

1. **Embedding scalability without content safety is a privacy time bomb:** The AI Architect recommends adding a vector index (FAISS, usearch) and computing file embeddings. If implemented without the data egress gateway (RAI REC-1), this means every file in every workspace will have its content sent to a remote embedding API. For a system that proudly advertises "local-first," this would be a fundamental contradiction. The vector index recommendation must be coupled with a local embedding fallback (ONNX/tract) as a prerequisite, not a follow-up.

2. **Prompt engineering investment (P2-9) must include safety prompts:** The AI Architect notes that system prompts are minimal (1–2 sentences). From an RAI perspective, these prompts are the primary mechanism for instructing the model about safety boundaries, content restrictions, and ethical guidelines. A 1-sentence system prompt cannot convey "do not generate exploit code, do not exfiltrate user data, do not produce discriminatory outputs." Prompt engineering investment should prioritize safety instructions over few-shot examples or chain-of-thought wrappers.

3. **No query expansion is actually a privacy feature:** The AI Architect flags the absence of query expansion/rewriting as a weakness (P1-6). However, query expansion that sends the user's task text to an LLM for rewriting creates an additional data egress event. If the user's task contains sensitive information ("fix the payment processing bug in customer SSN validation"), the rewritten query would also contain that information and be sent to a second provider call. Any query expansion feature must apply the same content scanning and PII redaction as the primary context pack pipeline.

4. **Provider failover (P1-7) must include consent re-checking:** If provider A fails and the system rotates to provider B, the user may have consented to provider A but not provider B. The current `approved_model_providers` list is a workspace-level allowlist, but there is no per-provider consent record. Failover should check whether the user has previously consented to the fallback provider, and if not, pause and request consent rather than silently routing data to an unapproved destination.

### Priority Adjustments from RAI Viewpoint

- **Demote P0-3 (file/symbol embeddings via remote provider) to P1 unless local embedding is available first.** Sending file contents to remote embedding APIs without content scanning is a Critical privacy risk. The correct sequencing is: (1) implement content scanning and PII redaction, (2) implement local ONNX embedding fallback, (3) then enable remote file embedding as an opt-in feature. This reverses the AI Architect's priority ordering.

- **Elevate prompt injection detection (P2-11) to P0.** The AI Architect rates this as "medium impact" (P2), but the Security audit rates it P1 (Critical), and the RAI audit rates the underlying content scanning gap as Critical (R1, R5). This is the highest-priority AI safety fix. It should block all other AI feature enhancements until implemented.

- **Add "safety-first prompt engineering" as a new P1 recommendation.** Before investing in few-shot examples or chain-of-thought wrappers (P2-9), the system should define mandatory safety instructions that are prepended to every context pack. These instructions should include: content restrictions, data handling rules, and output safety guidelines. This is a prerequisite for any prompt engineering investment.

- **Add "consent-aware provider failover" as a requirement for P1-7.** Provider health-based rotation must not silently route user data to a provider the user has not explicitly approved. The `approved_model_providers` list should be treated as a consent record, not just an allowlist.

- **Restructure P0-1 (token budget enforcement) to include guardrail preservation.** The token budget enforcer must guarantee that policy notes, safety instructions, and excluded-item documentation are never truncated. These should be placed at the front of the serialized context pack with a reserved token budget, and only file snippets should be subject to greedy dropping.---

---

## AI Architecture Review (ai-architect)

**Reviewed by**: ai-architect  
**Date**: 2026-06-09

### AI Architecture Perspective on This Report

The AI Architecture audit is a technically rigorous assessment of Brainiak's ML pipeline, but its own recommendations contain AI/ML architectural risks that the original audit did not flag. The most significant of these is the **sequencing danger in P0-3**: the recommendation to compute and store embeddings for files and symbols is framed as a pure feature addition, but from an AI systems architecture perspective, it is a **massive increase in data egress surface area**. Embeddings are not magically local—they require sending file content to an embedding API. For a 10K-file workspace, this means thousands of API calls during initial indexing. Without a local embedding fallback (the audit's own P1-4 recommendation), this P0 feature would make Brainiak's local-first claim operationally false. The AI architect recommends reversing the sequence: implement local ONNX embedding first (P0), then enable file embeddings as a toggleable feature that defaults to local.

The hand-rolled SSE parsing (Section 5.2) is flagged as a weakness but its AI architecture implications are understated. In production AI systems, streaming response parsing is a critical path. The current implementation manually buffers bytes and splits on newlines—this is not just brittle, it is **non-interruptible**. If a model provider sends a very large SSE chunk, the buffer grows unbounded, and because the parsing is synchronous within the async stream_chat task, it blocks the tokio executor. The AI architect recommends adopting reqwest-eventsource or eventsource-client for proper backpressure and cancellation.

The BitNet heuristic stub is correctly rated as a weakness, but the AI architect views it as an **architecture-incompatibility issue**, not just a missing feature. Brainiak's architecture assumes a tiered inference model: classification - context retrieval - model chat - output safety. Without a real classification tier, the system cannot make intelligent decisions about which retrieval path to use. The AI architect recommends replacing the stub with a real ONNX classifier as a **P0 foundational change**.

### Cross-Cutting AI Concerns

1. **Embedding pipeline is not architecturally isolated from the retrieval pipeline.** The audit notes that try_embed_query is called inline during prepare_context_pack with no caching. This means an embedding provider failure or latency spike stalls context pack assembly. In AI-native architectures, embedding and retrieval should be decoupled through an **embedding service** with its own queue, cache, and fallback.

2. **No online learning or A/B testing infrastructure for retrieval quality.** The audit evaluates the ranking system against academic criteria but does not assess it against real-world AI performance. There is no mechanism to test whether k1=1.2, b=0.75 produces better LLM outputs than k1=1.5, b=0.5. A mature AI architecture includes a brainiak-experiments crate with dataset versioning and model evaluation pipelines.

3. **The ContextPack structure is not versioned or schema-evolved.** The audit notes tool registry drift, but the same drift exists in the context pack schema. Each IDE may expect different JSON shapes. The AI architect recommends adding a schema_version field to ContextPack and versioning the JSON serialization with migration support.

4. **Prompt injection detection (P2-11) is rated too low.** The AI architect agrees with Security and RAI that this should be P0. But from an AI architecture perspective, prompt injection is not just a scanning problem—it is a **model interaction design problem**. A more robust architecture would wrap each snippet in XML/Markdown delimiters, making prompt injection structurally harder to execute.

5. **Provider failover (P1-7) lacks an AI-native circuit breaker pattern.** The audit recommends health-based rotation, but AI providers fail in specific ways: rate limits (429), context window overflow (400), content policy violations (400), and hallucination cascades. The AI architect recommends a **provider circuit breaker** with per-failure-mode backoff.

### Priority Adjustments from AI Architecture Viewpoint

- **Reverse the embedding sequence: P0 = local ONNX model, P1 = file embeddings.** Implementing file embeddings before local embedding makes Brainiak dependent on remote providers for its core value proposition.
- **Elevate prompt injection detection to P0 with delimiter-based context formatting.** Structural defenses are as important as content scanning.
- **Add a new P1 recommendation: Implement a Provider Circuit Breaker with Failure-Mode Classification.** Replace simple failover with per-error-code backoff strategies leveraging the ToolError enum.
- **Add a new P2 recommendation: Add ContextPack Schema Versioning.** The primary AI output deserves the same schema evolution discipline as SQLite.

---

*This AI Architecture Review provides an AI/ML systems perspective on the AI Architecture audit findings. It should be read alongside the original AI Architect report.*

---

## Documentation Review (SE: Tech Writer)

**Reviewed by**: SE: Tech Writer  
**Date**: 2026-06-09

### Documentation Perspective on This Report

The AI Architecture audit is the most feature-rich of the four reports, proposing significant new capabilities (file embeddings, vector indexes, AST-aware extraction, query expansion, provider failover). From a documentation standpoint, each of these proposals represents a **documentation multiplier** — every new feature requires user-facing explanation, integration guidance, and troubleshooting content that does not yet exist. The current documentation set (`docs/getting-started.md`, `docs/retrieval-engine.md`, `docs/memory-engine.md`, `docs/mcp-action-plan-2026-06-08.md`) covers the existing system adequately for an alpha, but it would be overwhelmed by the scope of changes recommended here. The audit should include a documentation impact assessment for each recommendation: what new documents are needed, what existing documents must be updated, and what user-facing communications must change.

The most critical documentation gap specific to this report is the **absence of a context pack schema reference**. The audit dedicates Section 2 to `prepare_context_pack` and identifies that the `ContextPack` is serialized as raw JSON with no canonical formatting. Different IDEs interpret this JSON differently, leading to inconsistent model behavior. But the deeper problem is that **no document defines what a `ContextPack` is supposed to contain**. There is no schema reference, no field-level documentation, and no example of a well-formed context pack. The `brainiak-core` types have Rust doc comments, but these are not accessible to IDE developers, integration partners, or users who want to understand what Brainiak sends to their LLM provider. A `ContextPack` schema reference document — with field descriptions, example payloads, and versioning notes — is a prerequisite for the prompt engineering investment (P2-9) and the ContextPack schema versioning that the AI Architecture review recommends.

The prompt engineering assessment (Section 6) identifies that system prompts are minimal (1–2 sentences) and that Brainiak does not control the final prompt sent to the LLM. This is not just a prompt engineering gap — it is a **documentation gap at the integration boundary**. Brainiak's value proposition is "give AI agents relevant context," but there is no document that tells IDE developers or agent authors *how to consume* a Brainiak context pack. Without an integration guide that explains the expected prompt structure, tool call patterns, and context pack interpretation, each IDE must reverse-engineer the JSON format. The result is the inconsistency the audit observes. An "Integration Guide for AI Agents and IDEs" would solve this by defining the contract between Brainiak and its consumers.

### Cross-Cutting Documentation Concerns

1. **Every P0/P1 recommendation creates undocumented integration surface.** File embeddings (P0-3) require an embedding configuration guide. Vector indexes (P0-2) require a scaling and performance guide. AST-aware extraction (P1-5) requires a language support matrix. Query expansion (P1-6) requires a query rewriting behavior reference. None of these documents exist, and none are called out in the audit's recommendations. The documentation cost of each feature should be estimated alongside the engineering cost.

2. **The retrieval engine documentation (`docs/retrieval-engine.md`) is already drifting from the code.** The audit notes that the documentation claims a 4K default token budget while the code uses 12K. This is a concrete example of the general problem: technical documentation that describes intended behavior rather than actual behavior. The fix is not just to update the number — it is to establish a documentation update discipline that runs alongside code changes, ideally automated through the ToolRegistry or CI checks.

3. **The "BitNet" naming creates user-facing confusion.** The audit identifies BitNet as a heuristic stub, but the name "BitNet" implies a real neural network (specifically, the 1-bit LLM architecture from Microsoft Research). Users who see "BitNet" in the codebase, configuration, or documentation may believe Brainiak has a local LLM capability that it does not possess. This is a documentation-induced false confidence problem that the Responsible AI audit also flagged. The name should either be changed to something that accurately reflects the heuristic nature (e.g., `keyword_classifier`) or prominently documented as "placeholder — not a real neural network."

4. **No performance or scaling documentation exists.** The audit identifies that BM25 is recomputed on every query, that SQLite BLOBs will not scale beyond ~10K episodes, and that the 500-episode limit silently excludes older relevant results. None of these scaling characteristics are documented for users. A "Performance Characteristics and Limits" guide would help users set appropriate expectations and configure their workspaces accordingly (e.g., workspace size limits, episode retention policies).

5. **The hybrid ranking algorithm deserves a standalone explainer.** The audit's Section 1.1 table is the clearest explanation of Brainiak's ranking system that exists anywhere. It should be promoted to `docs/retrieval-engine.md` with expanded rationale for each signal weight, examples of how signals combine, and guidance on when the ranking may produce suboptimal results. Users who understand the ranking system can write better task descriptions and get better context packs.

### Priority Adjustments from Documentation Viewpoint

- **Add "Create ContextPack Schema Reference" as a Priority 1 documentation task.** This is the integration contract that every IDE and agent consumer needs. Without it, the prompt engineering investment (P2-9) has no foundation — you cannot engineer prompts around a structure that is not documented.

- **Add "Create Integration Guide for AI Agents and IDEs" as a Priority 1 documentation task.** This guide should define: how to consume a context pack, how to format it into a prompt, how to handle tool calls, and how to interpret policy notes. It is the missing link between Brainiak's output and the LLM's input.

- **Add "Update `docs/retrieval-engine.md` to match actual code behavior" as a Priority 1 task.** The 4K vs 12K token budget drift is a concrete inaccuracy that should be fixed immediately. More broadly, the retrieval engine doc should be audited against the current code and updated to reflect actual defaults, actual algorithms, and actual limitations.

- **Add "Rename or clearly document BitNet as a placeholder" as a Priority 2 task.** The current naming creates false confidence. Either rename the module to accurately reflect its heuristic nature, or add prominent "NOT A REAL NEURAL NETWORK" documentation in every user-facing reference.

- **Add "Create Performance Characteristics and Limits guide" as a Priority 2 task.** Users need to know the scaling boundaries (10K episode limit, 500-episode retrieval window, BM25 recomputation cost) to configure their workspaces effectively and set appropriate expectations.
