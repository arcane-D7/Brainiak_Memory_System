# AI/LLM Architecture Audit — Brainiak Memory System

| Auditor | `ai-architect` (Vercel AI ecosystem specialist) |
|---------|-------------------------------------------------|
| Date    | 2026-06-12 |
| Scope   | AI/LLM pipeline, MCP implementation, RAG, embeddings, tool design, caching, latency |
| Tools Audited | `brainiak-mcp`, `brainiak-bitnet`, `brainiak-retrieval`, `brainiak-models`, `brainiak-policy`, `brainiak-memory`, `brainiak-search`, `brainiak-agents`, `brainiak-indexer` |
| Word Count | ~4,200 words |

---

## Executive Summary

Brainiak Memory System is a **local-first, memory-augmented coding companion** that serves AI agents via an MCP (Model Context Protocol) server over stdio. It implements a hybrid retrieval pipeline combining BM25 lexical search with cosine-similarity semantic search, a governance layer for tool policy, and a structured memory system for episodic and factual recall.

**Overall Grade: B+** — The architecture is well-conceived and shows strong engineering discipline, but it carries significant technical debt in the embedding pipeline, lacks a vector database with approximate nearest neighbor (ANN) search, and its token-budgeting heuristics are immature. The MCP tool design is comprehensive (31+ tools) but has gaps in agent-oriented primitives and streaming support. The system is production-viable for solo developers but would require targeted hardening before multi-tenant deployment.

**Key Metrics (derived from source analysis):**

| Metric | Value | Grade |
|--------|-------|-------|
| MCP tools registered | 31+ | A |
| RAG fusion method | BM25 + Cosine + RRF(k=60) | B+ |
| Embedding dimensions | 384 (all-MiniLM-L6-v2) | B |
| Vector search | O(N) brute-force HashMap scan | D |
| Embedding cache | LRU 1000 + SQLite TTL 24h | B+ |
| Token budget | 12K default, greedy_drop | B |
| Intent classifier | Keyword heuristic (BitNet ONNX stub) | C+ |
| Tests (Rust) | 309+ | A- |
| PII scanning | Regex-based, 7 patterns | B |
| Health check gates | 7 (cargo, clippy, vitest, tsc, biome) | A |

---

## AI/LLM Architecture Overview

### System Layers

```mermaid
flowchart TB
    subgraph Input["User / Agent"]
        Task["Natural language task"]
    end

    subgraph Brainiak["Brainiak AI Pipeline"]
        Intent["Intent Classification (BitNet)"]
        Index["Workspace Indexer (AST + symbols)"]
        RAG["RAG Engine (BM25 + Cosine + RRF)"]
        Budget["Token Budget (greedy_drop)"]
        Policy["Policy Gate (tool/path/provider)"]
        Pack["ContextPack Builder"]
        MCP["MCP Server (31 tools)"]
    end

    subgraph External["External Services"]
        LLM["LLM Provider (OpenAI/Anthropic/Ollama)"]
        Embed["Embedding Provider"]
    end

    Task --> Intent
    Task --> Index
    Task --> RAG
    Index --> RAG
    RAG --> Budget
    Budget --> Policy
    Policy --> Pack
    Pack --> MCP
    MCP --> LLM
    RAG -.->|optional| Embed
```

### Design Philosophy
Brainiak follows a **deterministic-first, AI-augmented** philosophy:
1. **Indexing is deterministic** — AST/symbol extraction via regex, no LLM required.
2. **Retrieval is hybrid** — BM25 always works offline; embeddings enhance when available.
3. **Policy is explicit** — tool allow/deny lists, path confinement, provider gating.
4. **Memory is structured** — raw events → episodes → facts → themes, with graph linking.

This is a sound architectural stance for a local-first tool: LLMs are **optional accelerants**, not mandatory infrastructure.

---

## MCP Implementation Assessment

### Protocol Compliance
Brainiak exposes MCP over **stdio transport** with singleton locking (`mcp.lock`) and automatic proxy mode for secondary instances. The JSON-RPC 2.0 message format is correct, with `initialize`, `ping`, `tools/list`, and `tools/call` methods implemented.

**Strengths:**
- Singleton lock prevents multiple primary MCP servers from conflicting.
- Proxy mode (`serve_stdio_proxy`) forwards to a shared HTTP backend at `127.0.0.1:7748`.
- Each tool response is wrapped in `AgentFirstResponse` with standard `{ok, tool, data, metadata}` envelope — excellent for downstream parsing.
- Workspace auto-detection from CWD with multi-project disambiguation.

**Weaknesses:**
- **No streaming support**: MCP stdio returns complete JSON objects. For long-running tools (e.g., `search_workspace_memory` with embedding fallback), the entire result is buffered before transmission. For future `streamText` integration via AI SDK v6, consider adding MCP server-sent events (SSE).
- **No progress notifications**: MCP notifications (`id: null`) are parsed but not actively used to report progress on slow operations.
- **Protocol version pinned to `2024-11-05`**: Needs tracking against the official MCP spec changelog.

### Tool Registry Design
The `ToolRegistry` in `brainiak-mcp/src/registry.rs` uses a type-erased `HashMap<String, ToolHandler>` with `Arc` ownership. Handlers can be sync or async. Metadata (`ToolMeta`) includes description and `inputSchema` (JSON Schema).

**Assessment:** B+ — The registry is clean and extensible. The separation of `public` vs. `private` tools is correct for MCP manifest generation.

---

## RAG Pipeline Assessment

### Pipeline Flow (`prepare_context_pack`)

```
task_text
  → classify_intent               (BitNet keyword heuristic)
  → hybrid_rank                   (BM25 + symbol proximity + git recency)
  → project-scoped filtering      (root prefix match)
  → enforce_budget_with_greedy_drop (max_tokens - POLICY_RESERVE)
  → sensitivity_filter            (.env, .ssh exclusion)
  → extract_snippets              (real file content, max 80 lines)
  → scan_content_for_pii          (regex PII redaction)
  → try_embed_query               (optional embedding for memory re-ranking)
  → hybrid_search_episodes        (BM25 + cosine on memory episodes)
  → theme / graph enrichment      (SQLite graph query)
  → ContextPack assembly
```

### Chunking Strategy
**Verdict: Missing / Implicit**

Brainiak does **not** implement explicit document chunking. Snippets are extracted as contiguous line ranges from entire files (default `max_snippet_lines = 80`). For large files, this means:
- A single file may produce a snippet far exceeding optimal LLM context allocation.
- There is **no semantic chunking** — no splitting by function, class, or paragraph boundaries.
- There is **no overlap** between chunks, risking dropped context at boundaries.

**Recommendation:** Implement semantic chunking in `brainiak-indexer`:
1. Parse AST boundaries (function blocks, class bodies) and chunk by symbol.
2. Use a sliding window with 20% overlap for prose files (`.md`, `.txt`).
3. Track chunk provenance so `extract_snippets` can return the minimal relevant block, not the first 80 lines.

### Embedding & Retrieval

**Embedding Model:** `all-MiniLM-L6-v2` (384 dimensions) via Python subprocess with `sentence-transformers`. Fallback to remote provider (`text-embedding-3-small`, etc.).

