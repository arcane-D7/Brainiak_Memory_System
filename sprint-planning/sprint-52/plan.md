# Sprint 52: Stub Elimination — Core Infrastructure

> **Date:** 2026-07-03
> **Sprint:** 52
> **Theme:** Replace all critical stubs and placeholders with real implementations
> **Duration:** 2 weeks
> **Dependencies:** Sprint 51 (Security Critical Fixes)
> **Status:** ✅ Complete — commit `643e266`
> **Audit Reference:** Pre-Beta Audit 2026-07-03 — Stubs #1–#6

---

## 1. Executive Summary

The pre-beta audit identified **6 critical stubs/placeholders** that prevent the project from being feature-complete. The most impactful are the HNSW vector search fallback (O(N) instead of O(log N)), zero-vector embeddings (semantic search doesn't actually work), and the regex-based AST parser (inaccurate code analysis). This sprint replaces all 6 stubs with real implementations using tree-sitter, ONNX runtime, and the `hnsw` crate with a `rand` version fix.

---

## 2. Goals & Objectives

| #   | Goal                              | KPI                                            | Audit Gap Addressed |
| --- | --------------------------------- | ---------------------------------------------- | ------------------- |
| G1  | Real AST parsing via tree-sitter  | Tree-sitter parses Rust, TS, Python            | Stub #1             |
| G2  | Functional vector search via HNSW | O(log N) search, <100ms for 10k vectors        | Stub #2             |
| G3  | Real ONNX embeddings              | Non-zero vectors, cosine similarity meaningful | Stub #3             |
| G4  | DistilBERT-ONNX intent classifier | Replaces keyword heuristics                    | Stub #4             |
| G5  | YAML profile loading in CLI       | `brainiak gateway --profile` works             | Stub #5             |
| G6  | Complete provider templates doc   | Real examples for 5+ providers                 | Stub #6             |

---

## 3. Tickets

### UX-5201: Integrate tree-sitter for AST Parsing

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-ast/src/lib.rs`
- `crates/brainiak-ast/Cargo.toml`

**Description:**

Replace the regex-based AST stub with tree-sitter for accurate code parsing. The current implementation at line 9 explicitly says `// TODO: Replace regex stub with tree-sitter integration.`

Implementation:

1. Add `tree-sitter` and language grammars to `Cargo.toml`:

   ```toml
   [dependencies]
   tree-sitter = "0.22"
   tree-sitter-rust = "0.21"
   tree-sitter-typescript = "0.21"
   tree-sitter-python = "0.21"
   ```

2. Implement a `LanguageDetector` that maps file extensions to tree-sitter grammars
3. Replace `parse_skeleton_regex()` with `parse_skeleton_treesitter()` that:
   - Loads the appropriate grammar based on file extension
   - Parses the source code into a tree-sitter `Tree`
   - Walks the tree to extract functions, structs, enums, impls, traits
   - Generates skeleton by removing function bodies while preserving signatures
4. Keep `parse_skeleton_regex()` as a fallback for unsupported languages
5. Add a `parse_full_treesitter()` that returns the complete AST as JSON

```rust
pub fn parse_skeleton(source: &str, file_path: &Path) -> Result<Skeleton, AstError> {
    let lang = detect_language(file_path);
    match lang {
        Some(grammar) => parse_skeleton_treesitter(source, grammar),
        None => parse_skeleton_regex(source), // fallback
    }
}
```

**Acceptance Criteria:**

- `tree-sitter`, `tree-sitter-rust`, `tree-sitter-typescript`, `tree-sitter-python` added to Cargo.toml
- `parse_skeleton()` uses tree-sitter for `.rs`, `.ts`, `.tsx`, `.py` files
- Regex fallback preserved for other languages
- Skeleton output includes function signatures, struct definitions, enum variants
- Test: parsing a Rust file extracts `fn`, `struct`, `enum`, `impl`, `trait`
- Test: parsing a TypeScript file extracts `function`, `interface`, `class`
- All existing tests pass (regex fallback tested for unsupported extensions)

---

### UX-5202: Reintegrate HNSW Vector Index in `brainiak-memory`

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-memory/src/lib.rs`
- `crates/brainiak-memory/Cargo.toml`

**Description:**

The HNSW crate (v0.11) doesn't compile with `rand` 0.9. The current implementation falls back to O(N) linear scan. This ticket fixes the dependency conflict and reintegrates HNSW.

Implementation:

1. Pin `rand` to `0.8` in `brainiak-memory/Cargo.toml` (or use `hnsw` v0.12+ if compatible with `rand` 0.9)
2. Alternatively, use `usearch` or `instant-distance` as HNSW alternatives if `hnsw` remains incompatible
3. Replace `VectorIndex::search_linear()` with `VectorIndex::search_hnsw()`:

   ```rust
   pub struct VectorIndex {
       index: Option<hnsw::Hnsw<'static, f32, DistCosine>>,
       vectors: Vec<Vec<f32>>,
       dim: usize,
   }

   impl VectorIndex {
       pub fn search(&self, query: &[f32], k: usize) -> Vec<(usize, f32)> {
           if let Some(ref hnsw) = self.index {
               hnsw.search(query, k, None)
                   .into_iter()
                   .map(|r| (r.deref().idx, r.distance))
                   .collect()
           } else {
               self.search_linear(query, k) // fallback for small datasets
           }
       }
   }
   ```

4. Build HNSW index when vectors are added (threshold: use HNSW for >50 vectors, linear for smaller)
5. Persist and load HNSW index to/from disk

**Acceptance Criteria:**

- HNSW crate compiles successfully with the workspace
- Vector search uses HNSW for datasets >50 vectors
- Linear scan fallback for ≤50 vectors
- Search latency <100ms for 10,000 vectors (benchmark)
- HNSW index persists to disk and loads on restart
- All existing tests pass
- Benchmark test added to `brainiak-bench`

---

### UX-5203: Replace Zero-Vector Embeddings with Real ONNX Model

**Priority:** P0
**Type:** Feature
**Files:**

- `crates/brainiak-indexer/src/lib.rs`
- `crates/brainiak-indexer/Cargo.toml`

**Description:**

The indexer currently produces zero vectors as placeholder embeddings (lines 540-552). Replace with real embeddings using `ort` (ONNX Runtime) and a small sentence transformer model.

Implementation:

1. Add `ort` (ONNX Runtime) to `Cargo.toml`:
   ```toml
   [dependencies]
   ort = { version = "2.0", features = ["download-binaries"] }
   tokenizers = "0.20"
   ```
2. Download `all-MiniLM-L6-v2` ONNX model (23MB) on first run, cache in `~/.brainiak/models/`
3. Implement `EmbeddingModel`:

   ```rust
   pub struct OnnxEmbeddingModel {
       session: ort::session::Session,
       tokenizer: tokenizers::Tokenizer,
   }

   impl OnnxEmbeddingModel {
       pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
           let tokens = self.tokenizer.encode(text, true)?;
           let inputs = self.prepare_inputs(&tokens)?;
           let outputs = self.session.run(inputs)?;
           // Mean pool the last hidden state
           self.mean_pool(outputs["last_hidden_state"].try_extract_tensor()?)
       }
   }
   ```

4. Replace `embed_placeholder()` with real embedding generation
5. Batch embedding requests for efficiency (process multiple texts in one ONNX call)
6. Fall back to zero vectors only if ONNX model is unavailable (with a warning log)

**Acceptance Criteria:**

- `ort` and `tokenizers` added to Cargo.toml
- `all-MiniLM-L6-v2` model downloaded and cached on first run
- `embed()` produces 384-dimensional non-zero vectors
- Cosine similarity between similar texts > 0.7
- Cosine similarity between unrelated texts < 0.3
- Batch embedding supported (process 32 texts per call)
- Fallback to zero vectors with warning if model unavailable
- All existing tests pass

---

### UX-5204: Implement DistilBERT-ONNX Intent Classifier in `brainiak-bitnet`

**Priority:** P1
**Type:** Feature
**Files:**

- `crates/brainiak-bitnet/src/lib.rs`
- `crates/brainiak-bitnet/src/utils.rs`
- `crates/brainiak-bitnet/Cargo.toml`

**Description:**

The current intent classifier uses keyword heuristics instead of a real model (lines 196-213). Replace with DistilBERT-ONNX for accurate intent classification.

Implementation:

1. Add `ort` dependency (shared with UX-5203 if possible)
2. Download `distilbert-base-uncased` ONNX model (66MB) on first run
3. Implement `IntentClassifier`:

   ```rust
   pub struct OnnxIntentClassifier {
       session: ort::session::Session,
       tokenizer: tokenizers::Tokenizer,
       labels: Vec<String>,
   }

   impl OnnxIntentClassifier {
       pub fn classify(&self, text: &str) -> Result<IntentResult> {
           let tokens = self.tokenizer.encode(text, true)?;
           let outputs = self.session.run(self.prepare_inputs(&tokens)?)?;
           let logits = outputs["logits"].try_extract_tensor()?;
           self.softmax(logits)
       }
   }
   ```

4. Define intent labels: `code_question`, `code_edit`, `explanation`, `debugging`, `architecture`, `general`
5. Fall back to keyword heuristics if model unavailable

**Acceptance Criteria:**

- DistilBERT-ONNX model downloaded and cached
- `classify()` returns intent with confidence score
- Accuracy > 80% on a test set of 50 labeled examples
- Fallback to keyword heuristics with warning if model unavailable
- All existing tests pass

---

### UX-5205: Implement YAML Profile Loading in CLI

**Priority:** P1
**Type:** Feature
**Files:**

- `apps/cli/src/main.rs`

**Description:**

The CLI currently prints "brainiak-gateway: profiles loading not yet implemented" at line 2564. Implement actual YAML profile loading.

Implementation:

1. Add `serde_yaml` to `apps/cli/Cargo.toml` if not already present
2. Implement `load_profiles_config()`:
   ```rust
   fn load_profiles_config(path: &Path) -> Result<ProfilesConfig> {
       let content = std::fs::read_to_string(path)?;
       let config: ProfilesConfig = serde_yaml::from_str(&content)?;
       Ok(config)
   }
   ```
3. Wire up the `--profile` CLI flag to load the named profile from `brainiak.profiles.yaml`
4. Pass the loaded profile's tool list to the gateway startup
5. Add `brainiak profiles list` subcommand to show available profiles
6. Add `brainiak profiles show <name>` to display a profile's configuration

**Acceptance Criteria:**

- `brainiak gateway --profile dev` loads the `dev` profile from `brainiak.profiles.yaml`
- Unknown profile name returns a clear error
- `brainiak profiles list` shows all available profiles
- `brainiak profiles show <name>` displays the profile's tool list
- Test: loading a valid YAML profile succeeds
- Test: loading an invalid YAML returns a clear error
- All existing tests pass

---

### UX-5206: Fill `docs/provider-templates.md`

**Priority:** P2
**Type:** Documentation
**Files:**

- `docs/provider-templates.md`

**Description:**

The file currently contains only "Documento inicial." Replace with real provider template examples.

Content to add:

1. OpenAI-compatible template (API key, base URL, model aliases)
2. Anthropic Claude template
3. Google Gemini template
4. Ollama local template
5. Azure OpenAI template
6. Custom OpenAI-compatible template (for self-hosted gateways)

Each template should include:

- YAML configuration example
- Required environment variables
- Model alias mapping
- Notes on rate limits and pricing

**Acceptance Criteria:**

- `docs/provider-templates.md` contains 6+ provider templates
- Each template has a complete YAML example
- Each template lists required environment variables
- Templates are tested (YAML is valid)
- Cross-referenced from `docs/getting-started.md`

---

## 4. Stub Elimination Scorecard

| Stub               | Before              | After                |
| ------------------ | ------------------- | -------------------- |
| AST parser         | Regex stub          | tree-sitter          |
| Vector search      | O(N) linear         | HNSW O(log N)        |
| Embeddings         | Zero vectors        | ONNX 384-dim         |
| Intent classifier  | Keyword heuristics  | DistilBERT-ONNX      |
| CLI profiles       | "not implemented"   | Full YAML loading    |
| Provider templates | "Documento inicial" | 6 complete templates |

---

## 5. Acceptance Criteria

- [ ] UX-5201: tree-sitter integrated for Rust, TS, Python
- [ ] UX-5202: HNSW vector search functional (O(log N))
- [ ] UX-5203: Real ONNX embeddings (384-dim, non-zero)
- [ ] UX-5204: DistilBERT-ONNX intent classifier (>80% accuracy)
- [ ] UX-5205: YAML profile loading works in CLI
- [ ] UX-5206: Provider templates doc complete
- [ ] All existing tests pass
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] `pwsh -File scripts/health-check.ps1` exits 0

---

## 6. Definition of Done

- [ ] UX-5201: Integrate tree-sitter for AST parsing
- [ ] UX-5202: Reintegrate HNSW vector index
- [ ] UX-5203: Replace zero-vector embeddings with ONNX
- [ ] UX-5204: Implement DistilBERT-ONNX intent classifier
- [ ] UX-5205: Implement YAML profile loading in CLI
- [ ] UX-5206: Fill docs/provider-templates.md
