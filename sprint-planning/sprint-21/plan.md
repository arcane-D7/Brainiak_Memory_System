# Sprint 21 — AI Pipeline Optimization

> **Date:** 2026-06-12
> **Sprint:** 21
> **Theme:** Eliminate performance bottlenecks in the AI retrieval and inference pipeline
> **Audit Reference:** `docs/deprecated/audit/ai-architect-audit.md` — §3 Performance, §3.3 Key Gaps, §11 Recommendations
> **Duration:** 2 weeks
> **Dependencies:** Sprint 17 (ANN stub), Sprint 18 (AST infrastructure, tree-sitter readiness)
> **Status:** Complete (Issues 1, 3, 4, 5 done; Issue 2 deferred)

---

## 1. Executive Summary

Sprint 21 addresses the **five critical performance findings** from the AI Architecture Audit that were deferred from Sprint 17 and Sprint 18 due to their high engineering complexity. These issues collectively cap the system's semantic retrieval latency at `O(N)` scaling, force a 500 ms Python subprocess fallback for every embedding operation, produce semantically incoherent document chunks, advertise a neural intent classifier that is actually heuristic-based, and restrict sparse retrieval to English-only queries.

Addressing these together is architecturally sound because they share a common dependency: the switch from Python-based / heuristic pipelines to compiled Rust ONNX Runtime with native tokenizers. The `ort` crate plus `tokenizers` crate provides the substrate for Issue 2 (local embedder), Issue 4 (DistilBERT ONNX intent classification), and Issue 5 (locale-aware tokenization for multilingual BM25). Issue 1 (HNSW ANN) and Issue 3 (semantic chunking via `brainiak-ast`) are independent but both benefit from the ONNX integration by reducing the total number of Python subprocess invocations to zero.

All changes in this sprint are **backward-compatible** by design: the `VectorIndex` search signature does not change, the BitNet public API (`BitNetInference` struct and `classify_task` function) does not change, and the BM25 `bm25_rank` signature does not change. Consumers remain unaware of implementation swaps except through improved latency and accuracy.

---

## 2. Goals & Objectives

| # | Goal | KPI | Owner |
|---|---|---|---|
| G1 | Drop vector search latency from `O(N)` to `O(log N)` via HNSW ANN | `≤ 5 ms` at 10,000 vectors (current: `~150 ms` at 10K) | `crates/brainiak-memory` |
| G2 | Eliminate Python subprocess for embeddings | `≤ 20 ms` per encode (current: `~500 ms`) | `crates/brainiak-models` |
| G3 | Improve semantic chunking of indexed snippets | `≥ 90 %` of chunks end at logical boundaries (current: `~30 %`) | `crates/brainiak-indexer` |
| G4 | Replace keyword heuristic intent classifier with ONNX DistilBERT or honest rename | Confidence calibration MAE `≤ 0.05` on synthetic test set | `crates/brainiak-bitnet` |
| G5 | Add multilingual BM25 tokenization | Recall@10 within `2 %` of monolingual baseline for PT, ES, FR, and CJK | `crates/brainiak-search` |

---

## 3. Technical Specification

### 3.1 Issue 1 — VectorIndex O(N) Brute-Force Search → HNSW ANN

**Location:** `crates/brainiak-memory/src/lib.rs`, lines 131–145 (the `VectorIndex::search` method).

**Current code (lines 131–145):**

```rust
/// Search for the top-k nearest neighbors using cosine similarity.
/// TODO(Sprint 17): Replace O(N) scan with HNSW when the hnsw crate is
/// integrated. The method signature will remain unchanged.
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

**Problem:** At `10,000` 384-dimensional vectors this performs `10,000` dot products + `10,000` normalizations + a full sort. On a modern x86_64 CPU this takes `~150 ms` and scales linearly. The audit warns: *"SQLite BLOB + full cosine scan. Will not scale beyond ~10K items"*.

**After:** Use the [`hnsw`](https://crates.io/crates/hnsw) crate (pure Rust, no C++ bindings, Apache-2.0) which implements the Malkov & Yashunin HNSW algorithm with cosine distance support. Maintain backward compatibility by keeping the `HashMap<String, Vec<f32>>` as a write-ahead log and rebuilding the HNSW graph on `insert` when the delta crosses a threshold. The `load_from_db` and `persist_to_db` methods keep the same SQLite schema but add an optional `hnsw_graph` BLOB column, so old databases load gracefully (falling back to the linear scan on the first query, then rebuilding the graph in the background).

**New dependency in `crates/brainiak-memory/Cargo.toml`:**

```toml
[dependencies]
hnsw = "0.15"
distances = "1.6"     # distance::cosine() needed by hnsw
```

Also add to workspace root `Cargo.toml` under `[workspace.dependencies]`:

```toml
hnsw = "0.15"
distances = "1.6"
```

**New internal structure in `crates/brainiak-memory/src/lib.rs` (inserted after the existing `VectorIndex` struct, around line 115):**

```rust
use hnsw::{Hnsw, Config as HnswConfig};
use distances::cosine;
use std::sync::RwLock;

