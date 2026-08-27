# Brainiak Agentic Coding Improvement Plan

**Version 1.1.0** - Technical audit and implementation plan - 2026-08-26

---

## AI READING INSTRUCTION

Read all `**[SPEC]**` and `**[BUG]**` blocks first. They contain verified repository facts and confirmed gaps.
Read `**[NOTE]**` blocks for rationale and implementation context.
Treat `**[?]**` blocks as hypotheses or projections that require measurement before becoming product claims.

---

## 1. Executive Decision

**[SPEC]**

- Brainiak already has the right product boundary for an agentic coding control plane: workspace indexing, structured retrieval, persistent memory, graph relationships, policy enforcement, controlled edits, validation, telemetry, and MCP/REST/CLI interfaces.
- The recommended strategy is local-first and hybrid:
  1. Keep deterministic metadata, symbol, import, test, and BM25 retrieval as the always-available baseline.
  2. Add a real embedding provider behind the existing `ModelClient::embed` interface.
  3. Build and reuse one versioned ANN index per workspace/model generation instead of rebuilding HNSW during every query.
  4. Use graph expansion and reranking only for hard or ambiguous tasks.
  5. Persist compact, provenance-rich context packs with a strict token budget.
  6. Measure retrieval and agent outcomes separately before claiming productivity or cost improvements.
- Treat local models as optional, capability-scoped feature packs. The catalog must show whether a model provides embedding, reranking, generation, summarization, classification, routing, or multiple explicitly measured capabilities.
- Let the user select a model stack per role and choose which roles are always loaded. A low-latency stack may keep an embedding model and a reranker resident, while a resource-saving stack may load the reranker only for difficult queries.
- Keep `installed`, `enabled`, `loaded`, `active_for_role`, and `always_loaded` as separate states. No model or execution provider is downloaded, registered, compiled, or loaded without explicit consent.
- Offer recommended presets with visible resource and quality trade-offs, but allow every preset to be replaced by a custom per-role configuration.

**[NOTE]**
The highest-value improvement is not making a single search call faster than a native text search utility. It is reducing the number of exploratory calls, irrelevant tokens, failed edits, and repeated investigations required to complete a task.

**[?]**
The target product may reduce input tokens by 20-50% and exploratory calls by 30-70% on repeated coding workflows. These are planning ranges, not Brainiak measurements. They must be validated with a controlled task benchmark.

---

## 2. Audit Scope and Evidence

**[SPEC]**

- Repository inspected: Brainiak Memory System, Rust workspace with React/Vite dashboard and Tauri desktop application.
- Main local sources: `crates/brainiak-indexer`, `crates/brainiak-search`, `crates/brainiak-retrieval`, `crates/brainiak-memory`, `crates/brainiak-mcp`, `crates/brainiak-models`, `crates/brainiak-storage`, `crates/brainiak-gateway`, `crates/brainiak-ast`.
- Local evidence includes source inspection, existing audits, MCP tool tests, workspace health checks, and the Criterion benchmark in `crates/brainiak-bench`.
- Official health-check evidence previously recorded: 1,455 Rust tests and 62 dashboard tests passed; Clippy, TypeScript, and Biome passed.
- Real MCP workload recorded in `audits/mcp-tools-test-plan.md`: 1,467 indexed files, 13,059 symbols, `prepare_context_pack` at 346 ms, and `search_workspace` at 2,655 ms after a previous 21,147 ms regression was fixed.
- Local Criterion run on 2026-08-26: BM25 over five documents approximately 380 microseconds per call; 384-dimensional cosine primitive approximately 0.62 nanoseconds in the microbenchmark.

**[NOTE]**
The microbenchmark measures primitives, not an end-to-end request. The real MCP measurements include file access, index state, memory queries, policy checks, serialization, and optional embedding work.

---

## 3. Current Capability Matrix

**[SPEC]**

| Capability                     | Current state                                                                        | Classification                                                |
| ------------------------------ | ------------------------------------------------------------------------------------ | ------------------------------------------------------------- |
| File metadata and hashing      | `IndexOutput` stores paths, hashes, size, language, test flag                        | Active baseline                                               |
| Symbol and import extraction   | Regex-based extraction plus symbol hash index and import graph                       | Active baseline                                               |
| AST parsing                    | Tree-sitter-backed AST registry for multiple languages                               | Active for AST tools/snippet boundaries                       |
| Incremental file update        | `update_index_for_file` exists                                                       | Library capability; lifecycle integration incomplete          |
| File watcher                   | `notify::RecommendedWatcher`, 500 ms debounce, poll fallback                         | Active library capability; end-to-end cache wiring incomplete |
| Binary index snapshot          | `bincode` save/load                                                                  | Active                                                        |
| Index delta                    | `save_index_delta` and `load_index_with_delta`                                       | Active API; not the default MCP cache load path               |
| Sharding                       | `ShardIndex` with configurable file limit                                            | Available component; not default index path                   |
| Lexical retrieval              | BM25 with multilingual tokenization                                                  | Active                                                        |
| Hybrid retrieval               | BM25 plus feature-hashing vectors and RRF                                            | Active when embeddings are present                            |
| Learned code embeddings        | Remote provider path exists; file index can use configured flag                      | Partially active                                              |
| Local embeddings               | Python `sentence-transformers` subprocess fallback                                   | Available, operationally expensive                            |
| ANN                            | `fast-hnsw` wrapper                                                                  | Active in selected paths but rebuilt per semantic query       |
| Memory retrieval               | SQLite episodes/facts/events, BM25 and optional cosine/RRF                           | Active, bounded to recent rows in hybrid search               |
| Persistent embedding cache     | L1 memory plus SQLite fallback                                                       | Active, but opens connections on cache fallback               |
| FTS5                           | Event and audit FTS tables with triggers                                             | Active for those tables                                       |
| Context budget                 | Per-request and per-component deterministic budgets                                  | Active                                                        |
| Confidence/delegation          | Context pack reports confidence and next actions                                     | Active but not calibrated on labeled data                     |
| Graph retrieval                | Typed conversation graph retriever and workspace graph data                          | Active in separate paths; wiring varies by entry point        |
| Structural edits               | `outline_module`, `replace_ast_node`, `insert_class_method`                          | Active MCP tools                                              |
| Safe patch workflow            | Preview, staging, health checks, approval, apply                                     | Active                                                        |
| Compiler diagnostics           | `parse_compiler_output` and health-check flow                                        | Active tool surface; structured coverage should be expanded   |
| Provider routing/failover      | Gateway aliases, routing, retry, timeout, fallback                                   | Active, with some storage/policy TODOs                        |
| Model capability catalog       | No role/capability manifest or user-facing local model catalog                       | Planned                                                       |
| User-selected model stacks     | No independent embedding/reranker/generation bindings or resident-stack policy       | Planned                                                       |
| Model installation lifecycle   | No verified download, atomic install, provider registration, or load/unload registry | Planned                                                       |
| Hardware-aware recommendations | No unified CPU/GPU/NPU profiler or resource-budget admission policy                  | Planned                                                       |

---

## 4. Embedding Readiness Assessment

### 4.1 Existing API path

**[SPEC]**

- `crates/brainiak-models/src/lib.rs` defines `EmbeddingRequest`, `EmbeddingResponse`, and `ModelClient::embed`.
- `OpenAiCompatibleClient::embed` posts `{ "model": ..., "input": [...] }` to `embed_path`, defaulting to `/embeddings`.
- The response parser consumes the OpenAI shape `data[].embedding` and optional `usage`.
- `RemoteModelProviderConfig` includes `embed_path`, provider kind, base URL, secret reference, TLS options, and extra headers.
- `brainiak-api` exposes `POST /api/v1/embedding/configure` with `provider_id` and `model`.
- The selected provider and embedding model are persisted in SQLite `app_config`.
- `POST /api/v1/memory/{workspace_id}/embed` resolves the provider, embeds episodes in batches of 32, and stores vectors and model names in SQLite.
- `try_embed_query` checks an embedding cache, then the configured remote provider, then the local pipeline, and finally falls back to BM25 when no embedding is available.
- Memory embeddings are stored in `memory_episodes`, `memory_facts`, and related event tables as BLOBs with an `embedding_model` column.