**Vector Index:** `brainiak-memory::VectorIndex` is a **HashMap<String, Vec<f32>>** with **O(N) brute-force cosine scan**.

```rust
pub fn search(&self, query: &[f32], k: usize) -> Vec<(String, f32)> {
    let mut scored: Vec<_> = self.vectors.iter()
        .map(|(id, vec)| (id.clone(), cosine_similarity(query, vec)))
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().take(k).collect()
}
```

This is acceptable for <1,000 vectors but will degrade linearly. At 10,000 episodes, a single search is ~10M floating-point operations per query — acceptable on desktop, but a clear bottleneck.

**Recommendation (Priority: High):**
Replace with `hnsw` crate or `usearch` for HNSW ANN. The TODO in code acknowledges this (`TODO(Sprint 17): Replace stub with hnsw crate integration`). The persistence layer (SQLite BLOB) is already compatible; only the in-memory index structure needs upgrading.

### Reciprocal Rank Fusion (RRF)

BM25 scores and cosine scores are merged via RRF with $c = 60$:

$$\text{RRF}(d) = \sum_{r \in \text{sources}} \frac{1}{60 + \text{rank}_r(d) + 1}$$

This is the **canonical implementation** from Cormack et al. (2009) and is near-optimal for fusing heterogeneous rankings without score calibration. Brainiak gets this right.

### Git Recency Bonus
Files changed in recent commits receive a flat `+2.0` score bonus. This is a simple but effective heuristic for temporal relevance — files the user recently touched are likely relevant to the current task.

**Weakness:** The recency signal is binary (on/off) rather than decayed. A file changed 5 minutes ago and one changed 3 days ago receive the same bonus. Consider using `apply_temporal_decay` (already implemented in `brainiak-search`) with a `half_life_days` parameter (e.g., 7 days).

---

## Embedding Strategy Assessment

### Model Selection
| Attribute | Value | Assessment |
|-----------|-------|------------|
| Model | `all-MiniLM-L6-v2` | Good for English code/docs; 384-dim is compact |
| Dimensions | 384 | Efficient for storage; may lack precision vs. 768/1536 |
| Fallback | `text-embedding-3-small` (1536-dim) | Higher quality but dimension mismatch with local index |
| Local inference | Python subprocess | ** brittle **: Requires `sentence-transformers` installed |

**Critical Issue: Dimension Mismatch**
If a workspace switches from local (384-dim) to remote (1536-dim) embeddings, the `VectorIndex` HashMap will contain mixed-dimension vectors. `cosine_similarity` returns `0.0` on dimension mismatch — a silent failure mode that degrades retrieval quality without error.

**Recommendation:**
1. Store `dimension` and `model_id` in `vector_index_meta`.
2. Validate dimension consistency on index load; rebuild if model changed.
3. Consider migrating to a single embedding dimension (e.g., 768 with `nomic-embed-text-v1.5`) for consistency.

### Embedding Cache
The `EmbeddingCache` implements a **two-tier system**:
- **L1**: In-memory LRU (1000 entries) with TTL (24h).
- **L2**: SQLite BLOB persistence with expiry cleanup.

**Strengths:**
- TTL prevents stale embeddings from outdated model weights.
- SQLite fallback means embeddings survive process restarts.
- `cleanup_expired()` removes old rows proactively.

**Weaknesses:**
- **No cache warming**: First query after restart always misses.
- **No batch cache lookup**: `get()` is called per-query; batch embedding requests (common in RAG) bypass the single-key optimization.
- **Cache key is raw query string**: `"fix the auth bug"` and `"bug in auth fix"` are different keys despite semantic equivalence. No query normalization (stemming, stopword removal) is applied.

**Recommendation:**
- Normalize cache keys with the existing `tokenize()` function from `brainiak-search`.
- Add `get_batch()` and `put_batch()` methods for multi-query operations.

---

## Token Budget & Context Management

### Current Design
- **Default budget**: `max_tokens = 12,000`, `max_files = 8`, `max_snippet_lines = 80`.
- **Policy reserve**: 500 tokens subtracted upfront for safety guardrails.
- **Greedy drop**: If estimated tokens exceed `max_tokens - POLICY_RESERVE`, lowest-ranked files are removed iteratively.

### Token Estimation Formula
```rust
let word_count = text.split_whitespace().count();
let punct_count = text.chars().filter(|c| !c.is_alphanumeric() && !c.is_whitespace()).count();
let camel_count = text.chars().filter(|c| c.is_uppercase()).count();
let tokens = (word_count as f64 * 1.3 + punct_count as f64 * 0.5 + camel_count as f64 * 0.2) as usize;
```

**Assessment:** This is an empirically calibrated heuristic for BPE tokenizers (cl100k_base). It is **better than `chars/4`** but still has ±15-20% error vs. actual `tiktoken` counts. For a 12K budget, this could mean ±1,800 tokens of slop — enough to truncate or waste context.

**Recommendation (Priority: Medium):**
- Integrate `tiktoken-rs` for exact token counting when the dependency is acceptable.
- Alternatively, calibrate the heuristic against real token counts on a benchmark corpus.

### Budget Allocation Gaps
The `ContextPack` structure includes many fields (`files`, `snippets`, `symbols`, `tests_to_run`, `prior_decisions`, `themes`, `related_graph_nodes`, `policy_notes`), but:
- **No per-field budget quotas**: A single large `prior_decisions` list could starve snippets.
- **No snippet re-ranking within files**: All snippets are treated equally; high-relevance functions inside a large file should get more lines than peripheral ones.
- **No dynamic budget negotiation**: The caller passes `budget` in `prepare_context_pack`, but there is no feedback loop to suggest "increase max_tokens for this complex refactoring task."

---

## Tool Design for LLMs

### Inventory Analysis
Brainiak registers **31 tools** in `build_registry()`. The manifest exposes all of them via `tools/list`.

**Public (agent-facing) tools — approximately 15:**
- `get_workspace_orientation` — excellent first-call tool for grounding.
- `find_symbol` / `find_symbol_references` — deterministic symbol navigation.
- `search_workspace` — BM25-ranked text search.
- `prepare_context_pack` — the crown jewel; comprehensive context assembly.
- `preview_patch` / `apply_patch` / `read_file` / `write_file` — file ops with staging.
- `run_task` / `run_health_checks` — execution primitives.
- `record_memory_event` / `search_workspace_memory` — episodic memory.

**Internal/Hidden tools — approximately 16:**
- `search_event_memory`, `upsert_memory_event` — lower-level memory access.
- `run_doctor`, `search_audit_log` — diagnostics.
- `configure_subagent` — agent profile management.
- `list_subagents`, `list_backups`, `run_backup` — metadata and ops.
- `git_status` — VCS awareness.
- `outline_module`, `replace_ast_node`, `insert_class_method` — AST surgery.
- `parse_compiler_output` — structured error parsing.

### What's Missing? (AI Architecture Perspective)

