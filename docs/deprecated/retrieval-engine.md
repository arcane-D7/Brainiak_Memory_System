# Retrieval Engine

Brainiak's retrieval engine prepares **context packs** — compact, ranked sets of files, symbols, memory, and metadata optimized for LLM consumption. It combines lexical search, semantic similarity, graph traversal, and policy filtering.

## Pipeline

The `prepare_context_pack` MCP tool orchestrates the full pipeline:

```
task_text
  → classify_intent            (heuristic: fix/refactor/feature/query)
  → workspace_graph            (high-degree "god" nodes, related themes)
  → memory_hybrid_search       (BM25 + cosine similarity on episodes)
  → symbol_search              (find_symbol + find_file_by_intent)
  → related_decisions           (memory episodes matching intent)
  → related_tests               (get_related_tests for changed files)
  → extract_snippets            (real file content, not placeholders)
  → policy_evaluation           (tool allow/deny, path filtering)
  → budget_enforcement           (token trim: max 4000 tokens default)
  → ContextPack
```

## Scoring

### BM25
Used for lexical matching on file content, symbol names, and memory text. Parameters: $k_1 = 1.2$, $b = 0.75$.

### Cosine Similarity
Used when an embedding provider is configured. Embeddings are computed on the fly at query time and compared against pre-computed episode embeddings (stored as little-endian f32 BLOBs in SQLite).

### Reciprocal Rank Fusion (RRF)
Final ranking merges BM25 and cosine scores:

$$\text{RRF}(d) = \sum_{r \in \text{sources}} \frac{1}{k + \text{rank}_r(d)}$$

with $k = 60$. Document scores from each source are normalised before fusion.

## Budget and Sensitivity

### Context Budget

| Source | Default Token Share |
|--------|-------------------|
| Snippets | 50% (2,000 tokens) |
| Memory | 20% (800 tokens) |
| Graph / Policies | 10% (400 tokens) |
| Symbol list, tests, decisions | 20% (800 tokens) |

Snippets exceeding their line limit are truncated. Files marked with `is_sensitive` are excluded entirely.

### Sensitivity Filter

The `brainiak-policy` crate evaluates every path before inclusion:

- **Denied:** `.env`, `.env.*`, `~/.ssh/`, `id_rsa*`, `id_ed25519*`, `.aws/credentials`
- **Flagged:** Files matching key patterns (`api_key`, `secret`, `password`) — redacted in output but counted in budget
- **Allowed:** All paths within the workspace root after canonicalisation

## API Endpoints

| Method | Endpoint | Description |
|--------|----------|-------------|
| `POST` | `/api/v1/context/prepare` | Main context pack generation |
| `GET` | `/api/v1/context/orientation/{id}` | Workspace overview for agent orientation |

## CLI Commands

```bash
# Search with BM25 (fast, always available)
brainiak search --workspace my-app --query "authentication middleware"

# Prepare a context pack (used internally by MCP tools)
brainiak context prepare --workspace my-app --task "refactor auth to JWT"

# Preview what a patch would change before applying
brainiak context preview-patch --patch-file fix.diff
```

## Configuration

The retrieval engine is configured automatically from the workspace index. No manual tuning is required. Optional parameters can be passed in `ContextPackInput`:

- `max_snippets`: cap the number of snippets returned (default: 20)
- `max_tokens`: cap the total token budget (default: 4000)
- `require_context_preview`: if `true`, halts and returns a preview instead of a full pack