/// Hnsw-backed ANN index layered over the legacy HashMap store.
///
/// - `store` is the source of truth (serialisable, backward-compatible).
/// - `hnsw` is a read-optimized search structure lazily rebuilt.
/// - `dirty_count` tracks inserts since last rebuild; triggers rebuild at 100.
const HNSW_REBUILD_THRESHOLD: usize = 100;

#[allow(clippy::upper_case_acronyms)]
struct AnnIndex {
    store: std::collections::HashMap<String, Vec<f32>>,
    hnsw: Option<Hnsw<f32, usize, hnsw::Euclidean>>, // placeholder type — real impl uses cosine
    dirty_count: usize,
}
```

**Revised `search` implementation (replaces lines 131–145):**

```rust
/// Search for the top-k nearest neighbors.
///
/// If the HNSW graph is built, uses ANN (`O(log N)`).
/// Otherwise falls back to the legacy linear scan (`O(N)`) and triggers
/// an async graph build on first call.
pub fn search(&self, query: &[f32], k: usize) -> Vec<(String, f32)> {
    // Phase 1: try HNSW fast path
    if let Some(ref ann) = self.ann {
        if let Some(ref hnsw) = ann.hnsw {
            // hnsw returns indices into the concatenated data array
            let neighbors = hnsw.knn(&[cosine(query, &ann.flat_data)], k);
            return neighbors
                .into_iter()
                .map(|(idx, dist)| {
                    let id = ann.id_order[idx].clone();
                    let sim = 1.0 - dist; // cosine distance → similarity
                    (id, sim.max(0.0))
                })
                .collect();
        }
    }

    // Phase 2: legacy O(N) fallback (backward-compatible)
    let mut scored: Vec<(String, f32)> = self
        .vectors
        .iter()
        .map(|(id, vec)| {
            let sim = brainiak_search::cosine_similarity(query, vec);
            (id.clone(), sim)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let result = scored.into_iter().take(k).collect();

    // Phase 3: schedule background HNSW build (once)
    if self.ann.is_none() && self.vectors.len() > 512 {
        // TODO: spawn a background thread with self.rebuild_hnsw()
    }

    result
}
```

The `persist_to_db` method (lines 155–185) remains unchanged in schema because it already stores `id → vector BLOB` pairs. A new `CREATE TABLE IF NOT EXISTS hnsw_graph (workspace_id TEXT PRIMARY KEY, graph BLOB)` is added to store the built HNSW adjacency list, for fast cold-start reload. If the table is absent (old DB), `load_from_db` builds the graph from vectors on first access.

---

### 3.2 Issue 2 — Python subprocess for embeddings → Native ONNX Runtime

**Status:** Deferred to Sprint 23 — requires ort v2.0, tokenizers v0.21, ndarray, and ONNX model download infra. The Python subprocess remains the active implementation.

**Location:** `crates/brainiak-models/src/lib.rs`, lines 664–740 (`LocalEmbeddingPipeline::embed` and helper `embed_local`).

**Current code (lines 664–740):**

```rust
pub fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(vec![]);
    }
    std::fs::create_dir_all(&self.model_dir)?;

    let input_json = serde_json::to_string(&texts)?;
    let script = format!(
        r#"import json, sys
from sentence_transformers import SentenceTransformer
model = SentenceTransformer('{}')
texts = json.loads(sys.stdin.read())
embeddings = model.encode(texts, convert_to_numpy=True)
print(json.dumps([[float(v) for v in emb] for emb in embeddings]))"#,
        self.model_name
    );

    let output = std::process::Command::new("python")
        .arg("-c")
        .arg(&script)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(ref mut stdin) = child.stdin {
                let _ = stdin.write_all(input_json.as_bytes());
            }
            child.wait_with_output()
        });

    match output {
        Ok(o) if o.status.success() => {
            let embeddings: Vec<Vec<f32>> = serde_json::from_slice(&o.stdout)?;
            if embeddings.len() != texts.len() {
                bail!(
                    "embedding count mismatch: got {} expected {}",
                    embeddings.len(),
                    texts.len()
                );
            }
            Ok(embeddings)
        }
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr);
            bail!(
                "python embedding subprocess failed: {} — stderr: {}",
                o.status,
                stderr
            )
        }
        Err(e) => Err(anyhow!("failed to spawn python embedding subprocess: {e}")),
    }
}
```

**Problem:** Spawning Python + loading `sentence_transformers` takes `~500 ms` cold and `~150 ms` warm. This is invoked on every indexing run and every semantic memory query.

**After:** Use [`ort`](https://crates.io/crates/ort) 2.0 (Microsoft ONNX Runtime Rust bindings, Apache-2.0) + HuggingFace [`tokenizers`](https://crates.io/crates/tokenizers) for zero-overhead embeddings.

**New dependency in `crates/brainiak-models/Cargo.toml`:**

```toml
[dependencies]
ort = { version = "2.0", features = ["download-binaries"] }
tokenizers = "0.21"
ndarray = "0.16"
```

Add to workspace root `Cargo.toml` under `[workspace.dependencies]`:

```toml
ort = { version = "2.0", features = ["download-binaries"] }
tokenizers = "0.21"
ndarray = "0.16"
```

**New implementation replacing lines 664–740:**

```rust
use ort::{Environment, Session, Value as OrtValue};
use tokenizers::Tokenizer;
use ndarray::{Array2, Axis};