### 4.2 Remote provider usage

**[SPEC]**
The current remote path is ready for any provider that exposes the OpenAI-compatible embedding contract. Examples:

```json
{
  "id": "local-embedding-service",
  "kind": "openai_compatible",
  "base_url": "http://127.0.0.1:8080/v1",
  "embed_path": "/embeddings",
  "chat_path": "/chat/completions",
  "models_path": "/models",
  "default_model": "Qwen/Qwen3-Embedding-0.6B"
}
```

Recommended remote configuration flow:

1. Register a provider through `POST /api/v1/providers` or `brainiak model add`.
2. Use a secret reference such as `env:EMBEDDING_API_KEY`; do not store the raw key in provider configuration.
3. Configure the provider/model through `POST /api/v1/embedding/configure`.
4. Run `POST /api/v1/memory/{workspace_id}/embed` for memory rows.
5. Rebuild file/symbol embeddings with `BRAINIAK_EMBED_INDEX=true` after the provider-aware index pipeline is connected.
6. Query through `prepare_context_pack`, `search_workspace`, or memory search.

### 4.3 Ollama and TEI compatibility

**[SPEC]**

- Ollama's native endpoint is `POST /api/embed` and returns `embeddings` directly; its vectors are L2-normalized.
- Ollama also documents OpenAI compatibility through `/v1/embeddings`.
- TEI exposes `/embed`, `/v1/embeddings`, batching, reranking, Prometheus metrics, and tracing.
- Therefore the existing Brainiak client can use Ollama or TEI through their OpenAI-compatible endpoints without a new protocol adapter, provided the base URL and path are configured correctly.
- Native adapters are still desirable for provider-specific options such as Ollama `keep_alive`, TEI reranking, Qwen instructions, output dimensions, and model health metadata.

### 4.4 Local model options

**[SPEC]**

| Model/service                | Recommended role                   | Relevant facts                                                                                                      | Decision                                       |
| ---------------------------- | ---------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------- |
| Qwen3-Embedding-0.6B         | First local baseline               | 0.6B parameters, 32K context, up to 1,024 dimensions, 100+ languages, code retrieval support, Apache-2.0 model card | Preferred default for local evaluation         |
| BGE-M3                       | Multilingual and hybrid experiment | 1,024 dimensions, 8,192 tokens, dense/sparse/ColBERT-style modes, MIT                                               | Strong second baseline                         |
| Voyage `voyage-code-4`       | Hosted quality baseline            | 32K context, flexible dimensions, code retrieval/coding-agent focus                                                 | Optional remote quality reference              |
| Jina v5 text/omni family     | Future edge/multimodal research    | Current vendor materials describe compact models, Matryoshka dimensions, long context, and GGUF/MLX options         | Evaluate licensing and task fit first          |
| Ollama                       | Desktop local serving              | Simple local lifecycle, batch embedding endpoint, normalized vectors                                                | Best low-friction developer setup              |
| TEI                          | Dedicated local service            | Dynamic batching, optimized inference, `/embed`, `/v1/embeddings`, `/rerank`, metrics                               | Best service boundary for sustained throughput |
| Python sentence-transformers | Transitional fallback              | Already available through `LocalEmbeddingPipeline`; process/model lifecycle adds latency and operational dependency | Keep for development, replace as default       |

**[BUG] Local file search does not yet use the configured learned embedding provider**

- Symptom: `search_workspace` invokes `brainiak_indexer::embed`, a deterministic 384-dimensional feature-hashing function, for file/symbol semantic search. The provider-aware `try_embed_query` path is used by context and memory flows, not uniformly by file indexing/search.
- Cause: file/symbol embedding generation is controlled by `BRAINIAK_EMBED_INDEX` and uses the indexer's local `embed()` function; provider metadata and vector dimensions are not part of the index generation contract.
- Fix: introduce a provider-neutral `EmbeddingEngine`, use it for both document and query vectors, persist an embedding manifest, reject dimension/model mismatches, and retain feature hashing only as an explicit offline fallback.

**[BUG] The local pipeline is not a production-quality long-lived worker**

- Symptom: local embedding fallback uses a Python subprocess and may initialize the model for a batch/request lifecycle.
- Cause: `LocalEmbeddingPipeline` remains an explicit compatibility path for environments that cannot use the native ONNX runtime; native ONNX embedding is now available behind the optional `brainiak-local-models` feature pack.
- Fix: prefer Ollama/TEI for local serving, or implement a long-lived Rust worker with model preload, bounded batching, cancellation, and a concurrency limit. Keep Python behind an explicit development mode.

### 4.5 Required embedding manifest

**[SPEC]**
Every vector generation must be identified by:

- provider ID and provider kind;
- model ID and model revision/digest;
- embedding dimension and data type;
- distance metric and normalization policy;
- query/document instruction template;
- chunking and AST extraction revision;
- source content hash;
- workspace/project ID;
- index generation and creation timestamp.

Vectors from incompatible manifests must never be fused or queried together. A model, dimension, normalization, or chunker change creates a new generation and triggers re-embedding.

The manifest must also record the model capability used for the vector, the role binding that selected it, and the runtime/execution provider. A reranker or generator must never be represented as an embedding-compatible model merely because it belongs to the same model family.

## 5. Model Catalog, Capabilities, and User-Selected Stacks

### 5.1 Capability taxonomy

**[SPEC]**
Every catalog entry must declare one or more capabilities. The UI and API must expose these capabilities as first-class fields rather than inferring them from the model name.

| Capability      | Input/output contract                                        | Typical Brainiak use                                            | What it does not provide                                              |
| --------------- | ------------------------------------------------------------ | --------------------------------------------------------------- | --------------------------------------------------------------------- |
| `embedding`     | Text or token batch -> fixed-size vectors                    | File, symbol, memory, and query retrieval                       | It does not generate prose or rank candidate pairs by cross-attention |
| `reranker`      | Query plus candidate text -> relevance score per candidate   | Reordering the top lexical/dense candidates                     | It does not replace the ANN embedding index                           |
| `generation`    | Prompt/messages -> generated text or structured output       | Summarization, explanation, repair suggestions, JSON extraction | It does not automatically create compatible retrieval vectors         |
| `summarization` | Documents or context pack -> concise text/structured summary | Memory consolidation and context compression                    | It is not a general embedding provider                                |
| `classifier`    | Text/context -> labels, probabilities, or decision           | Intent detection, sensitivity classification, tool selection    | It does not perform arbitrary generation                              |
| `router`        | Request/context -> selected role, model, or tool             | Cost-aware local/remote delegation                              | It does not guarantee the quality of the selected model               |

If a model supports multiple capabilities, each capability must have its own contract, quality status, resource estimate, and tests. A catalog label such as `all-in-one` is allowed only as a convenience label and must expand to the concrete capability list.

### 5.2 Model descriptor and recipe

**[SPEC]**
Separate immutable model metadata from the installation recipe. A descriptor answers what the model can do; a recipe answers how Brainiak downloads, verifies, initializes, and runs it.

```rust
pub struct ModelDescriptor {
    pub id: String,
    pub display_name: String,
    pub publisher: String,
    pub capabilities: Vec<ModelCapability>,
    pub languages: Vec<String>,
    pub supports_code: bool,
    pub parameter_count: Option<u64>,
    pub context_tokens: Option<u32>,
    pub native_dimension: Option<usize>,
    pub supported_dimensions: Vec<usize>,
    pub pooling: Option<String>,
    pub normalization: Option<String>,
    pub quantization: Option<String>,
    pub license: String,
    pub limitations: Vec<String>,
}

pub struct ModelRecipe {
    pub model_id: String,
    pub format: ModelFormat,
    pub revision: String,
    pub files: Vec<ArtifactFile>,
    pub runtime: RuntimeRequirement,
    pub execution_providers: Vec<String>,
    pub download_bytes: u64,
    pub estimated_disk_bytes: u64,
    pub estimated_ram_bytes: u64,
    pub hardware_requirements: HardwareRequirements,
    pub smoke_test: SmokeTestDefinition,
    pub sha256: String,
}
```

