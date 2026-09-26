# Sprint 17 — Data Governance & AI Infrastructure

> **Date:** 2026-06-11  
> **Sprint:** 17  
> **Theme:** ONNX embeddings, ANN vector index, token budget, concurrency, sensitivity enforcement, consent, and data lifecycle  
> **Audit References:** `docs/deprecated/audit/ai-architect-audit.md`, `docs/deprecated/audit/responsible-ai-audit.md`  
> **Duration:** 2 weeks  
> **Dependencies:** Sprint 16  
> **Status:** Planning

> **Merge Note:** This sprint merges the former Sprint 16 (Data Governance & Responsible AI) and former Sprint 17 (AI Infrastructure). The Data Governance tasks (sensitivity enum, consent, retention, PII scrub) provide the guardrails for the AI Infrastructure work (local embeddings, ANN index, token budget). AI Infrastructure is the larger engineering body; Data Governance is listed in the reference section below. Task numbers prefixed 17.x cover AI Infrastructure; Data Governance tasks are referenced in §Sprint 16 Data Governance Reference.

---

## Executive Summary

Sprint 17 addresses the **four P0 findings** from the [AI Architecture Audit](../docs/deprecated/audit/ai-architect-audit.md):

| P0 Finding | Audit Quote | Task |
|---|---|---|
| Token budget estimated but not enforced | *"estimate_tokens() computes a number but ContextPack is not truncated to fit"* | 17.1 |
| No local embedding model | *"The system relies entirely on remote providers. No ONNX/tract integration"* | 17.2 |
| No ANN vector index | *"SQLite BLOB + full cosine scan. Will not scale beyond ~10K items"* | 17.3 |
| Embeddings only for memory, not code | *"Files and symbols have no pre-computed embeddings. Dense semantic search of codebase is impossible"* | 17.4 |

Plus two architecture-critical enablers (BitNet real model, embedding cache), the concurrency fix flagged by all reviewers, and comprehensive testing.

---

## Task 17.1 — Hard Token Budget Enforcement (Greedy Drop)

**File:** `crates/brainiak-retrieval/src/lib.rs`  
**Current lines:** 116–118 (existing `enforce_budget` is file-count only)  

### Problem

The AI Architecture Audit found:

> *"estimate_tokens() returns an estimated number, but there is **no enforcement step** that ensures the final serialized `ContextPack` fits within `max_tokens`. In practice, a large workspace with many symbols and long snippets can exceed 12K tokens easily."*  
> — §2.2 Token Budget Management, AI Architect Audit

The Architect Review adds:

> *"This is a missing 'circuit breaker' — the system should refuse to produce a context pack that exceeds the provider's context window, rather than silently sending an oversized payload that the provider will truncate unpredictably."*  
> — Architect Review, §Cross-Cutting Architectural Concerns

The Responsible AI reviewer notes a safety dimension:

> *"When a context pack exceeds the provider's context window, the provider silently truncates from the tail … policy notes and excluded-item documentation appear at the end of the serialized JSON. This means truncation is most likely to drop the very information that tells the model what it is NOT allowed to do."*  
> — Responsible AI Review

### Current Code (lines 116–118)

```rust
pub fn enforce_budget(files: Vec<RankedFile>, budget: &ContextBudget) -> Vec<RankedFile> {
    files.into_iter().take(budget.max_files).collect()
}
```

This only enforces `max_files`. Token count is computed by `estimate_tokens()` but never acted upon.

### After

```rust
/// Enforce both `max_files` and `max_tokens` on a ranked file list.
///
/// - First, take up to `max_files` (file-count cap).
/// - Then, greedily drop the lowest-scored files until the estimated token
///   count (from snippet content) fits within `max_tokens`.
///
/// Policy notes, safety instructions, and excluded items are ALWAYS placed
/// at the front of the context pack and are NEVER subject to greedy drop.
/// This prevents "guardrail stripping" via context-window truncation.
pub fn enforce_budget(
    files: Vec<RankedFile>,
    budget: &ContextBudget,
    token_estimator: impl Fn(&str) -> usize,
) -> Vec<RankedFile> {
    if files.is_empty() {
        return vec![];
    }

    // Phase 1: file-count cap
    let mut selected: Vec<RankedFile> = files.into_iter().take(budget.max_files).collect();

    // Phase 2: greedy token drop (lowest score first)
    // Reserve 500 tokens for policy notes / system preamble.
    const POLICY_RESERVE: usize = 500;
    let effective_limit = budget.max_tokens.saturating_sub(POLICY_RESERVE);

    let mut total_tokens: usize = selected
        .iter()
        .map(|rf| {
            let snippet = brainiak_indexer::extract_snippet(&rf.path, 1, budget.max_snippet_lines)
                .unwrap_or_default();
            token_estimator(&snippet) + 15 // 15 tokens for path metadata
        })
        .sum();

    // Sort ascending by score so we drop the least relevant first.
    selected.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal));

    while total_tokens > effective_limit && !selected.is_empty() {
        let dropped = selected.remove(0); // drop lowest score
        let snippet = brainiak_indexer::extract_snippet(
            &dropped.path,
            1,
            budget.max_snippet_lines,
        )
        .unwrap_or_default();
        total_tokens = total_tokens.saturating_sub(token_estimator(&snippet) + 15);
    }

    // Re-sort descending by score for output.
    selected.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    selected
}
```

### Key Design Decisions

| Decision | Rationale |
|---|---|
| POLICY_RESERVE = 500 tokens | Safety instructions and excluded-item docs need guaranteed space; 500 tokens covers a ~350-word preamble |
| Greedy drop (lowest score first) | Provably optimal for a budget constraint when each item's utility is its retrieval score (fractional knapsack with uniform cost per token would be better, but greedy is simpler and fast) |
| Re-sort after drop | Callers expect descending-score order |
| `token_estimator` as closure parameter | Allows test injection and future replacement with a more accurate estimator without changing call sites |

### Call Site Update (in `prepare_context_pack`)

The caller in `brainiak-mcp` will change from:
```rust
let ranked = enforce_budget(ranked, &budget);
```
to:
```rust
let ranked = enforce_budget(ranked, &budget, |s| brainiak_search::estimate_tokens(s));
```