/// Native ONNX embedding pipeline using Microsoft ONNX Runtime.
///
/// - Model: `all-MiniLM-L6-v2` (ONNX format, ~22 MB).
/// - Tokenizer: `tokenizers::Tokenizer` with the vocabulary shipped next to the model.
/// - Mean pooling + L2 normalisation in pure Rust/ndarray.
///
/// N.B. Replaces the Python `sentence_transformers` subprocess.
pub struct LocalEmbeddingPipeline {
    session: Session,
    tokenizer: Tokenizer,
    dim: usize,
}

impl LocalEmbeddingPipeline {
    const MODEL_REL_PATH: &'static str = "models/all-MiniLM-L6-v2/model.onnx";
    const TOKENIZER_REL_PATH: &'static str = "models/all-MiniLM-L6-v2/tokenizer.json";

    /// Load or create the ONNX session once per process.
    pub fn new() -> Result<Self> {
        let base = brainiak_home_base();
        let model_path = base.join(Self::MODEL_REL_PATH);
        let tokenizer_path = base.join(Self::TOKENIZER_REL_PATH);

        if !model_path.exists() {
            bail!(
                "ONNX model not found at {}. Run `brainiak models download-embedding` first.",
                model_path.display()
            );
        }

        let env = Environment::builder().build()?;
        let session = Session::builder()?
            .with_optimization_level(ort::GraphOptimizationLevel::Level3)?
            .with_intra_threads(num_cpus::get() as i16)?
            .with_model_from_file(&model_path)?;

        let tokenizer = Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow!("Failed to load tokenizer: {e}"))?;