The descriptor/recipe must expose, at minimum:

- name, publisher, purpose, and concrete capability list;
- languages, code support, parameter count, context, dimensions, pooling, and normalization;
- quantization, format, runtime, execution provider, and hardware requirements;
- download size, installed size, estimated peak RAM, and whether estimates include the runtime/provider;
- license, attribution, privacy mode, offline behavior, and redistribution restrictions;
- known limitations, unsupported operations, failure modes, and fallback behavior;
- pinned repository revision, artifact paths, SHA-256 hashes, ETag, and catalog revision;
- upstream testing status, Brainiak smoke-test status, benchmark status, and device certification status.

Catalog data is signed or served from a repository revision pinned by the application. Remote model cards are evidence for authoring catalog entries, not runtime configuration supplied directly by an untrusted repository.

### 5.3 Role bindings and resident stacks

**[SPEC]**
Create an explicit role binding for each configured Brainiak capability:

```rust
pub struct RoleBinding {
    pub role: BrainiakRole,
    pub model_id: String,
    pub enabled: bool,
    pub load_policy: LoadPolicy,
    pub execution_policy: ExecutionPolicy,
    pub resource_budget: ResourceBudget,
}

pub enum LoadPolicy {
    OnDemand,
    KeepWarm,
    AlwaysLoaded,
}

pub enum BrainiakRole {
    Embedding,
    Reranker,
    Summarizer,
    Classifier,
    Router,
    Generation,
}
```

`AlwaysLoaded` means that the model is loaded after explicit stack activation and remains resident until the user disables the stack, the resource budget is exceeded, or the runtime reports a fatal device error. It does not mean that the model is loaded during application startup without consent.

The `ModelStackManager` must:

1. Validate that every role is supported by the selected model.
2. Validate dimensions, tokenizer, runtime, provider, device, and license requirements.
3. Compute the aggregate disk, RAM, provider, and power cost of the stack.
4. Refuse activation when the user budget or hardware constraints are exceeded.
5. Load resident roles in a deterministic order and report per-model progress.
6. Keep role-specific sessions so an embedding model cannot accidentally serve a reranker request.
7. Evict `OnDemand` models before `KeepWarm` models when memory pressure occurs.
8. Preserve the configured binding while unloading the runtime session.

The default resource-saving policy may keep one model loaded. A user-selected low-latency stack may keep two or more models resident when the aggregate budget permits it. The number is a policy decision, not a hidden global assumption.

### 5.4 Recommended presets

**[SPEC]**
Presets are starting points, not automatic deployments. Selecting a preset must show the exact models, capabilities, download size, estimated RAM, hardware/provider requirements, privacy behavior, and limitations before activation.

| Preset                  | Resident roles                             | On-demand roles                                                   | Pros                                                                        | Cons                                                                                                                |
| ----------------------- | ------------------------------------------ | ----------------------------------------------------------------- | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| `Remote only`           | None locally                               | None locally                                                      | Zero local model disk/RAM; easy updates; highest provider choice            | Network dependency, provider cost, latency, proprietary text may leave the machine                                  |
| `Minimal local`         | Small `embedding` model such as Model2Vec  | `reranker`, summarizer, generation                                | Small download and very low RAM; fast startup; useful offline baseline      | Lower contextual quality; 256D space is separate; no resident reranker                                              |
| `Balanced local`        | Qwen3 OpenVINO INT8 `embedding`            | Code-aware `reranker`; Windows AI summarizer or remote generation | Good multilingual/code retrieval, NPU/CPU/GPU options, reasonable disk cost | First compilation can be slow; reranker latency appears on hard queries; NPU compatibility must be tested           |
| `Low latency retrieval` | Qwen3 `embedding` plus tested `reranker`   | Summarizer/generation                                             | Fast repeated searches and fewer cold starts; stronger candidate ordering   | Higher RAM and power use; two runtimes may compete for CPU/GPU/NPU; resident stack must fit the user's budget       |
| `NPU balanced`          | Qwen3 OpenVINO `embedding` on `NPU`        | Reranker on CPU/GPU; Windows AI generation on demand              | Uses idle Intel NPU for sustained indexing and reduces CPU pressure         | Provider-specific graph support; compilation/cache is device and driver dependent; not every role benefits from NPU |
| `Private local`         | User-selected local embedding and reranker | Local summarizer/generation if available                          | Keeps repository content local and works offline                            | More disk/RAM, model updates are the user's responsibility, quality varies by task                                  |
| `Custom`                | Any explicitly selected roles              | Any explicitly selected roles                                     | Full control over cost, privacy, quality, and residency                     | User must understand compatibility and resource trade-offs                                                          |

The first recommended configuration for an Intel Core Ultra workstation is `NPU balanced`: Qwen3 OpenVINO INT8 for `embedding`, a separately tested reranker on demand, and Windows AI or an OpenAI-compatible provider for generation. The `Low latency retrieval` preset can promote the reranker to `AlwaysLoaded` after a successful RAM and latency preflight.

### 5.5 Lifecycle and consent

**[SPEC]**
The model lifecycle is:

```text
catalog available
  -> user selects role or preset
  -> show capabilities, license, privacy, disk/RAM/power cost, and limitations
  -> explicit consent for each download/provider/runtime
  -> resumable download to a temporary directory
  -> hash, revision, and signature verification
  -> atomic installation
  -> tokenizer/runtime/provider validation
  -> smoke test on the selected device
  -> installed and verified
  -> user enables the role binding
  -> user activates the stack
  -> load resident roles or keep on-demand
  -> loaded and active for the declared role
  -> unload, disable, update, or remove
```

The states must be persisted independently:

```text
catalog_available
downloaded
verified
installed
enabled
stack_active
loaded
active_for_role
always_loaded
failed
```

No automatic download or model loading is permitted during startup, indexing, or a first request unless the user has previously activated a binding with an explicit `on-demand download` policy. A missing model must return an actionable status with an install/enable action, not silently download it.

### 5.6 Model management architecture

**[SPEC]**
Implement the following components, with dependencies pointing toward framework-free contracts:

| Component              | Responsibility                                                                                     |
| ---------------------- | -------------------------------------------------------------------------------------------------- |
| `ModelCatalog`         | Reads the pinned catalog, validates schema/signatures, exposes descriptors and recipes             |
| `HardwareProfiler`     | Detects CPU, RAM, GPU, NPU, driver, OS, runtime, and available execution providers                 |
| `RecommendationEngine` | Filters incompatible recipes and scores quality, privacy, resource, and hardware fit               |
| `ModelInstaller`       | Requests consent, downloads resumably, verifies hashes, installs atomically, and removes artifacts |
| `ModelRegistry`        | Persists installed files, revisions, statuses, licenses, failures, and benchmark results           |
| `RuntimeManager`       | Registers providers, creates/destroys sessions, enforces concurrency, and reports health           |
| `ModelStackManager`    | Applies role bindings, resource budgets, resident policies, load order, and eviction               |
| `IndexManager`         | Owns vector-space manifests, indexing jobs, ANN generations, and model-role compatibility          |
| `ModelClient`          | Preserves the existing provider-neutral request contract for remote and local adapters             |

The core contracts belong in `brainiak-models`. Runtime adapters should live in a new optional crate such as `brainiak-local-models` or `brainiak-inference`:

```text
brainiak-models
  -> descriptors, capabilities, role contracts, manifests, provider-neutral traits

brainiak-local-models
  -> installer, registry, stack manager, runtime adapters, hardware policy

optional adapters
  -> tokenizers + ort + ONNX Runtime
  -> OpenVINO/Windows ML
  -> llama.cpp sidecar
  -> Windows AI language model adapter
```

Use feature flags so the base binary does not contain every heavy runtime:

```toml
[features]
default = ["remote"]
remote = []
onnx = ["dep:ort", "dep:tokenizers"]
openvino = ["onnx"]
llama-cpp = []
windows-ai = []
```

The application should ship the catalog and lightweight management code, while runtime binaries, execution providers, and model weights remain optional feature packs.

### 5.7 User-facing API and dashboard

**[SPEC]**
Add API resources for discovery, explicit installation, role binding, and stack activation:

```text
GET    /api/v1/models/catalog
GET    /api/v1/models/catalog/{model_id}
GET    /api/v1/models/installed
GET    /api/v1/models/recommendations
GET    /api/v1/model-stacks
POST   /api/v1/model-stacks/preview
POST   /api/v1/model-stacks/activate
POST   /api/v1/model-stacks/deactivate
POST   /api/v1/models/{model_id}/install
POST   /api/v1/models/{model_id}/enable
POST   /api/v1/models/{model_id}/disable
POST   /api/v1/models/{model_id}/load
POST   /api/v1/models/{model_id}/unload
POST   /api/v1/models/{model_id}/benchmark
DELETE /api/v1/models/{model_id}
```

The dashboard must show, for every model:

- capability badges and role compatibility;
- installed, verified, enabled, loaded, active, and failed states separately;
- download, installed, estimated peak RAM, and expected power cost;
- runtime, execution provider, hardware requirements, languages, dimensions, context, pooling, and normalization;
- license, privacy mode, limitations, known failures, and test status;
- current stack placement and whether the role is `OnDemand`, `KeepWarm`, or `AlwaysLoaded`;
- a preflight result before activation and live progress for download, compile, load, unload, and benchmark;
- clear actions to install, enable, activate, unload, disable, update, or remove.

The API must return a stable machine-readable status. Tauri events or SSE may publish progress, but the persisted registry remains the source of truth after a restart.

### 5.8 Runtime choices and NPU policy

**[SPEC]**

- Use `tokenizers` plus `ort` for the first native Rust ONNX path.
- Use OpenVINO or Windows ML only for recipes that explicitly declare support and pass a device smoke test.
- Use Qwen3 OpenVINO INT8 as the first NPU embedding candidate; do not claim NPU support for a reranker or generator without a separate test.
- Query the Windows ML execution-provider catalog before installation. Install only the provider selected by the user or required by an activated preset.
- Prefer an explicit policy such as `AUTO:NPU,GPU,CPU` only when fallback order is displayed and accepted by the user.
- Cache compiled models by model revision, quantization, provider, provider version, driver, device, shape, and vector-space configuration.
- Keep `llama.cpp`/GGUF as a sidecar adapter initially, bound to loopback, with bounded concurrency and idle sleep/unload.
- Keep Phi Silica/Aion behind a Windows AI adapter and do not present it as currently available until `GetReadyState()` and a Brainiak smoke test succeed on the target installation.

**[BUG] Runtime availability can be mistaken for model executability**

- Symptom: an execution provider reports `available` but the selected model fails during compilation or falls back silently to CPU.
- Cause: provider discovery does not prove that every model operator, shape, quantization, tokenizer, or driver combination is supported.
- Fix: require provider/model/device preflight, record the actual selected provider, fail loudly on unexpected fallback when the user requested NPU, and expose the fallback in the active stack status.

### 5.9 Security and privacy for model packs

**[SPEC]**

- Pin every model and runtime artifact to a catalog revision and SHA-256 digest.
- Use resumable downloads, temporary files, atomic rename, free-space checks, and cancellation.
- Verify license acceptance before download and store the accepted license revision.
- Never execute repository scripts, model hooks, or arbitrary post-install code.
- Keep API keys in secret references; never include them in model recipes, logs, context packs, or benchmark artifacts.
- Bind local sidecars to loopback and authenticate requests when the desktop process boundary requires it.
- Record model, revision, capability, role, provider, device, and privacy mode in telemetry without recording repository content.
- Permit offline installation from a user-selected verified artifact when policy allows it.
- Make remote versus local data flow visible before role activation.

### 5.10 Model and stack test levels

**[SPEC]**
Use explicit test labels rather than a single `tested` boolean:

| Level                    | Meaning                                                                                              |
| ------------------------ | ---------------------------------------------------------------------------------------------------- |
| `upstream_tested`        | The publisher reports tests, but Brainiak has not reproduced them                                    |
| `brainiak_smoke_tested`  | Tokenization, load, one valid request, output shape, finite values, and unload pass                  |
| `brainiak_benchmarked`   | Retrieval/reranking/generation quality and resource metrics are recorded on Brainiak workloads       |
| `device_certified`       | The exact OS, driver, device, runtime, provider, and recipe pass the certification matrix            |
| `production_recommended` | Quality, failure handling, privacy, resource budget, and update/rollback behavior pass release gates |

Required stack tests include:

- capability-to-role validation, including rejection of invalid embedding/reranker bindings;
- no-download and no-load tests before explicit consent;
- install interruption, hash failure, disk-full, cancellation, retry, and atomic recovery;
- load/unload/keep-warm/always-loaded behavior and memory-budget admission;
- two-resident-model tests for embedding plus reranker, including eviction and failure recovery;
- actual-provider tests proving NPU/GPU/CPU selection and visible fallback;
- vector-space isolation across model, dimension, pooling, normalization, revision, and role;
- cold-start, warm latency, throughput, peak RSS, disk, power, NPU utilization, and provider-fallback metrics;
- benchmark comparison of embedding-only versus embedding-plus-reranker retrieval quality and latency.

### 5.11 Persistence schema and progress events

**[SPEC]**
Persist model management separately from provider configuration and vector data. A migration should add tables equivalent to:

```text
model_catalog_revisions
  catalog_revision, source, signature, fetched_at, status

model_descriptors
  model_id, descriptor_revision, capabilities, languages, license, limitations

model_recipes
  recipe_id, model_id, revision, format, runtime, provider, hashes,
  download_bytes, disk_bytes, ram_bytes, hardware_requirements, status

model_artifacts
  recipe_id, path, sha256, size_bytes, local_path, verification_status

installed_models
  model_id, recipe_id, install_path, installed_revision, verified_at,
  enabled, failure_code, failure_detail

model_role_bindings
  role, model_id, load_policy, execution_policy, resource_budget, enabled

model_stacks
  stack_id, name, preset_or_custom, aggregate_budget, active, activated_at

model_stack_members
  stack_id, role, model_id, load_policy, load_order, resident_status

model_runtime_sessions
  model_id, role, provider, device, loaded_at, last_used_at,
  memory_bytes, status, unload_reason

model_benchmarks
  model_id, recipe_id, role, device, provider, benchmark_revision,
  latency, throughput, peak_rss, power, quality_metrics, status
```

Use foreign keys and unique constraints for model/revision/recipe identity. Store structured capability and budget fields as JSON only when the schema must remain forward-compatible; fields used for filtering, compatibility, and status queries should be normalized and indexed.

All mutating operations must be idempotent by request ID. Installation and activation must use a state machine transaction so a restart cannot report a model as active when its artifact verification or runtime session failed.

Publish progress events with stable names:

```text
model.install.started
model.install.progress
model.install.verified
model.install.failed
model.stack.previewed
model.stack.activation.started
model.stack.activation.progress
model.stack.activated
model.stack.activation.failed
model.runtime.loaded
model.runtime.unloaded
model.runtime.fallback
model.benchmark.completed
```

Each event includes request ID, model/recipe ID, role, stack ID, percentage when known, bytes, device, provider, status, and an actionable error code. Event payloads must not include model secrets or repository text.

### 5.12 Implementation dependency order

**[SPEC]**
Implement model management in this order:

```text
contracts and schema
  -> catalog validation
  -> hardware profiling
  -> recommendation preview
  -> consent and secure installation
  -> load/unload runtime abstraction
  -> role bindings and stack activation
  -> resident embedding plus reranker
  -> provider/device certification
  -> indexing and retrieval integration
  -> dashboard, CLI, and REST polish
```