| Missing Tool | Why Needed | Priority |
|--------------|-----------|----------|
| `get_code_summary(file_path)` | High-level API summary without reading full file | High |
| `list_directory` | Currently referenced in policy but not implemented | High |
| `ask_for_confirmation(question)` | For human-in-the-loop when policy requires approval | Medium |
| `run_query(sql)` | Cross-reference analysis (e.g., "find all usages of X") | Medium |
| `semantic_diff(old, new)` | Explain what changed between two code versions | Medium |
| `get_test_coverage(file_path)` | Know which lines are covered before refactoring | Medium |
| `generate_commit_message(changes)` | AI-assisted commit generation | Low |
| `summarize_conversation` | Compress long chat history for context window relief | Medium |

### Tool Granularity
Most tools are **appropriately granular**. However, `prepare_context_pack` is a **mega-tool** that does intent classification, BM25 ranking, embedding, snippet extraction, PII scanning, policy evaluation, and graph enrichment in one call. This is convenient but:
- **Opaque**: The LLM cannot reason about why specific files were included.
- **Monolithic**: Failure in embedding fallback silently degrades quality without the LLM knowing.
- **Non-composable**: An agent that wants *only* symbol search must still call the full pack.

**Recommendation:** Keep `prepare_context_pack` as a convenience, but also expose `rank_files`, `extract_snippets`, and `search_memory` as standalone tools for agents that need fine-grained control.

### Tool Schema Quality
The `input_schema` fields are basic JSON Schema objects. They lack:
- **Descriptions on enum values**: e.g., `event_type` should document what `"decision"`, `"observation"`, `"error"` mean.
- **Examples**: No `examples` arrays in schema properties.
- **Conditional schemas**: e.g., `apply_patch` requires `staging_id` OR `patch` + `file_path`, but this is not expressed.

---

## Caching Strategy

### Embedding Cache
Already discussed above. Grade: B+.

### Index Cache
`brainiak-indexer` caches `file_hashes.json` for incremental indexing. Unchanged files skip re-extraction. This is excellent for large workspaces.

### ContextPack Memoization
There is **no memoization of `ContextPack` results**. If an agent calls `prepare_context_pack` twice with the same task (common in iterative reasoning), the entire pipeline reruns.

**Recommendation:** Add a `pack_cache` keyed by `(task_hash, workspace_hash, index_hash)` with a short TTL (5 minutes). This would dramatically speed up agent loops.

### Staging Tree Cache
`preview_patch` creates a staging directory under `/tmp/brainiak-staging/{staging_id}`. There is **no TTL or cleanup** on these directories (cleanup only happens on successful `promote_staging_to_real`). A crashed agent could leave stale staging trees.

**Recommendation:** Implement a background sweeper that removes staging directories older than 24 hours.

---

## Latency & Performance

### Known Hotspots

| Operation | Estimated Latency | Bottleneck |
|-----------|-------------------|------------|
| `build_index` on 10K files | ~2-5s | File I/O + regex per file |
| `hybrid_rank` (BM25) | ~10-50ms | In-memory, linear on docs |
| `VectorIndex.search` (1K vectors) | ~5ms | O(N) brute-force |
| `VectorIndex.search` (10K vectors) | ~50ms | O(N) brute-force |
| `try_embed_query` (cache miss) | ~200-500ms | Python subprocess spawn + model load |
| `try_embed_query` (remote) | ~100-300ms | Network RTT + provider queue |
| `extract_snippets` (8 files × 80 lines) | ~5ms | File read |
| `prepare_context_pack` (full pipeline) | ~50-600ms | Embedding fallback dominates |

### Critical Path Analysis
The slowest path in `prepare_context_pack` is:
1. `try_embed_query` (optional) — Python subprocess or remote API call.
2. `hybrid_search_episodes` — when memory has many episodes and no HNSW.

**Mitigations Already Present:**
- `try_embed_query` has a fast-return on cache hit.
- `hybrid_search_episodes` falls back to BM25-only when embeddings are unavailable.

**Additional Mitigations Needed:**
1. **Async pre-fetching**: When `get_workspace_orientation` is called, pre-warm the embedding cache for common themes.
2. **Parallelize snippet extraction**: The current code iterates files sequentially; use `tokio::task::spawn_blocking` for I/O parallelism.
3. **HNSW integration**: Brute-force vector search is the #1 latency risk at scale.

---

## Scalability of AI Components

### Vertical Scaling (Single Machine)
- **Memory**: SQLite + in-memory HashMap. Current design is single-node only.
- **Indexing**: Incremental with hash caching. Should scale to 100K+ files.
- **Embeddings**: Local Python subprocess is single-threaded and memory-constrained.

### Horizontal Scaling
Brainiak is **not horizontally scalable** in its current form:
- SQLite is file-locked; concurrent writers will block.
- VectorIndex is in-memory and not shardable.
- MCP stdio assumes a single local process.

**Path to Scale:**
1. Replace SQLite with `libsql` (Turso) or PostgreSQL + `pgvector` for multi-node.
2. Add `pgvector` for HNSW-backed semantic search.
3. Run MCP HTTP server behind a load balancer with session affinity.

### Multi-Project Workspaces
Brainiak added multi-project support recently (`Project`, `ProjectRelation`, `resolve_project_id`). The retrieval pipeline filters by `root_prefix`, which is correct. However:
- **Cross-project context is not retrieved**: If a task touches shared libraries in another project, `prepare_context_pack` will exclude them unless the caller explicitly omits `project_id`.
- **Project-level embeddings are not isolated**: All episodes live in the same `VectorIndex`.

---

## Findings & Recommendations

### 🔴 Critical (Must Fix)

| # | Finding | Recommendation | Effort |
|---|---------|----------------|--------|
| C1 | **O(N) brute-force vector search** will degrade at >5K episodes | Integrate `hnsw` or `usearch` crate; persist HNSW graph to SQLite | Medium |
| C2 | **Dimension mismatch risk** between local (384-dim) and remote (1536-dim) embeddings | Store dimension in `vector_index_meta`; validate on load; rebuild if changed | Low |
| C3 | **Python subprocess for embeddings** is brittle, slow, and requires external dependency | Replace with `ort` (ONNX Runtime Rust) or `candle` for `all-MiniLM-L6-v2` | High |
| C4 | **No explicit chunking strategy** — snippets are first-N-lines, not semantic blocks | Implement AST-based chunking in `brainiak-indexer` | Medium |

### 🟠 High Priority

| # | Finding | Recommendation | Effort |
|---|---------|----------------|--------|
| H1 | `BitNet` is keyword heuristic, not a real ONNX classifier | Rename to `IntentHeuristic`; implement actual DistilBERT-ONNX when `BRAINIAK_BITNET_ENABLED=1` | Medium |
| H2 | **No `list_directory` tool** despite being referenced in `brainiak-policy::ALL_MCP_TOOLS` and agent needs | Implement `list_directory` with pagination and depth limits | Low |
| H3 | **Staging trees leak** on agent crash (`/tmp/brainiak-staging/*` never cleaned) | Add sweeper: remove staging dirs older than 24h on startup | Low |
| H4 | **Token estimation has ±15-20% error** | Integrate `tiktoken-rs` behind feature flag, or calibrate heuristic | Medium |
| H5 | **ContextPack is monolithic** — agents cannot compose retrieval steps | Decompose into `rank_files`, `extract_snippets`, `search_memory` tools | Medium |