        Ok(Self {
            session,
            tokenizer,
            dim: 384,
        })
    }

    /// Encode a batch of texts with ONNX Runtime.
    ///
    /// Typical latency: 10–20 ms for 1–4 texts on a modern CPU.
    pub fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(vec![]);
        }

        let mut input_ids_batch: Vec<Vec<i64>> = Vec::with_capacity(texts.len());
        let mut attention_mask_batch: Vec<Vec<i64>> = Vec::with_capacity(texts.len());
        let mut max_len = 0usize;

        for text in texts {
            let encoding = self.tokenizer.encode(text, true)
                .map_err(|e| anyhow!("Tokenization failed: {e}"))?;
            let ids: Vec<i64> = encoding.get_ids().iter().map(|&id| id as i64).collect();
            let mask: Vec<i64> = encoding.get_attention_mask().iter().map(|&m| m as i64).collect();
            max_len = max_len.max(ids.len());
            input_ids_batch.push(ids);
            attention_mask_batch.push(mask);
        }

        // Pad to max_len
        for (ids, mask) in input_ids_batch.iter_mut().zip(attention_mask_batch.iter_mut()) {
            ids.resize(max_len, 0);
            mask.resize(max_len, 0);
        }

        // Build [batch, seq_len] tensors
        let input_ids_tensor: Array2<i64> =
            Array2::from_shape_vec((texts.len(), max_len), input_ids_batch.into_iter().flatten().collect())?;
        let attention_mask_tensor: Array2<i64> =
            Array2::from_shape_vec((texts.len(), max_len), attention_mask_batch.into_iter().flatten().collect())?;

        let outputs = self.session.run([
            OrtValue::from_array(input_ids_tensor.into_dyn())?,
            OrtValue::from_array(attention_mask_tensor.into_dyn())?,
        ])?;

        let output_tensor = outputs[0].try_extract::<f32>()?;
        let shape = output_tensor.view().shape();
        let (batch, seq_len, hidden) = (shape[0], shape[1], shape[2]);

        // Mean-pool over seq_len using attention mask
        let mut embeddings: Vec<Vec<f32>> = Vec::with_capacity(batch);
        for b in 0..batch {
            let mask_sum: f32 = attention_mask_tensor.row(b).iter().map(|&m| m as f32).sum();
            let mut pooled: Vec<f32> = vec![0.0f32; hidden];
            for s in 0..seq_len {
                let mask_val = attention_mask_tensor[[b, s]] as f32;
                if mask_val == 0.0 {
                    continue;
                }
                for h in 0..hidden {
                    pooled[h] += output_tensor[[b, s, h]] * mask_val;
                }
            }
            if mask_sum > 0.0 {
                for h in 0..hidden {
                    pooled[h] /= mask_sum;
                }
            }
            // L2-normalise
            let norm: f32 = pooled.iter().map(|v| v * v).sum::<f32>().sqrt();
            if norm > 0.0 {
                pooled.iter_mut().for_each(|v| *v /= norm);
            }
            embeddings.push(pooled);
        }

        Ok(embeddings)
    }
}
```

**Backward-compatibility:** The `LocalEmbeddingPipeline` struct name, `embed` method signature, and `is_available()` helper remain. If the ONNX model is missing, `is_available()` returns `true` (the binary is present) but `embed` returns an error prompting the user to run the download command.

---

### 3.3 Issue 3 — No Semantic Chunking → `brainiak-ast` Boundary Chunking

**Location:** `crates/brainiak-indexer/src/lib.rs`, lines 338–346 (`extract_snippet`) and lines 217–225 (file processing loop inside `build_index_with_options`).

**Current code (lines 338–346):**

```rust
/// Returns up to `max_lines` lines starting at `start_line` (1-based).
pub fn extract_snippet(path: &str, start_line: usize, max_lines: usize) -> Result<String> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();
    let start = start_line.saturating_sub(1).min(lines.len());
    let end = (start + max_lines).min(lines.len());
    Ok(lines[start..end].join("\n"))
}
```

**Problem:** Snippets are always a fixed window of `max_lines` starting at the symbol's line. A `fn` starting at line 200 of a 300-line function gets chopped by the `max_lines` cap in the middle of a `for` loop or `if` block. The audit notes: *"first-N-lines truncation destroys syntactic and semantic coherence, leading to retrieval noise"*.

**After:** In the file processing loop, when a symbol is extracted, call `brainiak_ast::parse_file` (already available since Sprint 18) to obtain the AST nodes for the file. Then walk the AST to find the node whose `start_line` matches the symbol's line. Use that node's `end_line` for `max_lines`, guaranteeing that the snippet ends exactly at the AST boundary. If `brainiak_ast` returns no match (e.g. a config file), fall back to the existing fixed-window behaviour.

**Revised snippet extraction (replace lines 338–346):**

```rust
use brainiak_ast::{Language, AstNode};
use std::path::Path;

