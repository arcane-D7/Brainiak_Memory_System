# Memory Engine

Brainiak's memory engine stores **events**, **episodes**, and **facts** in a dual-backend system: flat JSON files for fast per-workspace access, and a relational SQLite database for cross-workspace queries and hybrid search.

## Concepts

| Concept | Description | Storage |
|---------|-------------|---------|
| **Raw Event** | A single observation, decision, error, or fix. Timestamped, workspace-scoped. | SQLite `memory_raw_events` |
| **Episode** | A grouping of related events into a coherent narrative with a theme. | SQLite `memory_episodes` + JSON |
| **Fact** | A distilled atomic piece of knowledge with an `EvidenceLevel` (confirmed, likely, speculative, refuted). | SQLite `memory_facts` + JSON |
| **Theme** | A label (e.g., "authentication", "pagination") that connects episodes and graph nodes. | Ephemeral (computed at query time) |

## SQLite Schema

```sql
CREATE TABLE memory_raw_events (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    event_type TEXT NOT NULL,     -- 'decision', 'observation', 'error', 'fix'
    content TEXT NOT NULL,
    source TEXT,                   -- e.g., 'cli', 'api', 'mcp'
    created_at TEXT NOT NULL,
    extra TEXT                     -- JSON blob
);

CREATE TABLE memory_episodes (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    theme TEXT NOT NULL,
    summary TEXT NOT NULL,
    raw_event_ids TEXT NOT NULL,   -- JSON array of integers
    created_at TEXT NOT NULL,
    evidence_level INTEGER DEFAULT 0
);

CREATE TABLE memory_facts (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    evidence_level INTEGER DEFAULT 0,
    source TEXT,
    created_at TEXT NOT NULL
);
```

## Dual Backend

The JSON backend (`~/.brainiak/workspaces/{ws}/memory.json`) mirrors the SQLite tables for fast per-workspace reads. Writes always go to SQLite first; the JSON file is updated asynchronously or on explicit sync.

## Search Modes

### Lexical Search (BM25)
Always available. Uses the `brainiak-search` crate's BM25 scorer on tokenized content. Good for exact matches and code symbols.

### Semantic Search (Cosine Similarity)
Requires an embedding model provider configured. Episodes are stored with optional embedding BLOBs (little-endian f32 vectors in SQLite). Falls back to BM25 if embeddings are unavailable.

### Hybrid Search
The `brainiak-memory` crate combines BM25 lexical ranking with cosine similarity, merging via Reciprocal Rank Fusion (RRF $k=60$). This is what `search_workspace_memory` uses.

## API Endpoints

| Method | Endpoint | Description |
|--------|----------|-------------|
| `GET` | `/api/v1/memory/{ws}?limit=N&offset=M` | List episodes for workspace |
| `GET` | `/api/v1/memory/{ws}/episodes` | List episodes with optional BM25 query |
| `GET` | `/api/v1/memory/{ws}/search?q=...` | Hybrid search episodes |
| `POST` | `/api/v1/memory/{ws}/record` | Record a raw event |
| `GET` | `/api/v1/event-memory/{ws}` | List event memory (raw events linked to entities) |

## CLI Commands

```bash
# Record an event
brainiak memory add-event --workspace my-app --type decision --content "refactored auth to JWT"

# Record an episode
brainiak memory add-episode --workspace my-app --theme "authentication" --summary "Migrated from sessions to JWT"

# Record a fact
brainiak memory add-fact --workspace my-app --key "auth.method" --value "JWT + refresh tokens" --level confirmed

# Search memory
brainiak memory search --workspace my-app --query "authentication" --limit 10

# List all
brainiak memory list --workspace my-app
```

## Embedding Configuration

Before semantic search works, configure an embedding-capable provider:

```bash
brainiak model add --id embedder --kind open_ai_compatible \
  --base-url https://api.openai.com/v1 \
  --api-key-env OPENAI_API_KEY \
  --default-model text-embedding-3-small

# Then configure as the embedding provider
# (via dashboard Settings → Embedding, or API POST /api/v1/embedding/configure)
```

If no embedding provider is configured, the system transparently falls back to BM25-only lexical search.