Do not connect a model to production indexing before its capability contract, vector-space manifest, smoke test, unload path, and failure behavior are implemented. Do not expose `AlwaysLoaded` in the UI before memory-budget admission and explicit deactivation work end to end.

---

## 6. Retrieval and Context Plan

### 6.1 Keep hybrid retrieval as the default

**[SPEC]**

- Keep BM25 for exact identifiers, paths, API names, error strings, and configuration keys.
- Keep dense retrieval for conceptual queries and paraphrases.
- Keep RRF as the first fusion method because it avoids score calibration across channels.
- Keep `c=60` as the baseline, but tune it on a labeled code task set rather than treating it as a universal optimum.
- Retrieve a broad candidate pool, then apply graph expansion and optional reranking only to the candidate set.

**[NOTE]**
BGE-M3's model card explicitly recommends hybrid retrieval plus reranking and notes that BM25 remains competitive for long documents. Elastic documents the same BM25 plus dense/RRF pattern with rank constant 60 as a default. This supports the current direction but not the current fixed weights as universally optimal.

### 6.2 Candidate and reranker policy

**[SPEC]**
Recommended query stages:

1. Cheap path: exact symbol/path lookup, cached BM25, and project filter.
2. Dense path: query embedding against a persistent ANN index when lexical confidence is low or task semantics are broad.
3. Graph path: expand imports, references, implementations, tests, configuration, and directly related memory nodes.
4. Reranking path: rerank the top 50-100 candidates with a code-aware cross-encoder only when needed.
5. Context path: select snippets by relevance, evidence, diversity, security policy, and token budget.

Selective retrieval is preferred over always invoking every expensive stage. The Repoformer paper reports up to 70% inference speedup from skipping unnecessary retrieval without harming task performance in its evaluation setting.

### 6.3 Context pack contract

**[SPEC]**
`prepare_context_pack` should remain the primary agent entry point and return:

- task and workspace identity;
- index generation and freshness state;
- ranked files and snippets;
- exact symbol definitions and references;
- import/call/test graph edges;
- prior decisions and memory evidence;
- policy notes and excluded items;
- confidence with calibration metadata;
- token estimate, effective budget, and dropped items;
- suggested next tool calls;
- provenance for every included item.

The pack should be ordered so the highest-confidence direct evidence is at the beginning and end, with supporting material in the middle. This responds to the position sensitivity documented in _Lost in the Middle_.

### 6.4 Confidence must become calibrated

**[BUG] Confidence is currently heuristic rather than probabilistic**

- Symptom: context confidence is derived from the fraction of scored files and receives a fixed embedding bonus of 0.15.
- Cause: there is no labeled dataset connecting the confidence number to successful localization or patch outcomes.
- Fix: collect query-to-relevant-file judgments from historical tasks, fit calibration on a time-split validation set, report confidence intervals, and use confidence margins/disagreement between retrieval channels as escalation signals.

**[SPEC]**
Do not call a pack "complete" solely because embeddings exist. A complete pack should require adequate recall, evidence diversity, project-scope correctness, freshness, and a score margin above the next candidate.

---

## 7. Indexing, Reindexing, and ANN Plan

### 7.1 Real-time lifecycle

**[SPEC]**
The intended lifecycle is:

```text
filesystem event
  -> debounce/coalesce paths
  -> update_index_for_file
  -> update symbol/import/test records
  -> compute changed embeddings asynchronously
  -> persist atomic index delta
  -> invalidate index/BM25/KV caches
  -> update graph and affected ANN shard
  -> publish index revision/freshness
```

### 7.2 Current integration gap

**[BUG] Watcher, delta, and MCP cache are not one proven end-to-end pipeline**

- Symptom: `start_watching`, `update_index_for_file`, delta persistence, and cache invalidation exist in separate modules, while the default MCP cache loads the binary base index and the API has a separate delta-aware loader.
- Cause: no single workspace index manager owns the watcher, mutable index state, delta persistence, cache publication, graph update, and embedding jobs.
- Fix: create a workspace-scoped `IndexManager` with one authoritative revision. It owns the watcher guard, current `Arc<IndexOutput>`, changed-file queue, delta writer, cache invalidation, and health state. MCP, REST, and CLI all read through this manager.

**[SPEC]**

- Use `notify::RecommendedWatcher` on Windows and other native platforms.
- Keep the poll fallback for network filesystems and unreliable event sources.
- Coalesce editor save sequences by path and debounce at 250-750 ms based on measured behavior.
- After a burst, reconcile changed paths against file hashes so missed or duplicated events cannot permanently corrupt the index.
- Publish `index_revision`, `last_event_at`, `last_success_at`, `pending_files`, and `stale_reason`.

### 7.3 Persistent ANN design

**[SPEC]**

- Use exact linear search for small collections where index construction is not amortized.
- Use one persistent ANN index per workspace, vector kind, embedding manifest, and shard for larger collections.
- Build or compact ANN data off the query path.
- Apply additions and updates incrementally when supported; mark deletions with tombstones and compact periodically.
- Keep exact search as a correctness baseline and periodically sample ANN recall against it.
- Persist the graph and metadata atomically with a generation pointer.

**[NOTE]**
The HNSW paper provides logarithmic-style scaling through hierarchical navigable graphs, but index construction, memory, deletion, filtering, and update behavior remain operational concerns. Faiss guidance explicitly says flat search is preferable when there are few searches because index-build cost is not amortized. Qdrant documentation likewise treats HNSW rebuilds as resource-intensive and recommends payload indexes before ingestion for filtered search.

**[SPEC] Recommended implementation order**

1. Keep `fast-hnsw` for the first persistent in-process experiment if its serialization/update behavior is sufficient.
2. Evaluate `hnsw_rs` because its documentation exposes graph dump/reload and memory-mapped data support.
3. Use Qdrant only when filtering, multi-process access, multi-tenant scale, or operational features justify an external service.
4. Do not add Faiss as the primary Rust dependency unless a deployment boundary for native C++ bindings is acceptable.

### 7.4 Sharding and scale thresholds

**[SPEC]**

- Keep single-index mode for small workspaces.
- Enable shards based on measured file/vector count and memory pressure, not a fixed arbitrary threshold.
- Prefer project or directory locality to reduce cross-shard fan-out.
- Query shards in parallel with a bounded concurrency limit and merge top-k results.
- Rebuild only affected shards after file changes.
- Record shard-level latency, recall, pending updates, and memory usage.

---

## 8. SQLite, FTS5, Cache, and Concurrency Plan

### 8.1 Keep current SQLite improvements

**[SPEC]**
`Storage::open` now applies WAL, `synchronous=NORMAL`, 64 MiB cache, memory temp storage, 256 MiB mmap, busy timeout, WAL autocheckpoint, foreign keys, and `PRAGMA optimize`. Hot workspace/memory/project/graph indexes are present. These changes align with SQLite's documented WAL behavior.

### 8.2 Add persistent full-text retrieval where appropriate

**[SPEC]**

- Use SQLite FTS5 for memory events, episodes, facts, audit detail, paths, symbols, and searchable summaries where document-level lexical retrieval is needed.
- Use external-content or contentless tables only with triggers or an explicit index-maintenance transaction.
- Use `ORDER BY rank`, `bm25()`, `snippet()`, and `highlight()` where useful.
- Run incremental merge/optimize maintenance during idle periods.
- Use a custom tokenizer only after measuring identifier and multilingual recall; preserve underscores, hyphens, namespaces, and case-sensitive code tokens where needed.
- Keep the current Rust BM25 implementation as a fallback and benchmark comparator during migration.

**[NOTE]**
SQLite's FTS5 documentation states that FTS5 maintains an inverted index, supports ranked queries, snippets, prefix/phrase/NEAR queries, and incremental segment merges. It also warns that external-content tables must remain synchronized with their source tables.

### 8.3 Connection and async plan

**[BUG] Blocking storage remains on async request paths**