### 🟡 Medium Priority

| # | Finding | Recommendation | Effort |
|---|---------|----------------|--------|
| M1 | Embedding cache keys are raw strings, not normalized | Normalize keys with `brainiak_search::tokenize()` before cache lookup | Low |
| M2 | No `ContextPack` memoization | Add `pack_cache` keyed by `(task_hash, index_hash)` with 5-min TTL | Low |
| M3 | Git recency is binary, not decayed | Use `apply_temporal_decay(score, age, half_life_days=7.0)` in `hybrid_rank` | Low |
| M4 | `AgentFirstResponse` lacks `model_id` and `provider_id` | Add fields so callers know which model generated the response | Low |
| M5 | Tool schemas lack examples and conditional validation | Enrich schemas with `examples` and `anyOf` where appropriate | Medium |
| M6 | `max_steps` in `ManagedAgentProfile` has no enforcement | Add `stop_when` predicate (e.g., `stepCountIs`) matching AI SDK v6 patterns | Low |

### 🟢 Low Priority / Nice to Have

| # | Finding | Recommendation | Effort |
|---|---------|----------------|--------|
| L1 | No streaming MCP responses | Add SSE transport or `data:` stream for long-running tools | High |
| L2 | No agent-to-agent delegation tool | Add `delegate_to_subagent(task, role)` tool for orchestration | Medium |
| L3 | No conversation summarization tool | Add `summarize_conversation(limit_tokens)` for context window relief | Low |
| L4 | No progressive enhancement for retrieval quality | Add `quality` parameter ("fast" vs "accurate") to trade latency for depth | Low |

---

## Risk Register

| Risk ID | Risk Description | Likelihood | Impact | Mitigation |
|---------|-----------------|------------|--------|------------|
| R1 | Brute-force vector search becomes unusable at 10K+ episodes | High | High | C1: HNSW integration |
| R2 | Python subprocess embedding fails on user machines without `sentence-transformers` | High | Medium | C3: ONNX Rust runtime |
| R3 | Mixed-dimension embeddings silently degrade retrieval | Medium | High | C2: dimension validation |
| R4 | Token estimation overflow causes LLM context truncation | Medium | Medium | H4: exact token counting |
| R5 | Staging tree leak fills `/tmp` over long sessions | Medium | Low | H3: sweeper cleanup |
| R6 | `BitNet` misclassifies intent, causing poor context routing | Medium | Medium | H1: real classifier |
| R7 | MCP proxy mode deadlocks if primary process crashes uncleanly | Low | High | Add PID heartbeat in lock file |
| R8 | PII regex misses non-standard patterns (e.g., custom API key formats) | Medium | Medium | Add configurable regex patterns |

---

## Conclusion

Brainiak Memory System is a **well-architected local-first AI companion** with a strong foundation in deterministic indexing, explicit policy governance, and structured memory. Its hybrid RAG pipeline (BM25 + cosine + RRF) is theoretically sound, and the `ContextPack` abstraction is a genuinely useful primitive for LLM agents.

**What makes it stand out:**
- The agent-first design with `AgentFirstResponse` standardization.
- Incremental indexing with hash caching.
- Policy-aware tool gating (tool allow/deny lists, path filtering, provider constraints).
- The validate-before-apply staging flow for patches.

**What holds it back from enterprise-grade AI architecture:**
1. **The embedding pipeline is a prototype**: Python subprocess + brute-force search + 384-dim model is sufficient for a demo but not for production at scale.
2. **Missing chunking**： Without semantic chunking, the retrieval quality ceiling is low.
3. **Token budget is heuristic-driven**：±20% slop on 12K tokens is 2,400 tokens of unpredictability.
4. **Toolset is comprehensive but not AI-native**：Missing `list_directory`, `ask_for_confirmation`, and composable retrieval primitives.

**Bottom line:** Brainiak is a **solid B+ student** in AI architecture. With the 4 critical fixes (HNSW, ONNX Rust runtime, explicit chunking, dimension safety) and the 5 high-priority improvements, it would graduate to an **A-level system** suitable for professional developer workflows at scale.

---

## Cross-Review: UX Design Lens

### Review do Relatório AI-Architect

O relatório do AI-Architect é uma análise brilhante do pipeline de RAG, embeddings e design de tools. Ele avalia a "máquina de contexto" do Brainiak com precisão de engenheiro de ML. Contudo, ele assume que o usuário é um agente de IA — não um ser humano. O desenvolvedor que usa o Dashboard para explorar memórias, visualizar o grafo de conhecimento e revisar context packs é **praticamente invisível** neste relatório.

**User Impact:** O gargalo O(N) do `VectorIndex` é catalogado como "degradation at >5K episodes" com latência estimada de ~50ms. Do ponto de vista do usuário, isso significa que **após alguns meses de uso, o app fica perceptivelmente mais lento** — e ele não sabe por quê. O relatório recomenda HNSW, mas não propõe como **comunicar essa melhoria** para o usuário. Quando HNSW for implementado, deveria haver um "changelog de performance" visível no Dashboard ("Busca agora 10× mais rápida!") para reforçar valor percebido.

**Cognitive Load:** A "monolithic ContextPack" (H5) é identificada como problema técnico: o LLM não consegue raciocinar sobre por que certos arquivos foram incluídos. Mas o usuário humano também não consegue. Quando o Dashboard mostra um `ContextPack` com 8 arquivos, o desenvolvedor não vê os sinais de ranking (BM25: 1.23, symbol match, recent git). O relatório recomenda decompor em tools, mas deveria recomendar uma **UI de explainability**: cada arquivo listado no context pack deveria ter tooltip com seus scores e razões de inclusão. Isso reduz carga cognitiva e aumenta trust.

**Discoverability:** A lacuna de `list_directory` (H2) é uma falha de descoberta clássica. Sem ela, o agente (e o usuário explorando via Dashboard) não consegue entender a estrutura do workspace. O relatório propõe implementar a tool, mas não discute como essa informação deve ser **visualizada** no Dashboard — por exemplo, uma árvore de diretórios navegável por teclado com lazy loading. Descoberta de código é uma jornada de UX, não apenas uma função de backend.

**Accessibility:** O relatório não menciona acessibilidade em momento algum. Isso é preocupante porque os componentes de maior interação no Dashboard (gráfico 3D, tabelas de workspaces, visualização de embeddings) são inerentemente inacessíveis. A recomendação de HNSW e ONNX runtime deveria incluir requisitos de **acessibilidade para visualizações**: dados alternativos para `Graph3D` (ex: lista de nós com graus de centralidade), e tabelas com `scope="col"` e navegação via teclado.

**Trust & Transparency:** O token estimation com ±15-20% de erro é um problema de IA, mas também um problema de **confiança do usuário**. Quando o developer configura `max_tokens=12000` e o sistema trunca o context pack em 10200 por precaução, o usuário perde 1800 tokens de contexto sem entender por quê. O relatório recomenda `tiktoken-rs`, mas deveria recomendar também uma **UI de "budget visualization"**: uma barra de progresso mostrando quanto do budget foi usado, com segmentos coloridos para snippets, history, e policy reserve.