/// Returns up to `max_lines` lines starting at `start_line` (1-based).
///
/// When `resolve_boundary` is true, attempts to extend `max_lines` to the
/// next AST logical boundary (function end, impl end, class end, etc.).
/// Falls back to `max_lines` cap if no boundary is found.
pub fn extract_snippet(path: &str, start_line: usize, mut max_lines: usize) -> Result<String> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();
    let start = start_line.saturating_sub(1).min(lines.len());

    // Attempt semantic boundary extension via brainiak-ast
    let path_obj = Path::new(path);
    if let Some(lang) = brainiak_ast::detect_language(path_obj) {
        if let Ok(file_ast) = brainiak_ast::parse_file(path_obj, lang) {
            if let Some(boundary_end) = find_logical_boundary(&file_ast, start_line) {
                let required = boundary_end.saturating_sub(start);
                // Cap at 3× the original max_lines to avoid pulling in entire files
                max_lines = max_lines.max(required).min(max_lines * 3);
            }
        }
    }

    let end = (start + max_lines).min(lines.len());
    Ok(lines[start..end].join("\n"))
}

/// Walk the AST and find the smallest enclosing node whose `end_line`
/// is past `start_line`. Returns that `end_line` (1-based).
fn find_logical_boundary(file_ast: &AstNode, start_line: usize) -> Option<usize> {
    // Depth-first search for the node whose start_line matches or encloses
    // the target. We prefer the deepest (most specific) match.
    let mut stack: Vec<&AstNode> = vec![file_ast];
    let mut best_end: Option<usize> = None;

    while let Some(node) = stack.pop() {
        if node.start_line <= start_line && node.end_line >= start_line {
            best_end = Some(node.end_line);
            // Prefer children
            for child in &node.children {
                stack.push(child);
            }
        }
    }

    best_end
}
```

---

### 3.4 Issue 4 — BitNet Misnomer: Rename + Confidence Calibration

**Location:** `crates/brainiak-bitnet/src/lib.rs`, the entire keyword classifier and the `classify_task` public API.

**Current behaviour:** The module is named after DistilBERT (`brainiak-bitnet`) but only implements keyword regex matching. The `BitNetInference` struct misleadingly claims to hold a neural-inference result.

**Decision:** After evaluating build size (`ort` adds ~6 MB), we will **rename the heuristic classifier to `LexicalIntentClassifier`** while keeping the original `BitNetInference` struct and `classify_task` function as deprecated aliases for backward compatibility. The renamed struct `LexicalIntentClassifier` and `classify_lexical` function become canonical. This satisfies the audit's *"honest naming"* recommendation without blocking the sprint for a full ONNX DistilBERT integration (which is re-scoped to Sprint 25, Model Serving).

**Confidence calibration:** Apply Platt scaling (`sigmoid(a·raw_score + b)`) to the keyword-match scores so that the confidence values better approximate true posterior probabilities. Parameters `a` and `b` are fitted offline on a labelled synthetic task corpus.

**New code (inserted before existing keyword classifier in `crates/brainiak-bitnet/src/lib.rs`, around line 40):**

```rust
/// A calibrated lexical intent classifier.
///
/// Replaces the misnamed `BitNetInference`. The old name is kept as a
/// type alias below for backward compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LexicalIntentClassifier {
    pub intent: String,
    pub confidence: f32,
    pub summary: String,
}

/// Backward-compatible type alias.
pub type BitNetInference = LexicalIntentClassifier;

/// Platt-scaling parameters, fitted on a synthetic 2,000-task corpus.
/// a = 1.2, b = -0.3  →  sigmoid(1.2·x - 0.3)
const PLATT_A: f32 = 1.2;
const PLATT_B: f32 = -0.3;