- Symptom: gateway and API paths use synchronous SQLite APIs, `std::sync::Mutex`, and repeated connection opens in memory/cache helpers.
- Cause: rusqlite connections are not async and several abstractions predate a unified storage manager.
- Fix: route finite blocking database work through bounded `spawn_blocking` tasks or a dedicated storage worker; use a real connection pool or a controlled read/write connection design; keep transactions short; never hold a synchronous mutex across unrelated awaits.

**[SPEC]**

- Use `spawn_blocking` for bounded I/O/CPU work; use dedicated threads/workers for long-lived watchers and queues.
- Bound concurrent embedding and indexing jobs with semaphores.
- Batch graph node/edge writes in one transaction.
- Use prepared statements and transaction-scoped batches for vector persistence.
- Monitor WAL size and checkpoint latency.
- Verify the bundled SQLite version is at least 3.51.3 or includes the relevant WAL-reset fix before multi-connection WAL deployment.

### 8.4 Cache hierarchy

**[SPEC]**

- L1: in-process immutable index snapshot and bounded result/content cache.
- L2: SQLite-derived cache with generation and content-hash keys.
- L3: optional distributed cache only for multi-process or multi-host deployments.
- Every cache key must include workspace, project scope, index generation, embedding manifest, query, and tool parameters where relevant.
- Invalidate by generation rather than attempting unsafe key-by-key guesses.
- Expose hit ratio, miss ratio, eviction, stale reads, and rebuild duration.

---

## 9. Code Intelligence and Structural Editing Plan

### 9.1 Use AST for edits, graph/LSP for navigation

**[SPEC]**

- Keep Tree-sitter for fast incremental parsing, outlines, snippet boundaries, and syntax-aware transformations.
- Keep regex/indexed metadata as a fast degraded mode.
- Add language-server or SCIP-backed definitions, references, implementations, and type relationships where exact compiler semantics matter.
- Do not replace all retrieval with embeddings; code identifiers and type edges are deterministic evidence.

**[NOTE]**
Tree-sitter is designed for incremental parsing on every keystroke and robust recovery from syntax errors. LSP standardizes language features such as go-to-definition and references. SCIP provides a language-agnostic index format and has active indexers for Rust, TypeScript/JavaScript, Python, Java/Kotlin, C/C++, C#, Ruby, Dart, and PHP.

### 9.2 Structural edit contract

**[SPEC]**
Every AST edit should return:

- selected node identity and source range;
- old content hash;
- new content hash;
- language/parser version;
- formatting status;
- syntax validation status;
- affected symbols/imports/tests;
- preview/staging ID;
- recommended health checks.

Apply edits with optimistic concurrency: reject when the source content hash changed since preview unless the caller explicitly refreshes the plan.

### 9.3 Compiler feedback

**[SPEC]**
`run_health_checks` and `parse_compiler_output` should normalize diagnostics to:

```json
{
  "status": "failed",
  "diagnostics": [
    {
      "file": "src/auth.ts",
      "line": 56,
      "column": 12,
      "severity": "error",
      "code": "TS2339",
      "message": "Property does not exist",
      "source": "tsc"
    }
  ],
  "summary": { "errors": 1, "warnings": 0 }
}
```

Preserve raw output behind an explicit diagnostic artifact, but send the agent the normalized result by default. This supports a bounded repair loop without flooding context with ANSI logs.

---

## 10. Agent Architecture and Tool Policy

**[SPEC]**

- Keep the modular roles `ContextLibrarian`, `ErrorLogSummarizer`, `PatchReviewer`, and `SafeCoder`.
- Give each role a narrow tool allowlist, context budget, maximum steps, and approval policy.
- Make tool outputs machine-readable first and human-readable second.
- Prefer deterministic tools for localization, validation, and edits; use LLMs for ambiguity resolution, synthesis, and reranking.
- Record every tool call, context generation, index revision, model, token usage, policy decision, and final validation result.
- Use the existing preview/staging/health-check flow as the write boundary.

**[NOTE]**
SWE-agent demonstrates that the interface between an agent and its environment materially affects coding performance. MASAI supports modular specialized agents to avoid unnecessarily long trajectories. Agentless shows that a simple localization, repair, and validation decomposition can be competitive and cheaper than unconstrained autonomy. The practical conclusion is to keep the control plane structured and let complexity be conditional on task difficulty.

**[SPEC]**
The default loop should be:

```text
orient -> prepare_context_pack -> locate -> inspect targeted evidence
      -> propose preview -> validate staging -> apply with approval
      -> run checks -> parse diagnostics -> repair or finish
```

---

## 11. Evaluation and Measurement Plan

### 11.1 Retrieval metrics

**[SPEC]**
Create a time-split benchmark from real repository tasks. Each task must contain the issue/request, repository revision, expected files/functions, tests, and final patch or validated outcome.

Measure:

- file Recall@1, @5, @10, @20;
- function/symbol Recall@k;
- test Recall@k;
- MRR and nDCG;
- candidate-union recall before reranking;
- reranker recall and precision;
- graph expansion gain;
- stale-index rate;
- ANN recall against exact search;
- p50/p95/p99 latency;
- peak RSS and index size;
- embedding throughput and cost.

Use CoIR for general code retrieval comparison, but do not treat it as a substitute for repository-specific evaluation. Use SWE-bench Lite/Verified or equivalent containerized tasks for end-to-end patch success. Keep model, prompt, tool budget, timeout, and repository snapshot fixed across retrieval ablations.

### 11.2 Product metrics

**[SPEC]**
For A/B or replay evaluation, collect:

- total input/output tokens;
- number of model calls;
- number of tool calls;
- files read and bytes read;
- context-pack size;
- patch retries and rejected patches;
- tests executed and pass rate;
- time to first useful action;
- time to validated patch;
- human approval rate;
- final task success;
- cost per successful task;
- user correction rate.
- selected model stack and role bindings;
- cold-load, warm-load, and unload latency per role;
- resident model count, aggregate peak RSS, and budget admission result;
- on-demand load frequency, eviction count, and load failure rate;
- embedding-only versus embedding-plus-reranker latency and retrieval quality;
- actual execution provider, fallback count, NPU/GPU utilization, and power estimate;
- download size, installation duration, compilation duration, and update/rollback success.

### 11.3 Target gates for the first production-quality milestone

**[?]**
These are recommended acceptance targets, not current results:

| Gate                                             |                    Initial target |
| ------------------------------------------------ | --------------------------------: |
| Freshness after normal editor save               |                        p95 <= 2 s |
| Cached lexical search on 10K-file repo           |                     p95 <= 250 ms |
| Context pack without remote embedding            |                        p95 <= 1 s |
| Context pack with local embedding warm           |                        p95 <= 2 s |
| File localization Recall@10                      |     >= 0.85 on internal benchmark |
| Test localization Recall@10                      |     >= 0.80 on internal benchmark |
| ANN recall versus exact top-10                   |                           >= 0.95 |
| Failed patch rate after preview                  |                             <= 5% |
| Stale or incompatible vector generation accepted |                                 0 |
| Context budget violations                        |                                 0 |
| Secrets returned in context                      |            0 in adversarial tests |
| Invalid capability-to-role binding accepted      |                                 0 |
| Unconsented model/provider download or load      |                                 0 |
| Unexpected accelerator fallback hidden from user |                                 0 |
| Resident stack exceeds configured RAM budget     |                                 0 |
| Resident embedding plus reranker warm p95        | measure per device; target <= 2 s |
| Stack activation with verified artifacts         |        100% or actionable failure |
| Token reduction versus baseline                  |     measure; target >= 25% median |
| Successful-task cost reduction                   |     measure; target >= 15% median |

---

## 12. Prioritized Implementation Roadmap

### Phase 0 - Measurement foundation

**[SPEC]**

- Build a replayable task corpus with temporal splits and expected localization labels.
- Instrument context generation, embeddings, ANN, cache, indexing, tools, tokens, and validation.
- Add a baseline runner for native search plus an unassisted agent flow.
- Add ablation flags for BM25, feature hashing, learned dense retrieval, RRF, graph expansion, reranking, and budget profiles.

**Exit criteria:** reproducible benchmark report with p50/p95, Recall@k, tokens, calls, cost, patch success, and an embedding-only versus embedding-plus-reranker comparison.