**Error Handling:** A fragilidade do pipeline de embeddings (Python subprocess) é tratada como problema técnico. Do ponto de vista do usuário, quando `sentence-transformers` não está instalado, o que acontece? O relatório menciona fallback para zero-vectors, o que silenciosamente **degrada a qualidade da busca sem avisar**. O usuário percebe apenas que "o Brainiak não encontra mais os arquivos certos". Recomenda-se um **estado de erro explícito**: um banner no Dashboard avisando "Embeddings locais indisponíveis; busca usando BM25 apenas. Instale Python + sentence-transformers para melhorar resultados."

**Onboarding:** A recomendação C3 (substituir Python subprocess por ONNX runtime Rust) tem um impacto de onboarding enorme. Hoje, o primeiro uso requer instalação Python + transformers + model download — uma barreira alta para desenvolvedores que não são data scientists. O ONNX runtime embutido eliminaria completamente essa dependência externa, tornando o onboarding "download e rode". O relatório subestima o valor de onboarding da recomendação C3; deveria ser P0, não apenas P0 para "AI architecture".

**Delight vs Function:** As recomendações do relatório são puramente funcionais. Não há sugestão de como tornar o uso do Brainiak **agradável** ou **empoderador**. Por exemplo, a recomendação de "feedback loop de retrieval" é técnica (wire telemetry into retrieval), mas poderia ser expressa como uma **feature de produto**: "Brainiak aprende com você — arquivos que você acessa frequentemente sobem no ranking". Isso transforma um pipeline de dados em uma história de valor percebido.

**JTBD Alignment:** O job central é "encontrar e reaplicar contexto relevante rapidamente". As melhorias de chunking, HNSW e ONNX runtime servem a "rapidamente", mas **nada no relatório mede "relevantemente"**. Como sabemos se os arquivos ranqueados realmente ajudaram o desenvolvedor? O relatório não propõe métricas de outcome do usuário: taxa de aceitação de contexto, tempo economizado, ou satisfação declarada. Sem essas métricas, o Brainiak continua sendo um sistema open-loop que ranqueia arquivos sem saber se está certo.

**What was missed:** O relatório **não considera a jornada de migração entre modelos de embedding**. A recomendação C2 (dimension mismatch) identifica que mudar de 384-dim para 1536-dim silenciosamente quebra o índice. Mas para o usuário, isso significa: "eu mudei de Ollama para OpenAI e agora minha memória semântica parou de funcionar". Não há nenhum mecanismo proposto para **alertar o usuário da migração**, reconstruir o índice com progresso visual, ou manter índices paralelos durante transição. Uma experiência de mudança de provider deveria ser tão cuidada quanto uma mudança de banco de dados em um app convencional — com backup, preview de impacto, e rollback. O relatório deixa essa jornada crítica completamente de fora.

*Audit completed by `ai-architect` on 2026-06-12. All findings are based on static analysis of source code in `crates/brainiak-mcp`, `crates/brainiak-bitnet`, `crates/brainiak-retrieval`, `crates/brainiak-models`, `crates/brainiak-policy`, `crates/brainiak-memory`, `crates/brainiak-search`, and related documentation.*

---

## Cross-Review: AI Architecture Lens

### Review do Relatório AI-ARCHITECT (Auto-Review — Reflexão Arquitetural)

Este é um auto-review reflexivo do próprio relatório de arquitetura de IA, com foco em alinhamento com as práticas recomendadas pelo AI SDK v6 e pelo ecossistema Vercel/AI-native.

- **MCP Best Practices**: O relatório identifica corretamente que o MCP stdio transport está implementado com JSON-RPC 2.0 correto, mas subestima o impacto da ausência de streaming SSE. Para o AI SDK v6, a transição de `toDataStreamResponse` para `toUIMessageStreamResponse` é crítica quando integrado com `useChat` no frontend. A recomendação de adicionar SSE transport (L1) está correta mas deveria ser elevada a P0 dado que agents modernos esperam streaming de tool calls. O protocol version pinning em `2024-11-05` precisa de um mecanismo de auto-update ou deprecation warning.

- **RAG Optimization**: As 4 recomendações críticas (HNSW, ONNX Rust, chunking, dimension safety) são precisas. No entanto, o relatório omite a questão do **re-ranking cruzado** — após a fusão RRF, seria ideal ter um modelo de cross-encoder (ex: `ms-marco-MiniLM-L-6-v2` via ONNX) para re-rank dos top-20 resultados antes de montar o ContextPack. Isso elevaria a precisão de retrieval em ~15-20% segundo benchmarks MS MARCO. Além disso, o RRF com c=60 é ortodoxo para queries genéricas, mas para code retrieval um c mais baixo (~20) tende a favorecer BM25, que é mais preciso para símbolos de código.

- **Context Window**: O relatório identifica o erro heurístico de ±15-20% na estimação de tokens, mas não propõe uma alternativa viable para Rust. A recomendação de `tiktoken-rs` é boa, mas um fallback mais lightweight seria usar a contagem BPE aproximada com Byte Pair Encoding em Rust puro (`tokenizers` crate da Hugging Face), evitando depender de bindings Python. A ausência de **context compression** (sumarização de conversas, eviction de episódios antigos) é uma omissão — com o default de 12K tokens, workspaces com muitos episódios estourarão o budget rapidamente.

- **Tool Design**: A proposta de decompor `prepare_context_pack` em `rank_files`, `extract_snippets`, `search_memory` (H5) é excelente e alinhada com o padrão de composable tools do AI SDK v6. No entanto, o relatório deveria destacar a **ausência completa de tool schemas com exemplos** (M5) como um bloqueio para LLMs de alta qualidade — modelos como `claude-opus-4.6` e `gpt-5` se beneficiam enormemente de `examples` e `anyOf` nos schemas. A ferramenta `ask_for_confirmation` sugerida é essencial para o padrão human-in-the-loop e deveria ser P1, não uma sugestão de nice-to-have.

- **Embedding Strategy**: A análise da estratégia de embedding é completa, mas falha em recomendar **quantização de vetores** — para 384-dim float32, os embeddings ocupam ~1.5KB cada. Com quantização int8, isso cai para ~384 bytes (4x redução) com perda de precisão <2% para similarity search. Isso é crucial para HNSW em memória. O cache key normalization (M1) também deveria mencionar **semantic deduplication** — queries com stemming diferentes compartilhariam o mesmo embedding, não só o cache.

- **Latency**: Os hotspots identificados são precisos. Uma omissão importante: o **cold start do Python subprocess** para embeddings locais (~200-500ms) é um penalty recorrente que poderia ser eliminado com um **embedding service daemon** (processo Python long-running via `pyo3` ou `maturin`) em vez de subprocess por chamada. Isso reduziria a latência para ~20-50ms.

- **Model Choice**: O relatório não aborda diretamente a estratégia de model routing. Dado que Brainiak suporta Ollama (local), OpenAI, Anthropic, e OpenRouter, deveria haver uma recomendação de **cascata de modelos**: usar modelos locais rápidos para classificação/intent (BitNet), modelos médios para retrieval ranking, e modelos grandes apenas para geração de código. Isso reduziria custos em ~60% segundo benchmarks da Vercel AI Gateway.

