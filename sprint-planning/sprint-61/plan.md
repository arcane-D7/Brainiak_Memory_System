# Sprint 61: Advanced Tool Quality — Embeddings, Semantic Memory & Persistent Cache

> **Date:** 2026-07-07
> **Sprint:** 61
> **Theme:** Itens deferidos do Sprint 60 + melhorias avançadas de qualidade
> **Duration:** 2 weeks
> **Dependencies:** Sprint 60 (MCP Tools 5-Star Quality + Incremental Indexing + KV Cache)
> **Status:** ⏳ Planned
> **Audit Reference:** `audits/mcp-tools-quality-report.md`

---

## 1. Executive Summary

O Sprint 60 resolve todos os P0/P1/P2 do quality report, a otimização de memória, o indexing incremental com file watcher (`notify` crate), e o KV cache unificado com `moka`. Este sprint trata os itens deferidos que exigem infraestrutura mais avançada:

1. **`prepare_context_pack` themes extraction** — requer NLP/embeddings
2. **`consolidate_memory` semantic grouping** — requer similarity scoring
3. **`parse_compiler_output` multi-language** — Go, Python, Java support
4. **Index pagination** — para workspaces muito grandes (>10K files)
5. **MCP `outputSchema` validation** — structured responses com schema validation
6. **Persistent KV cache** — SQLite-backed cache for cross-restart persistence
7. **Cache warming** — pre-load frequently used data on startup

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap |
|---|------|-----|-----------|
| 1 | `prepare_context_pack` extrai themes da task | `themes` array não-vazio | P2 Enhancement |
| 2 | `consolidate_memory` agrupa eventos relacionados | Ratio eventos:episódios > 1:1 | P2 Enhancement |
| 3 | `parse_compiler_output` suporta Go/Python | Detecta e parseia 3+ linguagens | Enhancement |
| 4 | Index pagination para >10K files | Paginação transparente | Scalability |
| 5 | MCP `outputSchema` em todas as tools | Schema validation no response | Consistency |
| 6 | Persistent KV cache (SQLite-backed) | Cache sobrevive a restarts | Performance |
| 7 | Cache warming on startup | Hot data loaded in <2s | Performance |

---

## 3. Technical Specs

---

### QT-6101: `prepare_context_pack` theme extraction via embeddings

**Files:** `crates/brainiak-mcp/src/tools/context.rs`
**Problem:** `themes` é sempre vazio. `tests_to_run` é vazio.
**Solution:**

1. **Use the local `embed()` function** from brainiak-indexer to compute task embedding.
2. **Cluster file embeddings** by cosine similarity to the task embedding.
3. **Extract top-N keywords** from the highest-scoring snippets using TF-IDF.
4. **Populate `tests_to_run`** by finding test files whose embedding is closest to the task embedding.

**Acceptance:**
- [ ] `themes` contém 3-5 palavras-chave extraídas da task
- [ ] `tests_to_run` sugere test files relevantes
- [ ] Themes são usados para melhorar o ranking de snippets

**Complexity:** L
**Dependencies:** Sprint 60 (PERF-6015 BM25 cache)

---

### QT-6102: `consolidate_memory` semantic grouping

**Files:** `crates/brainiak-memory/src/lib.rs`
**Problem:** 1:1 ratio de eventos para episódios — cada evento vira seu próprio episódio.
**Solution:**

1. **Compute embeddings** for each event's content.
2. **Cluster by cosine similarity** — events with similarity > 0.7 are grouped into one episode.
3. **Generate episode summary** from the cluster centroid.
4. **Extract facts** from each cluster (key decisions, patterns).

**Acceptance:**
- [ ] Ratio eventos:episódios > 1:1 (idealmente 3:1 ou melhor)
- [ ] Episódios agrupam eventos relacionados
- [ ] Facts extraídos de cada cluster

**Complexity:** L
**Dependencies:** QT-6101

---

### QT-6104: Multi-language `parse_compiler_output`

**Files:** `crates/brainiak-mcp/src/tools/tasks.rs`
**Problem:** Só suporta cargo, tsc, eslint. Não suporta Go, Python, Java.
**Solution:**

1. **Add Go parser**:
```rust
fn parse_go_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    // Go format: file:line:col: message
    let re = regex::Regex::new(r"^(.+):(\d+):(\d+):\s*(.+)$")?;
    // ...
}
```

2. **Add Python parser** (pylint, mypy, ruff):
```rust
fn parse_python_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    // pylint: file:line: message
    // mypy: file:line: error: message
    // ruff: file:line:col: code message
}
```

3. **Add Java parser** (javac, maven):
```rust
fn parse_java_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    // javac: file:line: error: message
}
```

4. **Auto-detect**: Extend `detect_tool()` to identify Go/Python/Java output.

**Acceptance:**
- [ ] Go compiler output parsed correctly
- [ ] Python (pylint/mypy/ruff) output parsed
- [ ] Java (javac/maven) output parsed
- [ ] Auto-detection works for all languages

**Complexity:** M
**Dependencies:** QT-6001

---

### PERF-6105: Index pagination for large workspaces

**Files:** `crates/brainiak-indexer/src/lib.rs`, `crates/brainiak-mcp/src/cache.rs`
**Problem:** Workspaces com >10K files carregam tudo na memória.
**Solution:**