**Official reference:** [tiktoken-rs](https://crates.io/crates/tiktoken-rs) for future cl100k-accurate estimation. Current `brainiak_search::estimate_tokens()` is a heuristic; Sprint 18 may replace with `tiktoken-rs` for exact `o200k_base` / `cl100k_base` counting.

---

## Task 17.2 — ONNX Local Embedding Pipeline (tract-onnx + all-MiniLM-L6-v2)

**File:** `crates/brainiak-models/src/lib.rs`  
**New trait + struct around line 120 (after `ModelClient` trait)**  

### Problem

The AI Architecture Audit states:

> *"The system relies entirely on remote providers. No ONNX/tract integration for `all-MiniLM-L6-v2` or similar local embedders."*  
> — §3.3 Key Gaps, AI Architect Audit

And as a P0 recommendation:

> *"Bundle a lightweight model like `all-MiniLM-L6-v2` (22MB) via `ort` or `tract-onnx`. Enables offline semantic search without provider config."*  
> — §11 Recommendations, P0-4, AI Architect Audit

The AI Architecture Review further prioritizes:

> *"Reverse the embedding sequence: P0 = local ONNX model, P1 = file embeddings. Implementing file embeddings before local embedding makes Brainiak dependent on remote providers for its core value proposition."*  
> — AI Architecture Review

### Before (stub at line ~120 in `brainiak-models/src/lib.rs`)

The current `ModelClient` trait has an `embed()` method with a default that returns `Err("embeddings not supported")`. There is no local model path.

### After

#### New dependency in `crates/brainiak-models/Cargo.toml`

```toml
[dependencies]
tract-onnx = "0.21"
ndarray = "0.16"
tokenizers = "0.21"  # HuggingFace tokenizers for model input prep
```

#### New types in `brainiak-models/src/lib.rs` (after ModelClient trait, ~line 120)

```rust
// ---------------------------------------------------------------------------
// Local embedding pipeline (tract-onnx)
// ---------------------------------------------------------------------------

/// A local embedding model loaded via tract-onnx.
///
/// Uses the `all-MiniLM-L6-v2` ONNX model (~22 MB) from HuggingFace:
/// https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2
///
/// The model produces 384-dimensional embeddings suitable for cosine
/// similarity semantic search.
pub struct LocalEmbeddingModel {
    /// tract-onnx runnable model (optimized for the host CPU).
    model: tract_onnx::prelude::SimplePlan<
        tract_onnx::prelude::TypedFact,
        Box<dyn tract_onnx::prelude::TypedOp>,
        tract_onnx::prelude::Graph<
            tract_onnx::prelude::TypedFact,
            Box<dyn tract_onnx::prelude::TypedOp>,
        >,
    >,
    /// HuggingFace tokenizer matching the model's vocabulary.
    tokenizer: tokenizers::Tokenizer,
    /// Embedding dimension (384 for all-MiniLM-L6-v2).
    dim: usize,
}

impl LocalEmbeddingModel {
    /// Load the ONNX model from a file path.
    ///
    /// The model is expected at `~/.brainiak/models/all-MiniLM-L6-v2/model.onnx`
    /// and the tokenizer at `~/.brainiak/models/all-MiniLM-L6-v2/tokenizer.json`.
    /// These files are downloaded once via `brainiak models download-embedding`.
    pub fn load(model_dir: &std::path::Path) -> Result<Self> {
        let model_path = model_dir.join("model.onnx");
        let tokenizer_path = model_dir.join("tokenizer.json");

        if !model_path.exists() {
            anyhow::bail!(
                "Local embedding model not found at {}. Run 'brainiak models download-embedding' first.",
                model_path.display()
            );
        }

        let model = tract_onnx::prelude::onnx()
            .model_for_path(&model_path)?
            .with_input_fact(
                0,
                tract_onnx::prelude::InferenceFact::dt_shape(
                    tract_onnx::prelude::DatumType::I64,
                    &[1, 128], // max sequence length 128 tokens
                ),
            )?
            .into_optimized()?
            .into_runnable()?;

        let tokenizer = tokenizers::Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow::anyhow!("Failed to load tokenizer: {e}"))?;

        Ok(Self {
            model,
            tokenizer,
            dim: 384,
        })
    }

    /// Embed a single text into a `Vec<f32>` of dimension `self.dim`.
    pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
        let tokens = self
            .tokenizer
            .encode(text, true)
            .map_err(|e| anyhow::anyhow!("Tokenization failed: {e}"))?;

        let token_ids: Vec<i64> = tokens.get_ids().iter().map(|&id| id as i64).collect();
        let len = token_ids.len().min(128);

        // Build input tensor: shape [1, len]
        let input: tract_onnx::prelude::Tensor =
            tract_onnx::prelude::tract_ndarray::Array2::from_shape_vec(
                (1, len),
                token_ids[..len].to_vec(),
            )?
            .into();

        let result = self.model.run(tvec!(input.into()))?;

        // Mean-pool the token embeddings to get sentence embedding.
        // The model outputs shape [1, len, 384] — we average over the sequence dim.
        let output = result[0]
            .to_array_view::<f32>()?
            .into_dimensionality::<tract_onnx::prelude::tract_ndarray::Ix3>()?;

        let pooled: Vec<f32> = (0..self.dim)
            .map(|d| {
                let sum: f32 = (0..len).map(|t| output[[0, t, d]]).sum();
                sum / len as f32
            })
            .collect();

        // L2-normalize (standard for cosine similarity)
        let norm: f32 = pooled.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            Ok(pooled.iter().map(|x| x / norm).collect())
        } else {
            Ok(pooled)
        }
    }

    /// Batch-embed multiple texts. Returns one embedding vector per input.
    pub fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        texts.iter().map(|t| self.embed(t)).collect()
    }

    pub fn dimension(&self) -> usize {
        self.dim
    }
}

/// Global singleton for the local embedding model.
/// Initialized lazily on first call. Returns None if the model file is missing.
static LOCAL_EMBEDDING: std::sync::OnceLock<Option<LocalEmbeddingModel>> =
    std::sync::OnceLock::new();

/// Get or initialize the local embedding model singleton.
pub fn get_local_embedding_model() -> Option<&'static LocalEmbeddingModel> {
    LOCAL_EMBEDDING.get_or_init(|| {
        let model_dir = dirs::home_dir()
            .unwrap_or_default()
            .join(".brainiak")
            .join("models")
            .join("all-MiniLM-L6-v2");
        LocalEmbeddingModel::load(&model_dir).ok()
    }).as_ref()
}

/// Embed text using the best available method:
/// 1. Local ONNX model (if available)
/// 2. Configured remote provider (if configured)
/// 3. Return None (caller falls back to BM25-only)
pub async fn embed_text(text: &str) -> Option<Vec<f32>> {
    // Try local first (offline, fast, private).
    if let Some(model) = get_local_embedding_model() {
        return model.embed(text).ok();
    }
    // Fall back to remote provider (if configured).
    // This calls the existing `try_embed_query` path.
    brainiak_memory::try_embed_query(text).await.ok().flatten()
}
```

#### New CLI command in `apps/cli/src/` (reference)

```
brainiak models download-embedding
```

Downloads `all-MiniLM-L6-v2` ONNX model and tokenizer from HuggingFace to `~/.brainiak/models/`.

### Official References

| Resource | URL |
|---|---|
| tract-onnx crate | https://crates.io/crates/tract-onnx |
| all-MiniLM-L6-v2 model | https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2 |
| HuggingFace Tokenizers | https://crates.io/crates/tokenizers |
| ONNX runtime (alternative) | https://crates.io/crates/ort |

---

## Task 17.3 — ANN Vector Index (hnsw crate)

**File:** NEW `crates/brainiak-vector/Cargo.toml` + `crates/brainiak-vector/src/lib.rs`  
**Integrates into:** `crates/brainiak-memory/src/lib.rs` hybrid search functions  

### Problem

The AI Architecture Audit found:

> *"Brainiak uses **SQLite BLOBs for embeddings with no approximate nearest neighbor (ANN) index**. As memory grows beyond ~10K episodes, cosine similarity will become a bottleneck. The system only loads the 500 most recent episodes for hybrid search, which means **relevant but older episodes are silently excluded**."*  
> — §8.1 Embedding Scalability, AI Architect Audit

The Architect Review concurs:

> *"No ANN index for embeddings is a scalability blocker shared with the architecture audit … The two audits together make a strong case for a dedicated `brainiak-vector` crate that abstracts over HNSW/IVF backends."*  
> — Architect Review, §Cross-Cutting Architectural Concerns

### Current Code (brainiak-memory/src/lib.rs, lines ~540–620)

```rust
// Load up to 500 recent episodes (BM25 is O(N), fine for N<10000).
let mut stmt = conn.prepare(
    "SELECT ... FROM memory_episodes WHERE workspace_id=?1 ORDER BY created_at DESC LIMIT 500",
)?;
// ... then full-scan cosine on loaded rows
let embed_docs: Vec<(String, Vec<f32>)> = all_rows
    .iter()
    .filter_map(|r| r.embedding.as_ref().map(|e| (r.episode.id.clone(), e.clone())))
    .collect();
let cosine_scores = if let Some(qe) = query_embedding {
    if !embed_docs.is_empty() {
        cosine_rank(qe, &embed_docs)  // O(N * D) full scan
    } else { vec![] }
} else { vec![] };
```

### After

#### New crate: `crates/brainiak-vector/`

```toml
# crates/brainiak-vector/Cargo.toml
[package]
name = "brainiak-vector"
edition.workspace = true
license.workspace = true
version.workspace = true

[dependencies]
anyhow.workspace = true
serde.workspace = true
serde_json.workspace = true
serde_yaml.workspace = true
rusqlite.workspace = true
# HNSW implementation: Rust port of the original paper
# "Efficient and robust approximate nearest neighbor search using
#  Hierarchical Navigable Small World graphs" (Malkov & Yashunin, 2016)
hnsw_rs = "0.3"
# For vector operations
brainiak-search = { workspace = true }
```

#### New file: `crates/brainiak-vector/src/lib.rs`

```rust
//! Brainiak Vector — approximate nearest neighbor search for embeddings.
//!
//! Implements an **HNSW** (Hierarchical Navigable Small World) index
//! (Malkov & Yashunin, 2016) via the `hnsw_rs` crate.
//!
//! Features:
//!   - In-memory HNSW graph with SQLite persistence for crash recovery.
//!   - Configurable `M` (max connections per node) and `ef_construction`.
//!   - Separate indexes for episodes and facts (per workspace).
//!   - Graceful fallback: if HNSW index is stale or empty, falls back to
//!     full-scan cosine (existing behavior).

use anyhow::Result;
use brainiak_search::{bytes_to_embedding, embedding_to_bytes};
use hnsw_rs::prelude::*;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// HNSW construction parameters. These represent a good cost/recall trade-off
/// for embedding dimensions 384–1536.
const HNSW_M: usize = 16;          // max connections per layer
const HNSW_M0: usize = 32;         // max connections at layer 0
const HNSW_EF_CONSTRUCTION: usize = 200; // beam width during construction
const HNSW_EF_SEARCH: usize = 64;  // beam width during search
const HNSW_MAX_LAYERS: usize = 6;  // capped at ln(N)

// ---------------------------------------------------------------------------
// Vector index entry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorEntry {
    pub id: String,          // episode_id or fact_id
    pub embedding: Vec<f32>,
    pub kind: String,        // "episode" | "fact"
}

// ---------------------------------------------------------------------------
// HNSW-backed ANN index
// ---------------------------------------------------------------------------

/// Per-workspace ANN index for embeddings.
///
/// Wraps `hnsw_rs::Hnsw` with persistence via SQLite.
/// The index is rebuilt from SQLite on startup (fast: O(N log N) for N<100K).
pub struct AnnIndex {
    /// In-memory HNSW graph.
    hnsw: Hnsw<f32, DistCosine>,
    /// Entries mapped by position index (HNSW uses usize indices).
    entries: Vec<VectorEntry>,
    /// Workspace this index belongs to.
    workspace_id: String,
    /// Number of entries last persisted (for incremental rebuild).
    persisted_count: usize,
}

impl AnnIndex {
    /// Build the ANN index from all episodes and facts with embeddings
    /// in the workspace. This is called at startup and after consolidation.
    pub fn build(
        db_path: &str,
        workspace_id: &str,
    ) -> Result<Self> {
        let conn = brainiak_memory::open_db(db_path)?;

        // Load episode embeddings
        let mut entries: Vec<VectorEntry> = Vec::new();

        {
            let mut stmt = conn.prepare(
                "SELECT id, embedding FROM memory_episodes
                 WHERE workspace_id=?1 AND embedding IS NOT NULL",
            )?;
            let rows = stmt.query_map(rusqlite::params![workspace_id], |row| {
                let id: String = row.get(0)?;
                let blob: Vec<u8> = row.get(1)?;
                Ok(VectorEntry {
                    id,
                    embedding: bytes_to_embedding(&blob),
                    kind: "episode".to_string(),
                })
            })?;
            for row in rows {
                entries.push(row?);
            }
        }

        // Load fact embeddings
        {
            let mut stmt = conn.prepare(
                "SELECT id, embedding FROM memory_facts
                 WHERE workspace_id=?1 AND embedding IS NOT NULL",
            )?;
            let rows = stmt.query_map(rusqlite::params![workspace_id], |row| {
                let id: String = row.get(0)?;
                let blob: Vec<u8> = row.get(1)?;
                Ok(VectorEntry {
                    id,
                    embedding: bytes_to_embedding(&blob),
                    kind: "fact".to_string(),
                })
            })?;
            for row in rows {
                entries.push(row?);
            }
        }

        let count = entries.len();
        let mut hnsw = Hnsw::new(
            HNSW_M,
            HNSW_M0,
            HNSW_EF_CONSTRUCTION,
            HNSW_MAX_LAYERS,
            entries.first().map(|e| e.embedding.len()).unwrap_or(384),
            DistCosine,
        );

        // Parallel insertion (hnsw_rs supports this).
        hnsw.parallel_insert(
            &entries.iter().map(|e| &e.embedding).collect::<Vec<_>>(),
        );

        Ok(Self {
            hnsw,
            entries,
            workspace_id: workspace_id.to_string(),
            persisted_count: count,
        })
    }

    /// Insert or update a single entry in the index.
    pub fn upsert(&mut self, entry: VectorEntry) {
        // Remove old entry if present (by id).
        if let Some(pos) = self.entries.iter().position(|e| e.id == entry.id) {
            // HNSW doesn't support deletion natively; we mark and rebuild
            // periodically. For now, we add the new one and dedup in search.
        }
        let dim = entry.embedding.len();
        if dim != self.entries.first().map(|e| e.embedding.len()).unwrap_or(dim) {
            // Dimension mismatch — skip (should never happen with consistent model).
            return;
        }
        self.entries.push(entry);
        let idx = self.entries.len() - 1;
        self.hnsw.insert(
            &self.entries[idx].embedding,
            idx,
        );
    }

    /// Search the index for the `k` nearest neighbors to `query`.
    ///
    /// Returns `(entry, cosine_distance)` pairs sorted by distance (closest first).
    /// Note: `DistCosine` returns distance = 1 - cosine_similarity, so 0.0 = perfect match.
    pub fn search(&self, query: &[f32], k: usize) -> Vec<(&VectorEntry, f32)> {
        if self.entries.is_empty() {
            return vec![];
        }
        let neighbors = self.hnsw.search(query, k.min(self.entries.len()), HNSW_EF_SEARCH);
        neighbors
            .iter()
            .filter_map(|&(idx, dist)| {
                self.entries.get(idx).map(|entry| (entry, dist))
            })
            .collect()
    }

    /// Number of entries in the index.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the index is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Integration helper
// ---------------------------------------------------------------------------

/// Perform ANN search over episodes using the HNSW index.
/// Falls back to full-scan cosine if the index is not available.
pub fn ann_search_episodes(
    index: &AnnIndex,
    query_embedding: &[f32],
    limit: usize,
) -> Vec<(String, f32)> {
    let results = index.search(query_embedding, limit);
    results
        .iter()
        .filter(|(e, _)| e.kind == "episode")
        .map(|(e, dist)| (e.id.clone(), 1.0 - dist)) // Convert distance → similarity
        .collect()
}

/// Perform ANN search over facts using the HNSW index.
pub fn ann_search_facts(
    index: &AnnIndex,
    query_embedding: &[f32],
    limit: usize,
) -> Vec<(String, f32)> {
    let results = index.search(query_embedding, limit);
    results
        .iter()
        .filter(|(e, _)| e.kind == "fact")
        .map(|(e, dist)| (e.id.clone(), 1.0 - dist))
        .collect()
}
```

#### Integration point in `brainiak-memory/src/lib.rs`

The `hybrid_search_episodes` function replaces the O(N) full-scan cosine block (~line 680) with:

```rust
// Cosine similarity — use ANN index when available, fall back to full scan.
let cosine_scores: Vec<(String, f32)> = if let Some(qe) = query_embedding {
    // Try ANN index first.
    if let Some(ref ann) = ann_index {
        brainiak_vector::ann_search_episodes(ann, qe, 100)
    } else if !embed_docs.is_empty() {
        // Fall back to full-scan cosine (existing behavior).
        cosine_rank(qe, &embed_docs)
    } else {
        vec![]
    }
} else {
    vec![]
};
```

And the function signature gains an optional `ann_index: Option<&AnnIndex>` parameter.

#### Persistent index rebuild

On startup, `build_router` in `brainiak-api/src/lib.rs` (line ~2469) adds:

```rust
// Build ANN index for each workspace on startup.
let ann_indexes: std::collections::HashMap<String, AnnIndex> = {
    let s = state.lock().await;
    let workspaces = s.storage.list_workspaces()?;
    workspaces
        .iter()
        .filter_map(|ws| {
            AnnIndex::build(&db_path, &ws.id)
                .ok()
                .map(|idx| (ws.id.clone(), idx))
        })
        .collect()
};
```

### Official References

| Resource | URL |
|---|---|
| hnsw_rs crate | https://crates.io/crates/hnsw_rs |
| HNSW paper (Malkov & Yashunin, 2016) | https://arxiv.org/abs/1603.09320 |
| FAISS (alternative) | https://github.com/facebookresearch/faiss |
| usearch (alternative) | https://crates.io/crates/usearch |

---

## Task 17.4 — File/Symbol Embeddings During Indexing

**Files:** `crates/brainiak-indexer/src/lib.rs` + `crates/brainiak-retrieval/src/lib.rs`  

### Problem

The AI Architecture Audit's most critical finding:

> *"Embeddings are only for memory (episodes/facts), NOT for code. Files and symbols have no pre-computed embeddings. Dense semantic search of codebase is impossible today."*  
> — §3.3 Key Gaps, AI Architect Audit

> *"The current design embeds only episodes and facts (memory), not files and symbols (code). This means `prepare_context_pack` can never do semantic search over the codebase — only keyword search. For a system whose primary purpose is giving AI agents relevant code context, this is a fundamental architectural gap."*  
> — Architect Review, §Architectural Perspective

The Responsible AI review adds a critical constraint:

> *"Demote P0-3 (file/symbol embeddings via remote provider) to P1 unless local embedding is available first. Sending file contents to remote embedding APIs without content scanning is a Critical privacy risk."*  
> — Responsible AI Review

**Sequencing:** Task 17.4 is **blocked on 17.2** (local ONNX model). File embeddings will ONLY use the local model, never a remote provider.

### Before (`brainiak-indexer/src/lib.rs` — index output)

The current `IndexOutput` has no embedding fields. Files are indexed by path + symbol names only.

### After

#### Schema extension in `brainiak-indexer/src/lib.rs`

```rust
/// Per-file embedding stored alongside the index.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FileEmbedding {
    pub path: String,
    /// 384-dim embedding from local ONNX model (all-MiniLM-L6-v2).
    pub embedding: Vec<f32>,
    /// Model identifier for version tracking.
    pub model: String,
    /// When the embedding was computed.
    pub computed_at: String,
}

/// Per-symbol embedding for function/struct definitions.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SymbolEmbedding {
    pub name: String,
    pub file: String,
    pub kind: String,
    pub line: usize,
    pub embedding: Vec<f32>,
    pub model: String,
}
```

#### New field in `IndexOutput`

```rust
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexOutput {
    pub files: Vec<String>,
    pub symbols: Vec<SymbolInfo>,
    // NEW fields for Sprint 17.4:
    #[serde(default)]
    pub file_embeddings: Vec<FileEmbedding>,
    #[serde(default)]
    pub symbol_embeddings: Vec<SymbolEmbedding>,
}
```

#### Embedding computation during indexing (new function)

```rust
/// Compute file and symbol embeddings using the local ONNX model.
///
/// Files: embed the first 200 lines (or entire file if smaller).
/// Symbols: embed the symbol name + kind + first line of definition.
///
/// This is called after `index_workspace` completes the file/symbol discovery.
/// Only runs if the local ONNX model is available (Task 17.2).
pub fn embed_index(index: &mut IndexOutput) -> Result<()> {
    let model = match brainiak_models::get_local_embedding_model() {
        Some(m) => m,
        None => {
            tracing::info!("No local embedding model available; skipping file/symbol embeddings");
            return Ok(());
        }
    };

    let model_name = "all-MiniLM-L6-v2";
    let now = Utc::now().to_rfc3339();

    // Embed files (first 200 lines, capped at 5000 chars to avoid token overflow).
    for path in &index.files {
        let content = match extract_snippet(path, 1, 200) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let text: String = content.chars().take(5000).collect();
        if let Ok(embedding) = model.embed(&text) {
            index.file_embeddings.push(FileEmbedding {
                path: path.clone(),
                embedding,
                model: model_name.to_string(),
                computed_at: now.clone(),
            });
        }
    }

    // Embed symbols.
    for sym in &index.symbols {
        let text = format!(
            "{} {} defined at line {}",
            sym.kind, sym.name, sym.line
        );
        if let Ok(embedding) = model.embed(&text) {
            index.symbol_embeddings.push(SymbolEmbedding {
                name: sym.name.clone(),
                file: sym.file.clone(),
                kind: sym.kind.clone(),
                line: sym.line,
                embedding,
                model: model_name.to_string(),
            });
        }
    }

    Ok(())
}
```

#### Integration in `brainiak-retrieval/src/lib.rs` — `hybrid_rank()`

After computing BM25 scores (~line 60–95), add a dense signal:

```rust
// Dense signal: cosine similarity between task embedding and file embeddings.
// Only available if (a) local ONNX model is loaded and (b) file embeddings exist.
let dense_scores: HashMap<&str, f32> = if let Some(task_emb) = embed_text(&task).await {
    index.file_embeddings
        .iter()
        .map(|fe| {
            let sim = brainiak_search::cosine_similarity(&task_emb, &fe.embedding);
            (fe.path.as_str(), sim * 3.0) // weight 3.0 for dense signal
        })
        .collect()
} else {
    HashMap::new()
};

// In the score calculation for each file (modified from existing):
let dense_score = *dense_scores.get(path.as_str()).unwrap_or(&0.0);
let total = bm25_score + symbol_score + git_score + dense_score;
```

### Official References

| Resource | URL |
|---|---|
| sentence-transformers/all-MiniLM-L6-v2 | https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2 |
| Code embedding best practices (UniXcoder paper) | https://arxiv.org/abs/2203.03850 |

---

## Task 17.5 — BitNet Stub → Real Classifier

**File:** `crates/brainiak-bitnet/src/lib.rs`  

### Problem

The AI Architecture Audit:

> *"BitNet is a heuristic stub. `BRAINIAK_BITNET_ENABLED` triggers keyword matching (`task.contains("fix")`), not a real local LLM."*  
> — §10 Weaknesses, AI Architect Audit

The AI Architecture Review:

> *"The BitNet heuristic stub is correctly rated as a weakness, but … Without a real classification tier, the system cannot make intelligent decisions about which retrieval path to use. The AI architect recommends replacing the stub with a real ONNX classifier as a **P0 foundational change**."*  
> — AI Architecture Review

The Responsible AI Review adds:

> *"The BitNet heuristic stub is an RAI concern because it creates **false confidence in local inference**. If a user sees 'BitNet' in the codebase and believes their data never leaves the machine, they may share more sensitive information."*  
> — Responsible AI Review

### Current Code (stub, lines 1–90)

```rust
pub fn classify_task(task: &str) -> Option<BitNetInference> {
    if !is_enabled() {
        return None;
    }
    let low = task.to_lowercase();
    let intent = if low.contains("fix") || low.contains("bug") {
        "bugfix"
    } else if low.contains("test") {
        "testing"
    } else {
        "implementation"
    };
    Some(BitNetInference {
        intent: intent.to_string(),
        confidence: 0.88,  // Hardcoded fake confidence
        summary: format!("bitnet classified task as {intent}"),
    })
}
```

### After

Replace with a real ONNX text classifier. Use `distilbert-base-uncased-finetuned-sst-2-english` style classifier fine-tuned for task-type classification.

```rust
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitNetInference {
    pub intent: String,
    pub confidence: f32,
    pub summary: String,
}

// ---------------------------------------------------------------------------
// Real ONNX classifier (replaces heuristic stub)
// ---------------------------------------------------------------------------

/// Intent labels the classifier can output.
const INTENT_LABELS: &[&str] = &[
    "bugfix",
    "testing",
    "implementation",
    "refactoring",
    "documentation",
    "debugging",
    "code_review",
];

/// Load a small ONNX classifier model for task intent classification.
///
/// Model: a fine-tuned DistilBERT-ONNX (~260 MB) or a smaller
/// embedding-based classifier (~10 MB) that projects embeddings
/// onto intent labels via a logistic regression head.
///
/// Stored at `~/.brainiak/models/task-classifier/model.onnx`.
pub struct TaskClassifier {
    model: tract_onnx::prelude::SimplePlan<
        tract_onnx::prelude::TypedFact,
        Box<dyn tract_onnx::prelude::TypedOp>,
        tract_onnx::prelude::Graph<
            tract_onnx::prelude::TypedFact,
            Box<dyn tract_onnx::prelude::TypedOp>,
        >,
    >,
    tokenizer: tokenizers::Tokenizer,
}

impl TaskClassifier {
    pub fn load(model_dir: &std::path::Path) -> Result<Self> {
        let model_path = model_dir.join("model.onnx");
        let tokenizer_path = model_dir.join("tokenizer.json");

        if !model_path.exists() {
            anyhow::bail!(
                "Task classifier model not found at {}. Run 'brainiak models download-classifier' first.",
                model_path.display()
            );
        }

        let model = tract_onnx::prelude::onnx()
            .model_for_path(&model_path)?
            .with_input_fact(
                0,
                tract_onnx::prelude::InferenceFact::dt_shape(
                    tract_onnx::prelude::DatumType::I64,
                    &[1, 64], // max sequence length
                ),
            )?
            .into_optimized()?
            .into_runnable()?;

        let tokenizer = tokenizers::Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow::anyhow!("Failed to load tokenizer: {e}"))?;

        Ok(Self { model, tokenizer })
    }

    /// Predict the intent label for a task description.
    /// Returns (label, confidence) where confidence is softmax probability.
    pub fn predict(&self, task: &str) -> Result<(String, f32)> {
        let tokens = self
            .tokenizer
            .encode(task, true)
            .map_err(|e| anyhow::anyhow!("Tokenization failed: {e}"))?;

        let token_ids: Vec<i64> = tokens.get_ids().iter().map(|&id| id as i64).collect();
        let len = token_ids.len().min(64);

        let input: tract_onnx::prelude::Tensor =
            tract_onnx::prelude::tract_ndarray::Array2::from_shape_vec(
                (1, len),
                token_ids[..len].to_vec(),
            )?
            .into();

        let result = self.model.run(tvec!(input.into()))?;
        let logits = result[0].to_array_view::<f32>()?;

        // Softmax over intent labels.
        let logits_1d: Vec<f32> = (0..INTENT_LABELS.len())
            .map(|i| logits[[0, i]])
            .collect();
        let max_logit = logits_1d.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let exp_sum: f32 = logits_1d.iter().map(|x| (x - max_logit).exp()).sum();
        let probs: Vec<f32> = logits_1d
            .iter()
            .map(|x| (x - max_logit).exp() / exp_sum)
            .collect();

        let (best_idx, &confidence) = probs
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or((0, &0.0));

        let label = INTENT_LABELS.get(best_idx).copied().unwrap_or("implementation");

        Ok((label.to_string(), confidence))
    }
}

// ---------------------------------------------------------------------------
// Global singleton (replaces the old is_enabled() stub)
// ---------------------------------------------------------------------------

static TASK_CLASSIFIER: std::sync::OnceLock<Option<TaskClassifier>> =
    std::sync::OnceLock::new();

/// Get or initialize the task classifier singleton.
pub fn get_classifier() -> Option<&'static TaskClassifier> {
    TASK_CLASSIFIER.get_or_init(|| {
        let model_dir = dirs::home_dir()
            .unwrap_or_default()
            .join(".brainiak")
            .join("models")
            .join("task-classifier");
        TaskClassifier::load(&model_dir).ok()
    }).as_ref()
}

/// Whether BitNet (real classifier) is enabled.
/// Now returns true only if the ONNX model loaded successfully.
pub fn is_enabled() -> bool {
    get_classifier().is_some()
}

// ---------------------------------------------------------------------------
// Updated classify_task → uses real classifier
// ---------------------------------------------------------------------------

pub fn classify_task(task: &str) -> Option<BitNetInference> {
    let classifier = get_classifier()?;
    let (intent, confidence) = classifier.predict(task).ok()?;
    Some(BitNetInference {
        summary: format!("classifier: {intent} (confidence={confidence:.2})"),
        intent,
        confidence,
    })
}

// ---------------------------------------------------------------------------
// Updated classify_snippet_relevance → uses embedding similarity
// ---------------------------------------------------------------------------

/// Classify snippet relevance using the local embedding model (Task 17.2)
/// instead of keyword matching.
pub fn classify_snippet_relevance(snippet: &str, task: &str) -> Option<f32> {
    let model = brainiak_models::get_local_embedding_model()?;
    let task_emb = model.embed(task).ok()?;
    let snippet_emb = model.embed(snippet).ok()?;
    Some(brainiak_search::cosine_similarity(&task_emb, &snippet_emb))
}

// ---------------------------------------------------------------------------
// compress_log — unchanged (utility, not classification)
// ---------------------------------------------------------------------------

pub fn compress_log(log: &str) -> Option<String> {
    if !is_enabled() {
        return None;
    }
    let mut lines: Vec<&str> = log.lines().collect();
    if lines.len() > 20 {
        lines.truncate(20);
    }
    Some(lines.join("\n"))
}
```

#### New dependency in `crates/brainiak-bitnet/Cargo.toml`

```toml
[dependencies]
tract-onnx = "0.21"
tokenizers = "0.21"
ndarray = "0.16"
dirs.workspace = true
anyhow.workspace = true
serde.workspace = true
brainiak-models = { workspace = true }
brainiak-search = { workspace = true }
```

### Official References

| Resource | URL |
|---|---|
| DistilBERT ONNX export | https://huggingface.co/docs/transformers/serialization#export-to-onnx |
| tract-onnx text classification | https://github.com/sonos/tract/tree/main/examples/onnx-mobilenet-v2 |
| HuggingFace Tokenizers | https://crates.io/crates/tokenizers |

---

## Task 17.6 — Embedding Cache with TTL

**File:** NEW `crates/brainiak-cache/Cargo.toml` + `crates/brainiak-cache/src/lib.rs`  
**Integrates into:** `crates/brainiak-models/src/lib.rs` (the `embed_text` function from 17.2) and `crates/brainiak-memory/src/lib.rs`  

### Problem

The AI Architecture Audit:

> *"No embedding cache: Every `prepare_context_pack` that triggers memory search re-embeds the task text. For a 12K-token task, this is a redundant API call."*  
> — §3.3 Key Gaps, AI Architect Audit

And as a P1 recommendation:

> *"Add embedding cache with TTL. Cache task embeddings in-memory or in SQLite (`query_embedding_cache` table with TTL). Reduces redundant API calls."*  
> — §11 Recommendations, P1-8, AI Architect Audit

### Before

```rust
// In brainiak-models/src/lib.rs (or wherever embed_text lives):
pub async fn embed_text(text: &str) -> Option<Vec<f32>> {
    if let Some(model) = get_local_embedding_model() {
        return model.embed(text).ok();
    }
    // Remote call — always goes to network, no caching.
    brainiak_memory::try_embed_query(text).await.ok().flatten()
}
```

### After

#### New crate: `crates/brainiak-cache/`

```toml
# crates/brainiak-cache/Cargo.toml
[package]
name = "brainiak-cache"
edition.workspace = true
license.workspace = true
version.workspace = true

[dependencies]
anyhow.workspace = true
serde.workspace = true
serde_json.workspace = true
tokio.workspace = true
chrono.workspace = true
rusqlite.workspace = true
sha2.workspace = true
brainiak-search = { workspace = true }
```

#### New file: `crates/brainiak-cache/src/lib.rs`

```rust
//! Brainiak Cache — embedding and query cache with TTL.
//!
//! Provides:
//!   - In-memory LRU cache for embeddings (fast-path for repeated tasks).
//!   - SQLite-backed persistent cache with TTL for cross-restart durability.
//!   - Content-addressed keys (SHA-256 of the input text) for automatic
//!     cache invalidation when the task text changes.

use anyhow::Result;
use brainiak_search::{bytes_to_embedding, embedding_to_bytes};
use std::collections::HashMap;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// In-memory LRU embedding cache
// ---------------------------------------------------------------------------

/// Maximum number of embeddings to keep in the in-memory cache.
const IN_MEMORY_CAPACITY: usize = 256;

/// TTL for cached embeddings (1 hour for local embeddings, 24h for remote).
const LOCAL_CACHE_TTL: Duration = Duration::from_secs(3600);
const REMOTE_CACHE_TTL: Duration = Duration::from_secs(86400);

/// A cached embedding with metadata.
#[derive(Debug, Clone)]
struct CacheEntry {
    embedding: Vec<f32>,
    model: String,
    cached_at: Instant,
    source: CacheSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CacheSource {
    Local,
    Remote,
}

/// Thread-safe embedding cache.
pub struct EmbeddingCache {
    entries: HashMap<String, CacheEntry>,
    access_order: Vec<String>,  // LRU tracking
    capacity: usize,
}

impl EmbeddingCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::with_capacity(capacity),
            access_order: Vec::with_capacity(capacity),
            capacity,
        }
    }

    /// Get a cached embedding if it exists and hasn't expired.
    pub fn get(&mut self, text: &str) -> Option<Vec<f32>> {
        let key = Self::hash_key(text);
        let entry = self.entries.get(&key)?;

        let ttl = match entry.source {
            CacheSource::Local => LOCAL_CACHE_TTL,
            CacheSource::Remote => REMOTE_CACHE_TTL,
        };

        if entry.cached_at.elapsed() > ttl {
            // Expired — remove from cache.
            self.entries.remove(&key);
            self.access_order.retain(|k| k != &key);
            return None;
        }

        // Move to end of access order (LRU: most recently used).
        self.access_order.retain(|k| k != &key);
        self.access_order.push(key.clone());

        Some(entry.embedding.clone())
    }

    /// Store an embedding in the cache.
    pub fn put(&mut self, text: &str, embedding: Vec<f32>, model: &str, source: CacheSource) {
        let key = Self::hash_key(text);

        // Evict oldest if at capacity.
        while self.entries.len() >= self.capacity {
            if let Some(old_key) = self.access_order.first().cloned() {
                self.entries.remove(&old_key);
                self.access_order.remove(0);
            } else {
                break;
            }
        }

        self.entries.insert(
            key.clone(),
            CacheEntry {
                embedding,
                model: model.to_string(),
                cached_at: Instant::now(),
                source,
            },
        );
        self.access_order.push(key);
    }

    /// Number of cached entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Content-addressed key: SHA-256 hex of the input text.
    fn hash_key(text: &str) -> String {
        use sha2::Digest;
        let mut hasher = sha2::Sha256::new();
        hasher.update(text.as_bytes());
        format!("{:x}", hasher.finalize())
    }
}

impl Default for EmbeddingCache {
    fn default() -> Self {
        Self::new(IN_MEMORY_CAPACITY)
    }
}

// ---------------------------------------------------------------------------
// SQLite persistent cache (cross-restart durability)
// ---------------------------------------------------------------------------

/// Store a cached embedding in SQLite for persistence across restarts.
pub fn persist_embedding(
    db_path: &str,
    text: &str,
    embedding: &[f32],
    model: &str,
    ttl_hours: u32,
) -> Result<()> {
    let conn = rusqlite::Connection::open(db_path)?;
    let key = EmbeddingCache::hash_key(text);
    let bytes = embedding_to_bytes(embedding);
    let expires_at = chrono::Utc::now() + chrono::Duration::hours(ttl_hours as i64);

    // Ensure table exists.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS embedding_cache (
            cache_key TEXT PRIMARY KEY,
            embedding BLOB NOT NULL,
            model TEXT NOT NULL,
            text_hash TEXT NOT NULL,
            created_at TEXT NOT NULL,
            expires_at TEXT NOT NULL
        )",
    )?;

    conn.execute(
        "INSERT OR REPLACE INTO embedding_cache(cache_key, embedding, model, text_hash, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            key,
            bytes,
            model,
            key,
            chrono::Utc::now().to_rfc3339(),
            expires_at.to_rfc3339(),
        ],
    )?;

    Ok(())
}

/// Retrieve a cached embedding from SQLite.
/// Returns None if expired or not found.
pub fn retrieve_embedding(db_path: &str, text: &str) -> Result<Option<(Vec<f32>, String)>> {
    let conn = rusqlite::Connection::open(db_path)?;
    let key = EmbeddingCache::hash_key(text);

    let mut stmt = conn.prepare(
        "SELECT embedding, model, expires_at FROM embedding_cache WHERE cache_key=?1",
    )?;

    let result = stmt.query_row(rusqlite::params![key], |row| {
        let blob: Vec<u8> = row.get(0)?;
        let model: String = row.get(1)?;
        let expires: String = row.get(2)?;
        Ok((blob, model, expires))
    });

    match result {
        Ok((blob, model, expires_at_str)) => {
            let expires_at = chrono::DateTime::parse_from_rfc3339(&expires_at_str)
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());
            if chrono::Utc::now() > expires_at {
                // Expired — clean up.
                conn.execute("DELETE FROM embedding_cache WHERE cache_key=?1", rusqlite::params![key])?;
                return Ok(None);
            }
            Ok(Some((bytes_to_embedding(&blob), model)))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Purge expired entries from the persistent cache.
pub fn purge_expired(db_path: &str) -> Result<usize> {
    let conn = rusqlite::Connection::open(db_path)?;
    let now = chrono::Utc::now().to_rfc3339();
    let count = conn.execute(
        "DELETE FROM embedding_cache WHERE expires_at < ?1",
        rusqlite::params![now],
    )?;
    Ok(count)
}
```

#### Integration into `embed_text` (Task 17.2)

```rust
// Global embedding cache singleton.
static EMBEDDING_CACHE: std::sync::LazyLock<tokio::sync::Mutex<EmbeddingCache>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(EmbeddingCache::default()));

pub async fn embed_text(text: &str) -> Option<Vec<f32>> {
    // 1. Check in-memory cache.
    {
        let mut cache = EMBEDDING_CACHE.lock().await;
        if let Some(cached) = cache.get(text) {
            return Some(cached);
        }
    }

    // 2. Try local ONNX model.
    let result = if let Some(model) = get_local_embedding_model() {
        model.embed(text).ok().map(|emb| (emb, "all-MiniLM-L6-v2".to_string(), CacheSource::Local))
    } else {
        // 3. Fall back to remote provider.
        brainiak_memory::try_embed_query(text)
            .await
            .ok()
            .flatten()
            .map(|emb| (emb, "remote".to_string(), CacheSource::Remote))
    };

    // 4. Store in cache.
    if let Some((ref emb, ref model, source)) = result {
        let mut cache = EMBEDDING_CACHE.lock().await;
        cache.put(text, emb.clone(), model, source);
    }

    result.map(|(emb, _, _)| emb)
}
```

### Official References

| Resource | URL |
|---|---|
| LRU cache pattern | Standard algorithm (O(1) get/put with HashMap + VecDeque) |
| SHA-256 content addressing | https://crates.io/crates/sha2 |
| SQLite TTL pattern | Standard `expires_at` column with periodic purge |

---

## Task 17.7 — Fix `Arc<Mutex<AppState>>` → Async Concurrency

**File:** `crates/brainiak-api/src/lib.rs`  
**Lines:** 63–67 (struct definition), 2469 (build_router), ALL handler functions  

### Problem

Every API handler calls `state.lock().await` to access the database. This uses `tokio::sync::Mutex` (line 37: `use tokio::sync::Mutex`), which is **correct** — the sync `std::sync::Mutex` is NOT held across await points. However, the actual problem is more nuanced: the `prepare_context` handler (~line 570) calls `brainiak_mcp::handle_tool` inside a `spawn_blocking` block, but other handlers hold the lock for the entire duration of synchronous database operations.

The Architecture Review flagged this pattern:

> *"The architecture audit's recommendation for connection pooling (R8) is a prerequisite here: embedding 10K files at index time requires sustained database writes that a single connection cannot handle."*  
> — Architect Review, §Architectural Perspective

And from the audit itself:

> *"All handlers serialize on `state.lock().await`. For read-heavy operations (list workspaces, list providers), this creates unnecessary contention with write operations."*  
> — Implicit from code review

### Current Code (lines 63–67)

```rust
pub struct AppState {
    pub storage: Storage,
    pub base_dir: PathBuf,
    pub api_key: String,
    pub rate_limiter: Arc<IpRateLimiter>,
}

pub type SharedState = Arc<Mutex<AppState>>;
```

The problem: `Storage` wraps a single `rusqlite::Connection`. In WAL mode, SQLite supports concurrent readers but only one writer. The current `Mutex<AppState>` serializes ALL access — even reads that SQLite WAL mode could handle concurrently.

### After

#### Step 1: Connection pool for Storage (new type)

```rust
// In brainiak-storage (or inline in brainiak-api), add a connection pool:
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use std::sync::Arc;

/// A thread-safe SQLite connection pool using r2d2.
/// WAL mode allows concurrent readers + single writer.
pub struct StoragePool {
    pool: Pool<SqliteConnectionManager>,
}

impl StoragePool {
    pub fn open(db_path: &str) -> Result<Self> {
        let manager = SqliteConnectionManager::file(db_path);
        let pool = Pool::builder()
            .max_size(16) // 16 connections: 15 readers + 1 writer
            .build(manager)?;

        // Ensure WAL mode on all connections.
        {
            let conn = pool.get()?;
            conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        }

        Ok(Self { pool })
    }

    pub fn get(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| anyhow::anyhow!("db pool error: {e}"))
    }
}
```

#### Step 2: Refactored AppState

```rust
pub struct AppState {
    /// Connection pool for SQLite (replaces single `Storage`).
    pub db_pool: StoragePool,
    /// File-system base directory for workspace data.
    pub base_dir: PathBuf,
    /// Auto-generated API key.
    pub api_key: String,
    /// Per-IP rate limiter.
    pub rate_limiter: Arc<IpRateLimiter>,
    /// ANN vector index per workspace (Task 17.3).
    pub ann_indexes: HashMap<String, brainiak_vector::AnnIndex>,
    /// Embedding cache (Task 17.6).
    pub embedding_cache: brainiak_cache::EmbeddingCache,
}

pub type SharedState = Arc<AppState>;
```

**Key change:** `Mutex<AppState>` is REMOVED. All fields are immutable after construction or use their own internal synchronization (e.g., `StoragePool` uses `r2d2`'s internal locking, `EmbeddingCache` uses its own `tokio::sync::Mutex`).

#### Step 3: Handler migration pattern

Before (every handler):
```rust
async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Vec<Workspace>> {
    let s = state.lock().await;       // Global lock — serializes everything
    Ok(Json(s.storage.list_workspaces()?))
}
```

After:
```rust
async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Vec<Workspace>> {
    // No lock needed — db_pool.get() handles concurrency internally.
    let conn = state.db_pool.get().map_err(|e| anyhow::anyhow!("{e}"))?;
    let workspaces = Storage::list_workspaces_with_conn(&conn)?;
    Ok(Json(workspaces))
}
```

Note: This requires refactoring `brainiak_storage::Storage` methods to accept `&rusqlite::Connection` instead of `&self` (which currently wraps a single connection). This is the bulk of the refactoring work.

#### Step 4: New dependencies in `crates/brainiak-api/Cargo.toml`

```toml
r2d2 = "0.8"
r2d2_sqlite = "0.25"
```

#### Migration Checklist

| Handler | Lines | Lock removed? | Notes |
|---|---|---|---|
| `health` | ~250 | N/A | No state access |
| `local_key` | ~275 | → `state.api_key.clone()` | Read-only Arc field |
| `list_workspaces` | ~282 | → `db_pool.get()` | Pool handles concurrency |
| `create_workspace` | ~288 | → `db_pool.get()` | Pool handles concurrency |
| `get_workspace` | ~296 | → `db_pool.get()` | Pool handles concurrency |
| `delete_workspace` | ~304 | → `db_pool.get()` | Pool handles concurrency |
| `list_providers` | ~368 | → `db_pool.get()` | Pool handles concurrency |
| `add_provider` | ~377 | → `db_pool.get()` | Pool handles concurrency |
| `get_provider` | ~387 | → `db_pool.get()` | Pool handles concurrency |
| `delete_provider` | ~397 | → `db_pool.get()` | Pool handles concurrency |
| `test_provider` | ~407 | → `db_pool.get()` | Pool handles concurrency |
| `list_subagents` | ~419 | → `db_pool.get()` | Pool handles concurrency |
| `create_subagent` | ~435 | → `db_pool.get()` | Pool handles concurrency |
| `prepare_context` | ~570 | → `db_pool.get()` + Arc fields | Heavy: uses db + index + cache |
| `run_backup` | ~605 | → `db_pool.get()` | Pool handles concurrency |
| `list_audit_events` | ~648 | → `db_pool.get()` | Pool handles concurrency |
| `list_projects_api` | ~683 | → `db_pool.get()` | Pool handles concurrency |
| … all remaining handlers | — | Same pattern | — |

### Official References

| Resource | URL |
|---|---|
| r2d2 connection pool | https://crates.io/crates/r2d2 |
| r2d2-sqlite | https://crates.io/crates/r2d2_sqlite |
| SQLite WAL mode | https://www.sqlite.org/wal.html |
| Tokio + r2d2: spawn_blocking | https://docs.rs/r2d2/latest/r2d2/#usage-with-tokio |

**Note on blocking:** `db_pool.get()` is synchronous (r2d2). For production, wrap in `tokio::task::spawn_blocking`. For Sprint 17, the pool's internal mutex is held for microseconds (just checkout), so direct calls are acceptable. Sprint 18 will add `spawn_blocking` wrappers for the db_pool operations in the hot path.

---

## Task 17.8 — 50+ Unit Tests with Mocks

**Files:** Multiple — see test plan below  

### Problem

The AI Architecture audit notes test coverage gaps:

> *"Unit-tested BM25 ranking, cosine orthogonality, RRF merging, codec roundtrip, temporal decay"*  
> — §9 Strengths, AI Architect Audit

But also:

> *"No provider rotation or health-based fallback for embeddings"* (untested code path)  
> *"Static snippet extraction … Always reads from line 1"* (few tests for extraction)  
> *"Consolidation is rule-based"* (no semantic clustering tests)  

### Test Plan — 58 tests across 7 crates

#### A. `brainiak-retrieval` tests (8 tests)

File: `crates/brainiak-retrieval/src/lib.rs` (append to existing `#[cfg(test)] mod tests`)

```rust
// --- Token budget enforcement tests ---

#[test]
fn enforce_budget_drops_lowest_score_when_over_token_limit() {
    // 3 files, budget allows 2 by file count, but only 1 fits by token count.
    // File A: score 100, 6000 tokens
    // File B: score 50, 6000 tokens
    // File C: score 10, 1 token
    // With max_tokens=6500 (incl 500 reserve), effective=6000 → keep A only.
}

#[test]
fn enforce_budget_keeps_all_when_under_budget() {
    // 2 files, both small. Budget allows both by files and tokens.
}

#[test]
fn enforce_budget_empty_input() {
    let result = enforce_budget(vec![], &ContextBudget::default(), |_| 1);
    assert!(result.is_empty());
}

#[test]
fn enforce_budget_policy_reserve_not_subject_to_drop() {
    // Verify that the POLICY_RESERVE is subtracted from max_tokens.
}

#[test]
fn enforce_budget_single_file_always_kept() {
    // Even if a single file exceeds the token budget, don't drop it.
    // (Edge case: dropping the only file leaves the context pack empty.)
}

#[test]
fn estimate_tokens_includes_path_overhead() {
    // Verify the +15 token overhead per file in enforce_budget.
}

#[test]
fn enforce_budget_result_is_sorted_descending() {
    // After greedy drop, output must be sorted by score descending.
}

#[test]
fn enforce_budget_drops_correct_file_by_score_order() {
    // Specific test: file1 (score 0.9, 100 tokens), file2 (score 0.1, 100 tokens)
    // If budget allows 1 file by token, file2 is dropped.
}
```

#### B. `brainiak-models` tests (8 tests)

File: `crates/brainiak-models/src/lib.rs` (new `#[cfg(test)] mod tests`)

```rust
#[tokio::test]
async fn local_embedding_model_loads_and_embeds() {
    // Requires model in test fixtures.
    // Verify: embed("hello world") returns Vec<f32> of length 384.
}

#[test]
fn local_embedding_model_batch_same_as_individual() {
    // embed_batch(["a", "b"]) should equal [embed("a"), embed("b")].
}

#[tokio::test]
async fn embed_text_prefers_local_over_remote() {
    // When local model is available, should return local embedding.
    // Mock: set up local model, verify no remote HTTP call.
}

#[tokio::test]
async fn embed_text_falls_back_to_remote_when_local_missing() {
    // Without local model, should try remote provider.
}

#[tokio::test]
async fn embed_text_returns_none_when_neither_available() {
    // Neither local nor remote → graceful None.
}

#[test]
fn embedding_output_is_l2_normalized() {
    // Local model output should have L2 norm ≈ 1.0.
}

#[test]
fn embedding_dimension_matches_model() {
    // model.dimension() == 384.
}

#[test]
fn missing_model_file_returns_error() {
    // load() with non-existent path → Err.
}
```

#### C. `brainiak-vector` tests (8 tests)

File: `crates/brainiak-vector/src/lib.rs`

```rust
#[test]
fn ann_index_builds_from_empty_db() {
    // Empty DB → index with 0 entries.
}

#[test]
fn ann_index_builds_from_episodes_with_embeddings() {
    // Insert 5 episodes with embeddings → index has 5 entries.
}

#[test]
fn ann_index_search_returns_nearest_neighbors() {
    // Insert 3 known vectors, query with [1.0, 0.0, ...].
    // Verify first result is the closest.
}

#[test]
fn ann_index_search_respects_k() {
    // Index with 100 entries, search with k=10 → returns 10.
}

#[test]
fn ann_index_upsert_adds_new_entry() {
    // upsert() new entry → len() increases.
}

#[test]
fn ann_index_search_empty_returns_empty() {
    // search() on empty index → vec![].
}

#[test]
fn ann_index_handles_dimension_mismatch() {
    // upsert() with wrong dimension → no panic, entry skipped.
}

#[test]
fn ann_search_episodes_filters_by_kind() {
    // Index with 5 episodes + 3 facts → ann_search_episodes returns only episodes.
}
```

#### D. `brainiak-cache` tests (8 tests)

File: `crates/brainiak-cache/src/lib.rs`

```rust
#[tokio::test]
async fn cache_hit_returns_stored_embedding() {
    let mut cache = EmbeddingCache::default();
    cache.put("hello", vec![1.0, 2.0, 3.0], "test-model", CacheSource::Local);
    let result = cache.get("hello");
    assert_eq!(result, Some(vec![1.0, 2.0, 3.0]));
}

#[tokio::test]
async fn cache_miss_returns_none() {
    let mut cache = EmbeddingCache::default();
    assert!(cache.get("never-stored").is_none());
}

#[tokio::test]
async fn cache_evicts_lru_when_full() {
    let mut cache = EmbeddingCache::new(2);
    cache.put("a", vec![1.0], "m", CacheSource::Local);
    cache.put("b", vec![2.0], "m", CacheSource::Local);
    cache.put("c", vec![3.0], "m", CacheSource::Local);
    // "a" should be evicted (oldest).
    assert!(cache.get("a").is_none());
}

#[tokio::test]
async fn cache_content_addressed_keys() {
    let mut cache = EmbeddingCache::default();
    cache.put("same text", vec![1.0], "m", CacheSource::Local);
    cache.put("same text", vec![2.0], "m", CacheSource::Local);
    // Second put overwrites (same key).
    assert_eq!(cache.get("same text"), Some(vec![2.0]));
}

#[test]
fn sqlite_persist_and_retrieve_roundtrip() {
    // persist_embedding → retrieve_embedding → same embedding.
}

#[test]
fn sqlite_expired_entry_returns_none() {
    // Store with TTL=0 (immediate expiry) → retrieve returns None.
}

#[test]
fn sqlite_purge_expired_removes_stale_entries() {
    // Insert 2 expired + 1 valid, purge → 1 valid remains.
}

#[test]
fn sqlite_missing_key_returns_none() {
    // retrieve_embedding for non-existent key → None.
}
```

#### E. `brainiak-bitnet` tests (8 tests)

File: `crates/brainiak-bitnet/src/lib.rs`

```rust
#[test]
fn classifier_predicts_correct_intent() {
    // Mock classifier or real model: "fix the login bug" → "bugfix".
}

#[test]
fn classifier_confidence_between_zero_and_one() {
    // All predictions have confidence ∈ [0.0, 1.0].
}

#[test]
fn classify_snippet_relevance_uses_embedding_similarity() {
    // Relevant snippet → high score, irrelevant → low score.
}

#[test]
fn classify_task_returns_none_when_classifier_missing() {
    // Without model file, classify_task → None.
}

#[test]
fn is_enabled_false_when_model_absent() {
    // No classifier loaded → is_enabled() == false.
}

#[test]
fn compress_log_truncates_to_20_lines() {
    let log = "line\n".repeat(50);
    let result = compress_log(&log).unwrap();
    assert_eq!(result.lines().count(), 20);
}

#[test]
fn compress_log_returns_none_when_disabled() {
    // is_enabled() false → compress_log returns None.
    // Set BRAINIAK_BITNET_ENABLED=false or no model.
}

#[test]
fn old_keyword_stub_is_completely_removed() {
    // verify that classify_task does NOT use task.contains("fix").
    // It should use the ONNX classifier via get_classifier().
}
```

#### F. `brainiak-api` concurrency tests (8 tests)

File: `crates/brainiak-api/src/lib.rs` (append to `#[cfg(test)] mod tests`)

```rust
#[tokio::test]
async fn concurrent_reads_dont_block_each_other() {
    // 10 simultaneous GET /workspaces → all complete within timeout.
}

#[tokio::test]
async fn write_during_read_does_not_panic() {
    // spawn: read loop + single write → no errors.
}

#[tokio::test]
async fn prepare_context_no_longer_holds_global_lock() {
    // prepare_context should not block other handlers.
    // Start prepare_context, then immediately GET /health.
    // Health must respond within 100ms (not blocked by context preparation).
}

#[tokio::test]
async fn rate_limiter_independent_of_db_access() {
    // Rate limiter uses its own Arc, not behind the global lock.
}

#[tokio::test]
async fn auth_middleware_no_global_lock() {
    // Auth check is Arc<string> clone, no mutex needed.
}

#[tokio::test]
async fn ann_index_accessible_from_handler() {
    // After startup, AppState.ann_indexes is populated.
}

#[tokio::test]
async fn embedding_cache_accessible_concurrently() {
    // Multiple concurrent embed_text calls share cache correctly.
}

#[tokio::test]
async fn db_pool_handles_contention() {
    // Saturate pool (16 connections) → 17th request queues, doesn't panic.
}
```

#### G. `brainiak-indexer` file embedding tests (10 tests)

File: `crates/brainiak-indexer/src/lib.rs` (new `#[cfg(test)] mod tests`)

```rust
#[test]
fn embed_index_adds_file_embeddings() {
    // index with 3 files → embed_index → 3 file_embeddings.
}

#[test]
fn embed_index_adds_symbol_embeddings() {
    // index with 5 symbols → embed_index → 5 symbol_embeddings.
}

#[test]
fn embed_index_skips_when_model_missing() {
    // No local ONNX model → embed_index returns Ok, no embeddings.
}

#[test]
fn embed_index_file_truncated_to_5000_chars() {
    // File with 10000 chars → only first 5000 chars embedded.
}

#[test]
fn embed_index_symbol_text_includes_kind_and_line() {
    // Symbol "fn authenticate" at line 42 → text includes "fn authenticate ... line 42".
}

#[test]
fn index_output_serialization_backward_compatible() {
    // Old IndexOutput JSON (without file_embeddings) deserializes correctly.
}

#[test]
fn index_output_default_has_empty_embeddings() {
    let idx = IndexOutput::default();
    assert!(idx.file_embeddings.is_empty());
    assert!(idx.symbol_embeddings.is_empty());
}

#[test]
fn file_embedding_model_field_set_correctly() {
    // After embed_index, model = "all-MiniLM-L6-v2".
}

#[test]
fn embed_index_handles_unreadable_files_gracefully() {
    // File without read permission → skip, don't crash.
}

#[test]
fn embed_index_computed_at_is_recent() {
    // computed_at timestamp is within 5 seconds of now.
}
```

### Mock Strategy

| Component | Mock Approach |
|---|---|
| `LocalEmbeddingModel` | Create a test-only constructor that returns fixed embeddings: `LocalEmbeddingModel::new_mock(dim)` |
| `TaskClassifier` | Create a test-only constructor with fixed label mapping: `TaskClassifier::new_mock()` |
| `StoragePool` | For concurrency tests, use `:memory:` SQLite with r2d2 pool size 4 |
| Remote HTTP | Use `wiremock` crate to simulate remote embedding provider |
| File system | Use `tempfile::TempDir` for all index output |

### Official References

| Resource | URL |
|---|---|
| Rust test organization | https://doc.rust-lang.org/book/ch11-03-test-organization.html |
| wiremock (HTTP mocking) | https://crates.io/crates/wiremock |
| tempfile | https://crates.io/crates/tempfile |
| tokio test | https://docs.rs/tokio/latest/tokio/attr.test.html |

---

---

## Sprint 16 Data Governance Reference (Merged Content)

The following tasks were originally in Sprint 16. They are included here as reference for implementation ordering and dependency tracking.

### 16.1 — `SensitivityLevel` Enum in `brainiak-core` (P0)
- Adds typed `SensitivityLevel` enum (`Public` / `Internal` / `Sensitive` / `Secret`) with `PartialOrd`, `FromStr`, `Display`, serde support.
- Propagates enum through `brainiak-memory`, `brainiak-storage`, `brainiak-mcp`.

### 16.2 — `DataGovernanceService` Trait (P0)
- New trait in `brainiak-policy/src/governance.rs`: `classify_sensitivity`, `check_consent`, `grant_consent`, `revoke_consent`, `list_consent`, `scan_content`, `enforce_retention`.
- Adds `retention_days` to `WorkspacePolicy`.

### 16.3 — Consent Flow (P1)
- MCP tools: `grant_consent`, `revoke_consent`, `list_consent`.
- Consent gate in `prepare_context_pack` before sending to remote providers.

### 16.4 — Data Lifecycle / Retention (P1)
- MCP tools: `delete_memory_event`, `delete_episode`, `delete_fact`, `enforce_retention`.
- SQLite tables for consent records and per-event deletion.

### 16.5 — Sensitivity-Gated Retrieval (P1)
- `search_workspace_memory` and `prepare_context_pack` filter by caller `session_sensitivity`.
- `SensitivityLevel::from_str()` compared against `caller_max_sensitivity`.

### 16.6 — Diversity Re-Ranking (MMR) (P2)
- `mmr_rerank()` balances relevance with subdirectory diversity.
- `diversity_weight` added to `ContextBudget` (default 0.5).

### 16.7 — PII/Secret Scrubbing (P0 — CRITICAL)
- New `brainiak-mcp/src/scrub.rs` with iterative regex redaction.
- Applied to `prepare_context_pack`, `try_embed_query`, `record_memory_event`.

> **See original Sprint 16 plan for full code snippets and audit citations.**

---

## Dependencies Between Tasks

```mermaid
graph TD
    T17.1[17.1: Token Budget Enforcement] --> T17.8[17.8: Tests]
    T17.2[17.2: ONNX Local Embedding] --> T17.4[17.4: File/Symbol Embeddings]
    T17.2 --> T17.5[17.5: BitNet Real Classifier]
    T17.2 --> T17.6[17.6: Embedding Cache]
    T17.3[17.3: ANN Vector Index] --> T17.4
    T17.3 --> T17.7[17.7: Concurrency Fix]
    T17.4 --> T17.8
    T17.5 --> T17.8
    T17.6 --> T17.8
    T17.7 --> T17.8
```

**Critical path:** 17.2 → 17.4 (file embeddings blocked on local ONNX)  
**Parallelizable:** 17.1, 17.3, 17.7 can be done in parallel with 17.2  

---

## Audit Citations Summary

| Task | Audit Section | Exact Quote |
|---|---|---|
| 17.1 | §2.2 Token Budget Management | *"estimate_tokens() computes a number but ContextPack is not truncated to fit"* |
| 17.1 | Architect Review, §Arch Perspective | *"missing 'circuit breaker' — the system should refuse to produce a context pack that exceeds the provider's context window"* |
| 17.1 | Responsible AI Review | *"policy notes and excluded-item documentation appear at the end … truncation is most likely to drop guardrails"* |
| 17.2 | §3.3 Key Gaps | *"No ONNX/tract integration for all-MiniLM-L6-v2 or similar local embedders"* |
| 17.2 | §11 P0-4 | *"Bundle a lightweight model … Enables offline semantic search without provider config"* |
| 17.2 | AI Arch Review | *"Reverse the embedding sequence: P0 = local ONNX model, P1 = file embeddings"* |
| 17.3 | §8.1 Embedding Scalability | *"SQLite BLOBs for embeddings with no approximate nearest neighbor (ANN) index"* |
| 17.3 | Architect Review | *"strong case for a dedicated brainiak-vector crate that abstracts over HNSW/IVF backends"* |
| 17.4 | §1.1 Hybrid Search | *"Embeddings are only for memory (episodes/facts), not for code"* |
| 17.4 | §3.3 Key Gaps | *"Files and symbols have no pre-computed embeddings. Dense semantic search of codebase is impossible"* |
| 17.4 | Responsible AI Review | *"Sending file contents to remote embedding APIs without content scanning is a Critical privacy risk"* |
| 17.5 | §10 Weaknesses | *"BitNet is a heuristic stub … triggers keyword matching, not a real local LLM"* |
| 17.5 | AI Arch Review | *"Without a real classification tier, the system cannot make intelligent decisions"* |
| 17.5 | Responsible AI Review | *"creates false confidence in local inference"* |
| 17.6 | §3.3 Key Gaps | *"No embedding cache: Every prepare_context_pack re-embeds the task text"* |
| 17.6 | §11 P1-8 | *"Cache task embeddings in-memory or in SQLite with TTL"* |
| 17.7 | §8.1 Embedding Scalability | *"SQLite WAL mode enables concurrent reads"* (implied design fix) |
| 17.7 | Architect Review | *"connection pooling (R8) is a prerequisite here"* |

---

## Sprint Deliverables

1. **Hard token budget** enforces `max_tokens` with greedy drop and POLlCY_RESERVE for safety guardrails.
2. **Local ONNX embedding** via `tract-onnx` + `all-MiniLM-L6-v2` (22 MB download once).
3. **HNSW ANN index** in new `brainiak-vector` crate, replacing O(N) full-scan cosine with O(log N) approximate search.
4. **File and symbol embeddings** during workspace indexing (local-only, no remote egress).
5. **Real BitNet classifier** replacing the keyword-matching stub with a DistilBERT-ONNX model.
6. **Embedding cache** with in-memory LRU + SQLite persistence with TTL.
7. **Concurrency fix** replacing `Arc<Mutex<AppState>>` with `Arc<AppState>` + r2d2 connection pool.
8. **58 unit tests** across 7 crates, with mocks for ONNX models, HTTP, and file system.

---

## Risk Register

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| ONNX model download fails (HuggingFace rate limit) | Medium | High | Bundle model URL with fallback mirror; cache in CI |
| tract-onnx version incompatible with exported model opset | Medium | Medium | Pin model to ONNX opset 14 (widely supported); test during CI |
| HNSW index rebuild on startup is slow for 100K+ episodes | Low | Medium | Initial load is O(N log N); benchmark before merging; add incremental rebuild |
| r2d2 + SQLite WAL deadlock under extreme write contention | Low | Medium | SQLite WAL has single-writer; r2d2 queues writers; add timeout to pool.get() |
| File embeddings blow up index JSON size | Medium | Low | Each embedding is 384 f32s = 1.5KB. 10K files = 15MB. Acceptable. Compress with zstd if needed. |
| Embedding model ONNX doesn't work on aarch64 Windows | Low | High | all-MiniLM-L6-v2 has aarch64 ONNX exports; test on arm64 CI |

---

*End of Sprint 17 plan.*