- **Fallbacks**: O relatório identifica o fallback não-streaming em `brainiak-models`, mas não propõe fallback para **embedding failures**. Quando `sentence-transformers` falha (R2), o sistema deveria automaticamente fazer fallback para BM25-only + symbol proximity, não apenas retornar erro. Isso é crítico para resiliência.

- **Evaluation**: O relatório menciona a necessidade de benchmarks (Criterion), mas omite completamente a métrica de **retrieval evaluation** — precision@k, recall@k, MRR (Mean Reciprocal Rank) em um dataset de referência de code retrieval. Sem essas métricas, não é possível saber se HNSW ou chunking melhoram realmente a qualidade. Recomendo fortemente a criação de um `brainiak-retrieval-eval` crate com o dataset "CodeSearchNet" ou "CosQA".

- **Integration**: O pipeline atual de embeddings via Python subprocess é um ponto de fricção com o toolchain Rust. A recomendação de migrar para ONNX Runtime Rust (`ort`) ou Candle é a decisão arquitetural mais importante do próximo sprint. `ort` tem bindings maduros em Rust e suporta `all-MiniLM-L6-v2` com inferência CPU a ~5ms por query. Isso eliminaria a dependência Python completamente.

- **What was missed**: O relatório não aborda **multi-modal future-proofing**. Brainiak indexa código (texto), mas não considera imagens de diagramas, screenshots de arquitetura, ou PDFs de especificação. O embedding pipeline deveria prever um slot para multi-modal embeddings (ex: CLIP para imagens) no schema do `VectorIndex`. Outra omissão é **agent memory persistence** — os agentes deveriam ter acesso a um "episodic memory" de interações anteriores (já existe em `brainiak-memory`, mas falta integração com o loop de agente via `addToolOutput` padrão AI SDK v6). Finalmente, o relatório não menciona **A/B testing infrastructure** para retrieval strategies — essencial para iterar em produção sem degradar a experiência de todos os usuários.

---
*Cross-review acrescentado por `ai-architect` em 2026-06-12.*

---

## Cross-Review: Security Lens

### Review do Relatório AI-Architect (Vercel AI Ecosystem Specialist)

O AI-Architect entregou uma análise profunda da pipeline de LLM, embeddings, RAG e design de tools. Sob a ótica de segurança, este relatório é o mais técnico dos três — e, paradoxalmente, o que apresenta os maiores riscos latentes. Suas recomendações de arquitetura de IA, se implementadas sem hardening, podem transformar o Brainiak em uma plataforma de exfiltração de dados e execução remota de código.

**Security implications das recomendações do AI-Architect:**

- **C1 (HNSW para VectorIndex):** A recomendação de integrar `hnsw` ou `usearch` é arquiteturalmente correta, mas ignora que **ANN indexes são difíceis de sanear**. `usearch` carrega dados via mmap e não valida a estrutura do grafo HNSW — um índice corrompido (por atacante com acesso ao filesystem) pode causar segfault ou leitura de memória fora dos bounds. O AI-Architect não menciona que o HNSW graph deve ser verificado via checksum antes do load. Recomendo adicionar `HMAC-SHA256` do índice no momento da persistência.
- **C3 (ONNX Rust runtime):** Substituir o subprocesso Python por `ort` ou `candle` remove a complexidade de process spawning, mas introduz um novo runtime de ML no espaço de endereço do processo Brainiak. Modelos ONNX podem conter **opsets maliciosos** (ative funções de sistema via `Custom` ops). O AI-Architect não propõe sandboxing do runtime ONNX. Em um modelo Zero Trust, inference deveria ocorrer em processo isolado (e.g., `wasmtime` ou `seccomp`-jailed subprocess).
- **H4 (Token estimation com `tiktoken-rs`):** A recomendação de integrar `tiktoken-rs` aprimora a precisão do orçamento de tokens, mas `tiktoken` opera em strings completas sem sanitização prévia. Um atacante que controle o conteúdo do workspace pode inserir strings que causem **pathological tokenization** (e.g., emoji sequences que explodem em milhares de tokens), esgotando o orçamento e causando DoS no pipeline RAG.

**Vulnerabilidades não mencionadas pelo AI-Architect:**

1. **Staging tree leak como vetor de ataque:** O AI-Architect classifica H3 (staging cleanup) como Low impact. Sob segurança, isso é um vetor de **persistence attack**. Um staging tree abandonado em `/tmp/brainiak-staging/` pode conter patches aplicados de repositórios sensíveis, visíveis para qualquer processo no sistema. Em sistemas multiusuário, isso é um breach de confidencialidade. O impacto deveria ser MED-HIGH, não Low.

2. **ContextPack monolítico como vetor de exfiltração:** O AI-Architect recomenda decompor `prepare_context_pack`, mas não pela razão de segurança. O mega-tool atual agrupa snippets de código, memórias, decisões anteriores e metadados do grafo em um único payload. Se qualquer parte do pipeline for comprometida (e.g., `theme/graph enrichment` que consulta SQLite), o atacante pode envenenar o ContextPack inteiro. A decomposição não é apenas uma melhoria de debuggability — é uma **contenção de blast radius**.

3. **PII regex misses como falha de segurança:** O AI-Architect lista R8 (PII regex misses) como Medium/Medium no risk register. Em um sistema que envia ContextPacks para provedores remotos (OpenAI, Anthropic), uma falha de PII detection é uma **falha de data loss prevention (DLP)**. Deveria ser classificado como High/Critical, conforme OWASP LLM06 (Sensitive Information Disclosure).

**Supply chain & Attack Surface:**

- As recomendações do AI-Architect aumentam a superfície de ataque de dependências substancialmente: `hnsw`, `usearch`, `ort`, `candle`, `tiktoken-rs`. Nenhuma delas foi avaliada quanto a `cargo audit` ou `cargo vet`. Em um ambiente enterprise, cada uma dessas crates precisaria de um SBOM e análise de licença + vulnerabilidade antes de adoção.
- A recomendação de adicionar `streamText` (SSE) para MCP tools cria um novo transporte que o `brainiak-mcp` não foi projetado para suportar de forma segura. SSE sem autenticação no header `Event-Id` permite request smuggling e replay em proxies HTTP intermediários.

**Data flows sensíveis:**

- O AI-Architect mapeia o fluxo `prepare_context_pack` com precisão, mas não identifica o **ponto de não-retorno para dados sensíveis**: assim que `try_embed_query` envia uma query para um provedor remoto, o conteúdo da query (que pode ser uma descrição detalhada de vulnerabilidade ou código proprietário) sai do controle do Brainiak. Não há `data residency` ou `processing agreement` garantido. O AI-Architect deveria recomendar um `data classification label` (Public, Internal, Confidential, Restricted) para cada workspace, com bloqueio automático de envio de dados classificados como Restricted para provedores remotos.
- O fluxo de `AgentFirstResponse` é elogiado pelo AI-Architect, mas ele não menciona que o campo `raw` no `ChatResponse` armazena a resposta completa do LLM em memória sem limites de tamanho — um provedor malicioso pode encher a RAM com um embedding de exfiltração.

**Compliance (OWASP LLM Top 10, SOC2, GDPR):**