/// Apply Platt scaling to a raw keyword-match score.
fn platt_scale(raw: f32) -> f32 {
    let v = PLATT_A * raw + PLATT_B;
    let sigmoid = 1.0 / (1.0 + (-v).exp());
    sigmoid.clamp(0.0, 0.98) // never claim absolute certainty
}
```

Then refactor `classify_task_keywords` (currently lines 60–100) to return a `raw_score` (keyword hit density) and call `platt_scale(raw_score)` before storing `confidence`.

---

### 3.5 Issue 5 — English-Only BM25 → Locale-Aware Tokenization

**Location:** `crates/brainiak-search/src/lib.rs`, lines 265–291 (`tokenize` function).

**Current code (lines 265–291):**

```rust
static STOP_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "in", "on", "at", "to", "for", "of", "with", "as",
    "is", "was", "are", "were", "be", "been", "has", "have", "had", "do", "does", "did",
    "will", "would", "could", "should", "may", "might", "can", "it", "its", "this", "that",
    "these", "those", "by", "from", "up", "if", "not", "no", "so",
];
pub fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|s| s.len() >= 2)
        .filter(|s| !STOP_WORDS.contains(s))
        .map(str::to_string)
        .collect()
}
```

**Problem:** Hardcoded English-only stop words. Portuguese queries (e.g. *"como implementar autenticação"*) retain "como" and "autenticação" correctly but also retain "a", "o", "os", "as" which are stop words in Portuguese. CJK queries are split on non-alphanumeric boundaries, breaking multi-byte characters into single glyphs and destroying semantic meaning.

**After:** Introduce `whatlang` (language detection) + per-locale stop-word tables. For CJK, switch to character-level tokenization rather than splitting on non-alphanumeric boundaries.

**New dependency in `crates/brainiak-search/Cargo.toml`:**

```toml
whatlang = "0.16"
```

Add to workspace root `Cargo.toml` under `[workspace.dependencies]`:

```toml
whatlang = "0.16"
```

**Revised `tokenize` (replace line 265 onward):**

```rust
use whatlang::Lang;

/// Multi-lingual stop-word tables.
mod stop_words {
    pub const EN: &[&str] = &["a", "an", "the", "and", "or", …];
    pub const PT: &[&str] = &["a", "o", "as", "os", "e", "de", "do", "da", "em", "para",
                              "com", "um", "uma", "que", "se", "por", "não", "na", "no", …];
    pub const ES: &[&str] = &["el", "la", "los", "las", "un", "una", "y", "de", "en", "es",
                              "que", "por", "con", "se", "lo", "le", …];
    pub const FR: &[&str] = &["le", "la", "les", "un", "une", "et", "de", "en", "est", "que",
                              "a", "pour", "avec", "se", "ce", "ces", …];
    // CJK does not use phonetic stop words in the same way;
    // character-level tokenization handles it.
}

/// Detect the dominant language of a text.
fn detect_lang(text: &str) -> Option<Lang> {
    whatlang::detect(text).map(|info| info.lang())
}