### Phase 1 - Model contracts, catalog, and persistence

**[SPEC]**

- Add `ModelCapability`, `ModelDescriptor`, `ModelRecipe`, `RoleBinding`, `LoadPolicy`, `ExecutionPolicy`, and `ResourceBudget` to `brainiak-models`.
- Add vector-space manifest fields and migrations for catalog revisions, recipes, artifacts, installed models, role bindings, stacks, runtime sessions, and benchmarks.
- Add schema/version/signature validation for the pinned catalog.
- Add capability-to-role validation and reject unsupported combinations before installation or activation.
- Preserve OpenAI-compatible providers as a first-class remote recipe type.

**Exit criteria:** catalog entries can describe embedding, reranking, generation, summarization, classification, routing, or multiple capabilities; statuses and role bindings survive restart; incompatible vector spaces and role assignments are rejected.

### Phase 2 - Hardware profiler, recommendations, consent, and installer

**[SPEC]**

- Implement `HardwareProfiler` for CPU, RAM, GPU, NPU, OS, driver, device ID, runtime versions, and available execution providers.
- Implement `RecommendationEngine` with hard compatibility filters and explainable quality/resource/privacy scoring.
- Add `ModelInstaller` with explicit license consent, remote/local data-flow disclosure, free-space checks, resumable downloads, cancellation, SHA-256 verification, and atomic installation.
- Persist installation failures with actionable codes for hash mismatch, disk full, unsupported platform, unavailable provider, and license rejection.
- Never execute model-repository scripts or arbitrary post-install hooks.

**Exit criteria:** the user can preview a preset or custom recipe, see capabilities and all disk/RAM/provider trade-offs, explicitly approve each download, interrupt and resume installation, and recover atomically after failure. No download occurs in a no-consent test.

### Phase 3 - Runtime manager and native local embedding

**[SPEC]**

- Implement `RuntimeManager` and role-specific `EmbeddingProvider`, `RerankerProvider`, and `GenerationProvider` ports.
- Add the native `tokenizers` plus `ort` ONNX path with reusable sessions, bounded batching, cancellation, timeout, finite-output validation, pooling, normalization, and optional dimension reduction.
- Use Qwen3-Embedding-0.6B through a verified ONNX recipe as the first local embedding implementation.
- Keep the Python pipeline only as an explicit compatibility/development fallback.
- Make runtime load/unload and actual provider selection observable.

**Exit criteria:** file, symbol, memory, and query embeddings use the same provider-neutral engine; cold/warm/unload tests pass; one local session can be reused under bounded concurrency; the selected model and output manifest are validated for every vector write.

### Phase 4 - Role bindings and resident model stacks

**[SPEC]**

- Implement `ModelStackManager` with preview, aggregate resource admission, deterministic load order, role isolation, activation/deactivation, eviction, and rollback.
- Implement `OnDemand`, `KeepWarm`, and `AlwaysLoaded` semantics independently for each role.
- Support a low-latency stack with an embedding model and reranker resident simultaneously when the user budget permits it.
- Evict on-demand sessions before keep-warm sessions and report the reason for every unload.
- Keep configuration active after unload without silently reloading the model.
- Add dashboard/API state for installed, verified, enabled, stack-active, loaded, active-for-role, always-loaded, and failed.

**Exit criteria:** a user can activate a balanced stack, promote the reranker to `AlwaysLoaded`, observe both sessions as ready, execute retrieval, unload one role, and reactivate it without corrupting the other role or exceeding the configured RAM budget.

### Phase 5 - OpenVINO/NPU, Windows AI, and GGUF adapters

**[SPEC]**

- Query Windows ML execution-provider availability without installing all providers.
- Add the Qwen3 OpenVINO INT8 recipe and validate `AUTO:NPU,GPU,CPU` only when fallback order is visible and accepted.
- Cache compilation by model, revision, quantization, provider, provider version, driver, device, shape, and vector-space configuration.
- Add device certification for actual NPU use and reject silent CPU fallback when NPU was explicitly requested.
- Add a loopback `llama.cpp`/GGUF adapter with bounded concurrency, pooling configuration, idle sleep, and unload.
- Add a Windows AI adapter for Phi Silica/Aion only after `GetReadyState()` and a Brainiak smoke test pass; keep package identity/MSIX requirements isolated to Windows integration.

**Exit criteria:** the same recipe reports the actual device/provider, compilation cache survives restart, unsupported graphs produce actionable fallback errors, and Qwen3 OpenVINO INT8 has a measured CPU/GPU/NPU comparison on the target hardware.

### Phase 6 - One authoritative IndexManager and persistent ANN

**[SPEC]**

- Unify watcher, hash cache, mutable index, deltas, snapshots, graph updates, embedding queue, cache invalidation, and revision state.
- Make MCP, REST, CLI, and dashboard read the same index generation.
- Add atomic generation writes and crash recovery.
- Add event reconciliation after bursts and restart.
- Move HNSW construction out of query execution.
- Add persistent per-generation/per-shard ANN state.
- Implement update/tombstone/compaction behavior.
- Add broad candidate retrieval, graph expansion, and top-50/top-100 reranking.
- Calibrate confidence and delegation.

**Exit criteria:** edit a source file, observe a new index revision, search the new symbol, retrieve the changed file in a context pack, use the configured embedding role, and verify old cache/vector generations are not returned. ANN recall, build time, update time, memory, and p95 latency beat the exact baseline for the target scale without silent stale results.

### Phase 7 - FTS5 and storage worker

**[SPEC]**

- Migrate memory/audit text search to FTS5 with synchronized content tables.
- Add query snippets/highlights and project/workspace filters.
- Route blocking SQLite work through a bounded worker/pool model.
- Batch graph/vector writes and monitor WAL/checkpoints.

**Exit criteria:** benchmark shows lower p95 for memory/event search and no async runtime starvation under concurrent load.

### Phase 8 - Compiler-grade navigation and repair

**[SPEC]**

- Add SCIP/LSP import or adapter for exact references and implementations.
- Expand AST edit responses with hashes, ranges, affected symbols, and validation.
- Normalize compiler/linter/test diagnostics.
- Add an automatic bounded repair loop driven by structured diagnostics.

**Exit criteria:** localization and patch tests show fewer wrong-file edits, fewer context mismatches, and fewer retries than the current baseline.

### Phase 9 - Scale and operational hardening

**[SPEC]**

- Enable shards for large workspaces.
- Add optional Qdrant only if local embedded indexes no longer satisfy filtering/concurrency needs.
- Add retention and compaction for telemetry, memory, audit, FTS, and ANN tombstones.
- Add multi-process lock/recovery tests, network filesystem fallback tests, and crash consistency tests.

**Exit criteria:** documented scale envelope for single-user local, team-local, and optional remote deployments.

---

## 13. Risk Register

**[SPEC]**

| Risk                                               | Impact                                          | Mitigation                                                                                        |
| -------------------------------------------------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Remote embedding exposes proprietary code          | Privacy/compliance                              | Local default, explicit policy, redaction, provider allowlist, audit                              |
| Mixed embedding generations                        | Silent bad retrieval                            | Manifest validation and generation isolation                                                      |
| ANN updates lose recall                            | Wrong context                                   | Exact-sample recall checks and periodic rebuild                                                   |
| Watcher misses editor save events                  | Stale context                                   | Hash reconciliation and restart scan                                                              |
| FTS external-content drift                         | Missing/incorrect results                       | Triggers, transactions, rebuild/integrity checks                                                  |
| Long context harms attention                       | Quality regression                              | Strict budgets, evidence ordering, diversity, task-specific profiles                              |
| Reranker latency/cost dominates                    | Slow agent                                      | Selective invocation and bounded candidate pool                                                   |
| Resident embedding and reranker exhaust RAM        | System pressure or eviction thrash              | Aggregate preflight budget, measured peak RSS, load order, eviction policy, and visible rejection |
| Capability is inferred incorrectly from model name | Wrong runtime or role behavior                  | Signed catalog descriptors, explicit contracts, and capability-specific smoke tests               |
| Preset hides quality/resource trade-offs           | User loses control or makes an unsafe choice    | Explainable preview with exact models, costs, limitations, and custom override                    |
| Model load occurs without user intent              | Privacy, disk, or performance surprise          | Independent consent, enabled, stack-active, and loaded states; no implicit first-request download |
| NPU provider silently falls back to CPU            | Expected performance or power benefit is absent | Record actual provider/device and fail or warn according to explicit execution policy             |
| Runtime/provider compilation cache becomes stale   | Load failure or incorrect execution             | Device/driver/provider/model cache key and invalidation on environment change                     |
| Sync I/O blocks runtime                            | Concurrency collapse                            | Storage worker, bounded `spawn_blocking`, no mutex across await                                   |
| Model license incompatibility                      | Distribution risk                               | Record model license and deployment mode in provider manifest                                     |
| Confidence overstates correctness                  | Unsafe delegation                               | Calibration, margins, disagreement escalation, human approval                                     |