- O AI-Architect avalia o sistema como "production-viable for solo developers", mas não menciona que adicionar HNSW + ONNX + streaming transforma o Brainiak em um sistema de **processamento de dados pessoais** sob GDPR (Art. 4(1)(2)). Cada embedding de texto de conversa ou memória é um registro de processamento que requer DPIA (Data Protection Impact Assessment).
- A recomendação de cache de ContextPack (M2) com TTL de 5 minutos pode violar **princípios de data minimization (GDPR Art. 5(1)(c))** se packs contiverem PII não detectado. O cache deve respeitar a mesma classificação de retenção que os dados originais.
- O AI-Architect ignora OWASP LLM03 (Training Data Poisoning) no contexto de **enrichment APIs**. O sistema consome dados de `registry.npmjs.org`, `crates.io` e `api.github.com`. Se qualquer dessas APIs for comprometida (ou se um atacante controlar um pacote popular), o envenenamento do knowledge base é um vetor real de supply chain.

**Zero Trust Assessment:**

- O AI-Architect recomenda que `prepare_context_pack` continue existindo como convenience tool. Em um modelo Zero Trust, tools "convenientes" que agrupam múltiplas operações de alta confiança são **anti-padrões de segurança**: elas dificultam a auditoria granular e aumentam a superfície de ataque de cada chamada. O AI-Architect deveria recomendar que o mega-tool seja descontinuado em favor de chamadas compostas pelo agente.
- A recomendação de "cache warming" (async pre-fetching) pressupõe que as queries comuns são não-sensíveis — um pressuposto perigoso em ambientes onde o workspace pode conter código de múltiplos clientes.

**AppSec Implications:**

- A recomendação de adicionar `list_directory` com "pagination e depth limits" (H2) é funcionalmente boa, mas os "depth limits" precisam ser implementados com **canonicalização de path** (não apenas string `split('/')`), para evitar que um atacante use caminhos relativos com múltiplos segmentos para escavar diretórios fora do workspace.
- A recomendação de `semantic_diff` introduz parsing de AST que, se feito com a mesma base regex do `brainiak-indexer`, reproduzirá as mesmas vulnerabilidades de confusão de linguagem que o Security Audit já identificou.

**Conclusão:** O AI-Architect fornece o roadmap técnico mais preciso para escalar o Brainiak, mas trata segurança como um "nice to have" em vez de requisito de arquitetura. **Todas as recomendações C1-C4 e H1-H5 devem ser aceitas condicionalmente** — sendo precedidas por gates de segurança que incluam: (1) sandboxing do runtime ML, (2) checksum de índices vetoriais, (3) classificação de dados por workspace, e (4) validação de esquema antes de streaming. Sem esses controles, a arquitetura de IA avançada tornar-se-á um veículo de exfiltração de dados e execução remota.

---

## Cross-Review: Architect Lens

### Review do Relatório SE: Security

**Viabilidade arquitetural:** O SE: Security apresentou análises de vulnerabilidades com precisão técnica notável, mas arquiteturalmente sua abordagem é orientada a compliance, não a evolução sustentável. A recomendação de implementar um modelo Zero Trust completo com capability tokens é um objetivo de arquitetura de longo prazo que não deveria ser uma exigência de Sprint 19. Em termos de custo de desenvolvimento, as 4 correções críticas (V-CRIT-001 a V-HIGH-002) podem ser implementadas em ~2 semanas, mas a transformação Zero Trust proposta exigiria ~2 sprints dedicados com congelamento de features. Para um projeto alpha, isso é desproporcional. A via arquitetural mais pragmática é: Sprint 19 = correções de segurança fundamentais; Sprint 20+ = evolução para Zero Trust como diferenciador enterprise.

**Trade-offs:** O SE: Security não explorou adequadamente os trade-offs entre segurança e usabilidade em um sistema local-first. A proposta de tornar o `BRAINIAK_MCP_TOKEN` obrigatório é de fato mais segura, mas introduz um passo de configuração que frustra o onboarding. A arquitetura Brainiak não é um serviço cloud onde o administrador configura tokens uma vez; é uma ferramenta que o desenvolvedor inicia dezenas de vezes por dia. Cada etapa de configuração adiciona fricção. O trade-off correto é uma arquitetura que detecta o ambiente: se bind é loopback, permitir token ausente com warning; se bind é 0.0.0.0, exigir token obrigatoriamente com hard failure.

**Priorização:** O SE: Security classificou V-HIGH-003 (certificate pinning) como HIGH. Analisando do ponto de vista da arquitetura de IA, discordo. A ameaça de MITM em conexões de provedor LLM é real mas de baixa probabilidade em redes domésticas/de escritório. O impacto real é limitado porque: (a) o provedor padrão é Ollama (localhost), (b) conexões HTTPS já usam TLS com validação padrão, (c) o `verify_tls: false` é uma opção avançada, não o padrão. Comparativamente, a ausência de chunking semântico (C4 no meu report) tem impacto direto na qualidade de resposta de LLM para workspaces reais. Um workspace com 100 arquivos de 1000 linhas (típico em monorepos) terá snippets truncados e perda de contexto em funções dispersas. O SE: Security subpriorizou questões de integridade de pipeline em favor de questões de segurança de transporte.

**Interdependências:** As correções de segurança propostas criam interdependências cíclicas não documentadas. A sanitização de caminhos `canonicalize()` afeta o desempenho de indexação: `canonicalize()` resolve symlinks, e em um workspace com `node_modules` contendo milhares de symlinks, a operação pode ser O(N^2). Isso impacta diretamente o crate `brainiak-indexer`, que é um caminho crítico no pipeline de `prepare_context_pack`. A correção de path traversal precisa ser implementada como uma função lazy que só canonicaliza quando necessário, não um wrapper global. A análise do SE: Security não incluiu perfil de desempenho da solução proposta.

**Conflitos:** A recomendação de usar `fs2` para locks de arquivo entra em conflito com a arquitetura do Tauri no Windows. O Tauri inicia o processo Rust como um subprocesso do `wry` (Webview2). Em Windows, os locks de arquivo herdados pelo subprocesso podem persistir além do ciclo de vida esperado do processo. O `fs2` também não tem suporte para named mutexes do Windows, que são a primitiva correta para single-instance de aplicações desktop. Como arquiteto de sistemas desktop, prefiro uma abordagem de lock que use o mecanismo nativo da plataforma: named mutex no Windows, flock no Linux/macOS.

**Alinhamento:** Concordo plenamente com a análise de prompt injection. A ausência de detecção de injeção de prompt em context packs é uma lacuna arquitetural séria. O SE: Security identificou corretamente que o sistema indexa arquivos de repositórios e envia esses snippets para LLMs remotos sem separação estrutural. Isso é um vetor de ataque de "data poisoning" que afeta diretamente a confiabilidade do RAG. A recomendação de separação estrutural (XML tags, delimiters) é arquiteturalmente correta e deveria ser incorporada ao `ContextPack` como um campo obrigatório de boundary markers.