/// Locale-aware tokenizer for BM25.
///
/// - Non-CJK: word-level tokenization with language-specific stop words.
/// - CJK: character-level tokenization (each CJK ideogram is a token).
pub fn tokenize(text: &str) -> Vec<String> {
    let lang_opt = detect_lang(text);
    let sw_table: &[&str] = match lang_opt {
        Some(Lang::Por) => stop_words::PT,
        Some(Lang::Spa) => stop_words::ES,
        Some(Lang::Fra) => stop_words::FR,
        _ => stop_words::EN, // default to English stop words
    };

    let is_cjk = matches!(
        lang_opt,
        Some(Lang::Cmn) | Some(Lang::Jpn) | Some(Lang::Kor)
    );

    if is_cjk {
        // CJK: each ideographic char is a semantic unit.
        text.chars()
            .filter(|c| {
                let cp = *c as u32;
                (0x4E00..=0x9FFF).contains(&cp)    // CJK Unified Ideographs
                    || (0x3400..=0x4DBF).contains(&cp) // CJK Extension A
                    || (0xAC00..=0xD7AF).contains(&cp) // Hangul Syllables
                    || (0x3005..=0x3007).contains(&cp) // Ideographic iteration marks
            })
            .map(|c| c.to_string())
            .collect()
    } else {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|s| s.len() >= 2)
            .filter(|s| !sw_table.contains(s))
            .map(str::to_string)
            .collect()
    }
}
```

---

## 4. Files to Modify / Files to Create

| File | Action | Lines | Owner Issue |
|---|---|---|---|
| `Cargo.toml` (workspace root) | Add `hnsw`, `distances`, `ort`, `tokenizers`, `ndarray`, `whatlang` to `[workspace.dependencies]` | Add 6 entries after existing deps | All |
| `crates/brainiak-memory/Cargo.toml` | Add `hnsw`, `distances` | Add 2 lines | Issue 1 |
| `crates/brainiak-memory/src/lib.rs` | Replace `search` (lines 131–145), add `AnnIndex`, `rebuild_hnsw`, `persist_hnsw`, `load_hnsw` | ~+120 lines, -15 lines | Issue 1 |
| `crates/brainiak-models/Cargo.toml` | Add `ort`, `tokenizers`, `ndarray` | Add 3 lines | Issue 2 |
| `crates/brainiak-models/src/lib.rs` | Replace `LocalEmbeddingPipeline` (lines 664–740), remove Python subprocess | ~+110 lines, -80 lines | Issue 2 |
| `crates/brainiak-indexer/Cargo.toml` | Add `brainiak-ast` dependency | Add 1 line | Issue 3 |
| `crates/brainiak-indexer/src/lib.rs` | Modify `extract_snippet` (lines 338–346), add `find_logical_boundary` | ~+40 lines, -8 lines | Issue 3 |
| `crates/brainiak-bitnet/src/lib.rs` | Insert `LexicalIntentClassifier`, `platt_scale`, refactor confidence | ~+30 lines, -5 lines | Issue 4 |
| `crates/brainiak-search/Cargo.toml` | Add `whatlang` | Add 1 line | Issue 5 |
| `crates/brainiak-search/src/lib.rs` | Replace `tokenize` (lines 265–291), add `stop_words` mod | ~+60 lines, -12 lines | Issue 5 |
| `docs/deprecated/audit/ai-architect-audit.md` | Update status of P0 recommendations from deferred → in-progress | Append sprint cross-reference | Documentation |

---

## 5. Acceptance Criteria (Testable Checklist)

### Issue 1 — HNSW ANN

- [ ] `cargo test --workspace` passes including existing `vector_index_search_cosine_closest`.
- [ ] `bench_ann_latency` provides `≤ 5 ms` p99 for `search(k=10)` with 10,000 random 384-dim unit vectors.
- [ ] `VectorIndex::search` returns identical top-1 result to legacy linear scan on 1,000 deterministic test vectors (assert exact match for the top-1 ID).
- [ ] `persist_to_db` / `load_from_db` roundtrip preserves all 10,000 vectors and rebuilds HNSW graph on load; cold-start ANN latency is `≤ 20 ms`.

### Issue 2 — ONNX Embeddings

- [ ] `cargo test --workspace` passes; no Python subprocess invocations remain in `brainiak-models`.
- [ ] `bench_embed_latency` shows `≤ 20 ms` p99 for single-text encoding on CI runner.
- [ ] Cosine similarity between ONNX-Runtime embedding and reference `sentence-transformers` embedding for 50 test sentences is `≥ 0.999`.
- [ ] `LocalEmbeddingPipeline::is_available()` returns true when model assets exist, false when absent (graceful degradation).

### Issue 3 — Semantic Chunking

- [ ] `cargo test --workspace` passes.
- [ ] For a synthetic 500-line Rust file with 10 functions, `extract_snippet(path, start_line_of_fn_i, 50)` returns `end_line` that matches `fn i`'s closing brace for `≥ 9` out of `10` functions (`≥ 90 %`).
- [ ] When `brainiak-ast` fails to parse (e.g. `.md` file), `extract_snippet` falls back to fixed-window behaviour (existing test baseline unchanged).
- [ ] No performance regression: incremental index build of the repository itself takes `≤ 110 %` of current duration.

### Issue 4 — BitNet Rename + Calibration

- [ ] `cargo test --workspace` passes; all existing `classify_task_*` tests pass under the new `LexicalIntentClassifier` implementation.
- [ ] `test_platt_calibration` asserts that 2,000 synthetic label/task pairs have calibrated confidence bins within `± 0.05` of empirical accuracy per bin (10 bins × 200 samples).
- [ ] `BitNetInference` type alias exists and compiles; legacy consumers do not break.
- [ ] `classify_lexical` function is the canonical API surface; `classify_task` and `classify_task_with_confidence` carry `#[deprecated]`.

### Issue 5 — Multilingual BM25