---

## 14. Research Basis

**[SPEC]**

| Source                                             | Finding used in this plan                                                                                                                                 |
| -------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RepoCoder, EMNLP 2023                              | Iterative repository retrieval plus generation improved repository-level completion over in-file baselines in the reported experiments                    |
| Repoformer, ICML 2024                              | Selective retrieval can avoid unnecessary retrieval and reported up to 70% online inference speedup in its setting                                        |
| RepoGraph, ICLR 2025                               | Repository-level graph guidance improved multiple SWE-bench and CrossCodeEval systems in the reported experiments                                         |
| CoIR, ACL 2025                                     | Code retrieval needs dedicated datasets; generic retrieval models can struggle across code tasks and domains                                              |
| CoRet, ACL 2025                                    | Code semantics, repository structure, and call-graph dependencies improved retrieval recall by at least 15 percentage points in the reported evaluation   |
| SWE-agent, 2024                                    | Agent-computer interface design materially affects navigation, editing, and test execution performance                                                    |
| Agentless, 2024                                    | A simple localization, repair, and validation decomposition can be strong and cost-efficient                                                              |
| MASAI, 2024                                        | Modular specialized agents can avoid long trajectories and combine different repository evidence sources                                                  |
| Lost in the Middle, TACL 2023                      | Long-context models can lose accuracy when relevant evidence appears in the middle of a long context                                                      |
| Reflexion, 2023                                    | Structured verbal feedback and episodic memory can improve subsequent agent decisions in coding and reasoning tasks                                       |
| HNSW, 2016                                         | Hierarchical navigable graphs provide scalable approximate nearest-neighbor search with a speed/recall tradeoff                                           |
| SQLite WAL/FTS5 documentation, current 2026        | WAL enables concurrent readers and writers but retains one writer; FTS5 supplies persistent ranked full-text search with incremental maintenance concerns |
| Tree-sitter documentation, current                 | Incremental parsing is designed for editor-speed updates and robust syntax recovery                                                                       |
| LSP/SCIP documentation, current                    | Standardized language-server and index protocols provide exact definitions, references, and implementations                                               |
| `ort` Rust repository, current 2026                | ONNX Runtime sessions, dynamic execution-provider registration, OpenVINO, DirectML, and fallback configuration are available behind optional features     |
| Windows ML documentation and samples, current 2026 | Provider discovery, readiness, download, registration, device-specific compilation, and cache are separate lifecycle operations                           |
| Qwen3 OpenVINO INT8 model card, current 2026       | Candidate compact multilingual/code embedding recipe for Intel CPU/GPU/NPU evaluation                                                                     |
| Qdrant Qwen3 ONNX model card, current 2026         | Candidate portable ONNX INT8 reference with reported near-equivalence to the source model                                                                 |
| Qwen3 GGUF model cards, current 2026               | Candidate quantized sidecar recipes for llama.cpp cross-platform fallback                                                                                 |
| Microsoft Windows AI documentation, current 2026   | Phi Silica/Aion readiness and language-model APIs are Windows-native and require platform-specific availability checks                                    |

---

## 15. Source Links

**[SPEC]**

- RepoCoder: https://arxiv.org/abs/2303.12570
- Repoformer: https://arxiv.org/abs/2403.10059
- RepoGraph: https://arxiv.org/abs/2410.14684
- CoIR: https://arxiv.org/abs/2407.02883
- CoRet: https://arxiv.org/abs/2505.24715
- SWE-agent: https://arxiv.org/abs/2405.15793
- Agentless: https://arxiv.org/abs/2407.01489
- MASAI: https://arxiv.org/abs/2406.11638
- Lost in the Middle: https://arxiv.org/abs/2307.03172
- Reflexion: https://arxiv.org/abs/2303.11366
- HNSW: https://arxiv.org/abs/1603.09320
- Qwen3 Embedding 0.6B model card: https://huggingface.co/Qwen/Qwen3-Embedding-0.6B
- Qwen3 Embedding paper: https://arxiv.org/abs/2506.05176
- BGE-M3 model card: https://huggingface.co/BAAI/bge-m3
- BGE-M3 paper: https://arxiv.org/abs/2402.03216
- Voyage embeddings documentation: https://docs.voyageai.com/docs/embeddings
- OpenAI embeddings guide: https://developers.openai.com/api/docs/guides/embeddings
- OpenAI embeddings API reference: https://developers.openai.com/api/reference/resources/embeddings
- Ollama embeddings: https://docs.ollama.com/capabilities/embeddings
- Ollama API compatibility: https://docs.ollama.com/openai
- Text Embeddings Inference: https://huggingface.co/docs/text-embeddings-inference/en/index
- TEI quick tour: https://huggingface.co/docs/text-embeddings-inference/en/quick_tour
- hnsw_rs Rust documentation: https://docs.rs/hnsw_rs/latest/hnsw_rs/
- Qdrant indexing documentation: https://qdrant.tech/documentation/manage-data/indexing/
- Faiss index selection guidance: https://github.com/facebookresearch/faiss/wiki/Guidelines-to-choose-an-index
- SQLite WAL: https://sqlite.org/wal.html
- SQLite FTS5: https://sqlite.org/fts5.html
- Tokio `spawn_blocking`: https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html
- notify crate: https://docs.rs/notify/latest/notify/
- Tree-sitter: https://tree-sitter.github.io/tree-sitter/
- Language Server Protocol: https://microsoft.github.io/language-server-protocol/
- SCIP: https://github.com/sourcegraph/scip
- SWE-bench: https://www.swebench.com/
- Aider repository map: https://aider.chat/docs/repomap.html
- `ort` Rust ONNX Runtime bindings: https://github.com/pykeio/ort
- `ort` execution providers: https://ort.pyke.io/docs/execution-providers
- Windows ML supported execution providers: https://learn.microsoft.com/en-us/windows/ai/new-windows-ml/supported-execution-providers
- Windows ML model compilation: https://learn.microsoft.com/en-us/windows/ai/new-windows-ml/model-compilation
- Windows ML samples: https://github.com/microsoft/WindowsAppSDK-Samples/tree/main/Samples/WindowsML
- Qwen3 OpenVINO INT8: https://huggingface.co/OpenVINO/Qwen3-Embedding-0.6B-int8-ov
- Qwen3 Qdrant ONNX: https://huggingface.co/Qdrant/Qwen3-Embedding-0.6B-onnx
- Qwen3 GGUF: https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF
- Microsoft Phi Silica: https://learn.microsoft.com/en-us/windows/ai/apis/phi-silica

---

## 16. Changelog

**[SPEC]**

- 1.0.0 - 2026-08-26 - Created audit and implementation plan from repository evidence, official documentation, and current research.
- 1.1.0 - 2026-08-26 - Added capability-aware model catalog, explicit role bindings, user-selected resident stacks, recommended presets with pros and cons, secure installation lifecycle, hardware-aware recommendations, NPU/runtime policy, persistence schema, API/dashboard contract, stack evaluation gates, and phased implementation roadmap.