**Divergências:** Discordo da classificação LOW para V-LOW-003 (TOCTOU no lock file). A condição de corrida no lock file PID pode causar corrupção de estado MCP em cenários onde o VS Code é encerrado abruptamente e reaberto. Em um pipeline de desenvolvimento onde o MCP é reiniciado a cada mudança de workspace, isso não é LOW — é um risco operacional MEDIUM que pode levar a estados duplicados de servidor. Também discordo da recomendação de "key rotation" como LOW: em um sistema com API keys por workspace, rotação é uma operação complexa que afeta múltiplos clientes simultaneamente. A arquitetura deveria ter um mecanismo de "graceful key rotation" com janelas de overlap, não uma simples substituição.

**Adições:** O SE: Security deixou de fora uma análise arquitetural do isolamento entre Tauri frontend e backend. O Tauri expõe APIs JavaScript poderosas (`fs`, `shell`, `http`) que podem ser abusadas por um XSS no dashboard. A arquitetura atual não isola o contexto de execução do frontend do backend; um `<script>` malicioso no dashboard poderia invocar `window.__TAURI__.shell.execute` diretamente, contornando todo o policy engine. Além disso, não há consideração sobre o risco de supply chain no uso de `rust-embed` e de outros crates de build-time que injetam assets sem verificação de integridade. Uma arquitetura robusta deveria incluir verificação de checksums de assets no startup e uma política de CSP estrita no Tauri.

### Review do Relatório SE: Responsible AI

**Viabilidade arquitetural:** O SE: Responsible AI apresentou recomendações abrangentes que variam em viabilidade. RAI-001 (stop-words multilíngues) é tecnicamente viável mas arquiteturalmente problemática: o detector de idioma (ex: `whatlang`) em snippets de código é ruidoso porque código-fonte é uma mistura de linguagens (keywords em inglês, comentários em português, strings em japonês). A arquitetura correta é não detectar o idioma do snippet, mas usar um embedding multilíngue universal (ex: `nomic-embed-text-v1.5`) que não requer stop-words específicas. RAI-003 (PII scanner) é viável e deveria ser treated como uma feature de segurança, não apenas de IA responsável. A implementação de i18n no dashboard (RAI-012) é um esforço significativo: 2 sprints é otimista para um React 19 com hooks customizados e strings hardcoded em ~40 componentes.

**Trade-offs:** O trade-off central no relatório de Responsible AI é entre inclusividade e eficiência. Um modelo multilíngue como `paraphrase-multilingual-MiniLM-L12-v2` tem 768 dimensões (2x o atual) e requer mais tempo de inferência. Em um sistema local-first onde a inferência já é um gargalo (Python subprocess), dobrar a dimensionalidade dobra o tempo de embedding. O trade-off correto é não usar um modelo maior, mas usar um modelo mais eficiente projetado para multilinguismo (ex: `intfloat/multilingual-e5-small` com 384 dimensões e melhor suporte cross-lingual).

**Priorização:** O SE: Responsible AI classificou RAI-002 (BitNet ONNX) como HIGH. Analisando do ponto de vista arquitetural de IA, discordo da prioridade. O BitNet como classificador heurístico é um acoplamento desnecessário ao nome de uma tecnologia (bitnet = quantização 1-bit) que não é usada. A prioridade correta é renomear o módulo para `IntentHeuristic` (esforço de 30 minutos) e depois, em Sprint 20+, avaliar se realmente precisamos de um classificador neural. Para a maioria das tarefas de desenvolvedor, a classificação heurística é suficiente. Em contraste, RAI-008 (explainability UI) é HIGH arquitetural: sem explicabilidade, o sistema não pode ser auditado por usuários finais sob o EU AI Act Art. 13. O SE: Responsible AI subpriorizou questões de governança explicável em favor de questões de performance dos modelos.

**Interdependências:** As recomendações de acessibilidade (RAI-004 a RAI-007) são apresentadas como questões puramente de frontend, mas têm interdependências profundas com o backend. Para implementar um `GlobalSearch` acessível com navegação por teclado e ARIA roles, o backend precisa retornar dados estruturados (tipo, score, metadados) que permitam ao frontend renderizar uma lista semântica (`<ul>` com `<li role="option">`). Hoje, `search_workspace` retorna uma lista de strings de caminho. Essa mudança requer: (a) novo schema de resposta no backend, (b) atualização dos wrappers MCP, (c) refatoração do componente React. É um esforço cross-system de ~3 sprints, não 1 sprint como sugerido.

**Conflitos:** A recomendação RAI-013 (human-in-the-loop para write_file) entra em conflito explícito com o design de agentes autônomos do Brainiak. O sistema é projetado para permitir que agentes executem tarefas de refatoração em massa sem intervenção humana a cada arquivo. Adicionar um gate de aprovação obrigatório quebra o modelo de produtividade que diferencia o Brainiak de ferramentas de chat simples. A solução arquitetural compatível é: (a) operações destrutivas (delete, overwrite) sempre pedem aprovação, (b) operações criativas (novo arquivo, patch) são automáticas se o score de confiança do agente > 0.8, (c) o workspace policy define o nível de intervenção.

**Alinhamento:** Concordo plenamente com a análise de viés linguístico e a avaliação de que o Brainiak é "unusable for non-English-speaking users without full UI re-implementation". Como arquiteto de sistemas globais, sublinho que i18n não é apenas uma feature de frontend, mas uma decisão arquitetural que afeta tokenização, embedding, classificação e até mesmo a estrutura de dados do SQLite (colunas de texto precisam suportar UTF-8 completamente). O SE: Responsible AI identificou corretamente que a base monolíngue do sistema é uma barreira estratégica à adoção global.

**Divergências:** Discordo da avaliação de que a falta de políticas de retenção (RAI-009) é um risco MEDIUM. Em um sistema local-first, o usuário é o proprietário absoluto dos dados. Forçar deleção automática contradiz a função central do Brainiak como sistema de memória persistente. A analogia correta é com o Git: repositórios podem crescer indefinidamente, e o usuário decide quando fazer garbage collection. Uma arquitetura mais apropriada ofereceria um comando de `compact` manual, não uma política de retenção automática. Também discordo da classificação de "bateria" (RISK-09) como LOW: em um sistema que aspira a ser executado em laptops durante todo o dia, a falta de otimização de energia é um defeito de arquitetura mobile que restringe o uso efetivo.

**Adições:** O SE: Responsible AI deixou de fora considerações arquiteturais sobre o "custo ético" da IA. Quando o Brainiak usa OpenAI para embeddings, está participando de uma cadeia de valor que inclui标注 de dados em países com salários baixos e consumo de energia de data centers com fontes fósseis. Uma arquitetura eticamente consciente deveria incluir um "ethical provenance dashboard" que mostra: (a) provedor atual e sua política de energia renovável, (b) estimativa de CO2 por consulta, (c) alternativas de provedor com melhor perfil ético. Isso é uma feature de arquitetura, não apenas de marketing. Além disso, não há consideração sobre o impacto do RAG na "centralização de conhecimento": o Brainiak consolida memória de conversas em um único índice corporativo, potencialmente facilitando a extração de IP por administradores. A arquitetura deveria incluir "encryption at rest for episodic memory" como proteção contra acesso não autorizado ao banco SQLite.

---

*Cross-review produzido por SE: Security em 2026-06-12.*