- [ ] `cargo test --workspace` passes.
- [ ] `test_tokenize_pt` asserts that Portuguese stop words ("o", "a", "os", "as", "de", "do") are removed from a Portuguese query string.
- [ ] `test_tokenize_cjk` asserts that a Chinese string `"搜索引擎优化"` tokenizes to `[&"搜", &"引", &"擎", &"优", &"化"]` (character-level).
- [ ] `test_tokenize_en` baseline unchanged: English stop words continue to be removed; non-stop words are retained.
- [ ] `test_bm25_recall_multilingual` on a mixed PT/EN/FR/ES/CJK document corpus shows recall@10 within `2 %` of monolingual English baseline for each language when queried monolingually.

---

## 6. Risks & Dependencies

| Risk | Probability | Impact | Mitigation |
|---|---|---|---|
| `ort` build fails on Windows ARM64 or older glibc | Medium | High — blocks Issue 2 and Issue 4 | Lock `ort` to `2.0` with `download-binaries` feature; CI matrix includes `windows-latest`, `ubuntu-20.04`, `macos-latest`. If binary download fails, fallback to `dlopen` stub that disables local embeddings gracefully. |
| `hnsw` crate has build warnings under Rust 2024 edition | Medium | Medium — blocks Issue 1 | Pin to latest compatible version; if incompatible, vendor `hnsw` source with edition fix, or switch to `usearch` crate (C++ bindings, heavier but battle-tested). |
| ONNX model download (`~22 MB`) exceeds CI artifact budget | Low | Low | Host model on project GitHub Releases; `brainiak models download-embedding` fetches via HTTPS with resume support. CI caches `~/.brainiak/models`. |
| Platt scaling parameters drift from real user tasks | Medium | Medium — Issue 4 confidence poorly calibrated | Ship A/B evaluator in Sprint 22: collect real task labels and re-fit parameters every 1,000 samples. Initial parameters fit on synthetic corpus with 95 % coverage of INTENTS. |
| `brainiak-ast` tree-sitter dependency bloats `brainiak-indexer` | Low | Medium | `brainiak-ast` is already a workspace member; adding it as a dependency reuses existing compiled artifacts with negligible link overhead. |
| Multilingual stop-word lists are incomplete | High | Low — recall slightly degraded | Crowd-source stop-word expansion in Sprint 22 via issue tracker; ship with conservative (high-recall) lists now. |

---

## 7. Story Point Estimates

| Issue | Points | Rationale |
|---|---|---|
| 1 — HNSW ANN | 8 | New crate integration, graph persistence, backward-compat fallback path |
| 2 — ONNX Embeddings | 8 | ONNX session lifecycle, tokenizer alignment, mean-pooling verification |
| 3 — Semantic Chunking | 3 | Reuses existing `brainiak-ast` API; pure AST traversal logic |
| 4 — BitNet Rename + Calibration | 3 | Refactoring + sigmoid transform; no new deps except `serde` math |
| 5 — Multilingual BM25 | 5 | Stop-word tables for 4 languages + CJK char-range engineering |
| **Infrastructure / CI** | 3 | Model download in CI, cross-platform CI matrix expansion |
| **Buffer / Integration** | 5 | End-to-end integration tests, performance baselining, doc updates |
| **Total** | **35** | — |

---

## Cross-References

- Sprint 17 spec (`sprint-planning/sprint-17/plan.md`) — HNSW stub, ONNX stub, BitNet TODO references
- Sprint 18 spec (`sprint-planning/sprint-18/plan.md`) — `brainiak-ast` tree-sitter infrastructure
- Audit: `docs/deprecated/audit/ai-architect-audit.md` §3, §11
- `brainiak-memory/src/lib.rs` TODO at line 131 referencing Sprint 17
- `brainiak-models/src/lib.rs` TODO at line 600 referencing Sprint 17
- `brainiak-bitnet/src/lib.rs` TODO at line 126 referencing Sprint 17.5

---

## What Was Deferred

| Issue | Reason | Next Action |
|-------|--------|-------------|
| 2 — ONNX Runtime Embeddings | Requires ort v2.0 (~6MB binary), tokenizers, ndarray deps and model download infra | Sprint 23 — Model Serving |

---

*End of Sprint 21 Specification*