1. **Lazy-load file_infos**: Em vez de carregar todos os `FileInfo` na memória, usar um índice em disco (SQLite ou mmap):
```rust
pub struct LazyIndex {
    db: rusqlite::Connection,
    // File infos loaded on demand
}
```

2. **Paginated search**: `search_workspace` e `find_file_by_intent` usam SQL queries em vez de iterar Vec:
```sql
SELECT path, name, kind, line FROM symbols WHERE name LIKE ? LIMIT ?
```

3. **Memory-mapped index**: Usar `memmap2` para mapear o index.bin em memória virtual sem alocar RAM física.

**Acceptance:**
- [ ] Workspaces de 50K+ files não excedem 500MB RAM
- [ ] Search performance mantida ou melhorada
- [ ] Transparente para tools (mesma API)

**Complexity:** L
**Dependencies:** PERF-6013 (bincode)

---

### CACHE-6106: Persistent KV cache layer (SQLite-backed)

**Files:** `crates/brainiak-mcp/src/kv_cache.rs`, `crates/brainiak-storage/src/lib.rs`
**Problem:** O KV cache do Sprint 60 (CACHE-6018) é puramente em memória — todos os caches são perdidos quando o MCP server reinicia. Para workspaces grandes, o warm-up do cache leva 30-60s.
**Solution:**

1. **SQLite-backed cache table** (using WITHOUT ROWID for key-value lookups):
```sql
CREATE TABLE IF NOT EXISTS kv_cache (
    cache_name TEXT NOT NULL,
    key TEXT NOT NULL,
    value BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER,
    PRIMARY KEY (cache_name, key)
) WITHOUT ROWID;
```

2. **Two-tier cache**: moka (L1, in-memory) → SQLite (L2, persistent):
```rust
pub struct TieredCache {
    l1: moka::sync::Cache<String, Arc<serde_json::Value>>,  // Hot data
    l2: rusqlite::Connection,                                // Warm data
}

impl TieredCache {
    pub fn get(&self, key: &str) -> Option<Arc<serde_json::Value>> {
        // L1 hit (fast path)
        if let Some(v) = self.l1.get(key) {
            return Some(v);
        }
        // L2 hit (slow path, but faster than rebuild)
        if let Some(v) = self.l2_get(key) {
            self.l1.insert(key.to_string(), v.clone());
            return Some(v);
        }
        None
    }
}
```

3. **Background persistence**: Periodically flush L1 entries to L2 (every 30s).

4. **Cache warming on startup**: Load top-N most recently used entries from L2 into L1.

**Research basis**: SQLite WITHOUT ROWID tables use clustered indexes — the PRIMARY KEY is the B-tree key, reducing storage ~50% and doubling lookup speed vs regular tables (per sqlite.org docs). This is ideal for key-value cache patterns where the key is a string (not integer).

**Acceptance:**
- [ ] Cache sobrevive a restarts do MCP server
- [ ] L2 lookup <5ms (vs 500ms+ para rebuild)
- [ ] Background flush não bloqueia tool calls
- [ ] Cache warming carrega top-100 entries em <2s

**Complexity:** L
**Dependencies:** CACHE-6018 (moka KV cache)

---

### QT-6107: MCP `outputSchema` for response validation

**Files:** `crates/brainiak-mcp/src/registry.rs`, all tool files
**Problem:** Responses não têm schema validation. Campos podem faltar silenciosamente.
**Solution:**

1. **Define JSON Schema for each tool output**:
```rust
pub struct ToolMeta {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub output_schema: Option<serde_json::Value>, // NEW
}
```

2. **Validate responses** in dispatch:
```rust
fn dispatch(...) -> Result<ToolResponse> {
    let resp = handler(req, index, pid, db).await?;
    if let Some(schema) = &meta.output_schema {
        if let Err(e) = jsonschema::validate(schema, &resp.output) {
            eprintln!("Schema validation failed for {}: {}", tool_name, e);
        }
    }
    Ok(resp)
}
```

3. **Generate schemas from Rust types** using `schemars`:
```rust
#[derive(JsonSchema)]
pub struct SearchWorkspaceOutput {
    pub results: Vec<SearchResult>,
    pub total: usize,
    pub query: String,
    pub elapsed_ms: u64,
    pub results_truncated: bool,
    pub search_method: String,
}
```

**Acceptance:**
- [ ] Cada tool tem um `output_schema`
- [ ] Responses validadas em dev mode
- [ ] Schemas expostos no `tools/list`

**Complexity:** L
**Dependencies:** All QT-60xx tickets

---

## 4. Story Points

| Ticket | Points | Priority | Wave |
|--------|--------|----------|------|
| QT-6101 | 5 | P2 | 1 |
| QT-6102 | 5 | P2 | 2 |
| QT-6104 | 3 | P2 | 3 |
| PERF-6105 | 5 | P2 | 3 |
| CACHE-6106 | 5 | P1 | 4 |
| QT-6107 | 5 | P2 | 4 |
| **Total** | **28** | | |

---

## 5. What Was Deferred

| Item | Reason | Next Action |
|------|--------|------------|
| Semantic search with embeddings | Needs local model integration | Sprint 62 |
| Multi-crate reference graph | Complex cross-crate analysis | Sprint 62 |
| Tool response streaming | MCP spec streaming support | Sprint 63 |
| Distributed cache (Redis) | Single-machine is sufficient for now | Sprint 63: if multi-instance needed |
