# Sprint 60: MCP Tools Post-v5 Fixes — Persistent Bugs & Improvements

> **Date:** 2026-07-13
> **Sprint:** 60
> **Theme:** Resolver bugs persistentes identificados nos testes v5 que não foram corrigidos pelos Sprints 58/59, além de novas melhorias de performance e documentação
> **Duration:** 2 weeks
> **Dependencies:** Sprint 58 (MCP Tools Critical Fixes), Sprint 59 (MCP Tools Quality Improvements)
> **Status:** ✅ Complete — commit `9a01096`
> **Audit Reference:** `audits/deprecated/mcp-tools-test-plan.md` (Apêndice C — Issues persistentes pós-v5)

---

## 1. Executive Summary

Os Sprints 58 e 59 resolveram os 7 FAIL críticos e 10 issues de qualidade identificados nos testes v1-v3. No entanto, os testes v4 e v5 (MCP nativo no VS Code Copilot Chat) revelaram que **vários issues persistem** apesar das correções aplicadas, além de novos issues não cobertos:

1. **`search_workspace_memory` retorna 0 episódios** (BUG PERSISTENTE v1→v5) — A correção do Sprint 59 (passar `db_path` do registry para a tool) não resolveu o problema. A causa raiz é um **mismatch de `db_path`**: `consolidate_memory` usa `utils::default_db_path()` (`~/.brainiak/auth.db`) enquanto `search_workspace_memory` usa o `db_path` passado pelo registry (que pode ser diferente). Os episódios são salvos em um DB mas a busca procura em outro.

2. **`search_workspace` com ANN desabilitado** — `ann_enabled: false` em todas as versões. v3: 21s, v5: 2.7s (melhorou mas ainda usa busca linear). O Sprint 58 não ativou ANN.

3. **`terminal_list` sem auto-cleanup** — Sessões acumulam indefinidamente. O Sprint 58 adicionou `limit` mas não implementou TTL ou cleanup automático.

4. **`list_subagents` com `profile: {}` vazio** — Subagents criados antes da correção do Sprint 59 ainda retornam `profile: {}`. Não existe migration para entradas legadas.

5. **Parser AST ainda baseado em regex** — O Sprint 58 planejou tree-sitter mas o status é "Active" (não Complete). Os bugs de `impl` blocks, nós aninhados e `name` contendo primeira linha persistem.

6. **Fallback de model providers não implementado** — O Sprint 58 planejou `sampling/createMessage` mas foi deferido. Tools que dependem de embeddings ainda falham sem provider interno.

7. **Documentação de schema de output ausente** — Field names inconsistentes (`patched` vs `inserted`, `results` vs `events`). `output_schema` é `None` para todas as tools.

8. **Mensagens de erro não amigáveis** — `brainiak-terminal` ainda retorna erros técnicos em vez de mensagens orientadas ao usuário.

9. **`configure_subagent` retorna `installed: false`** — Sem documentação de que instalação é passo separado.

10. **`insert_class_method` retorna `patched` em vez de `inserted`** — Inconsistência entre nome da tool e campo de retorno.

**Pesquisa científica base:**

- SQLite FTS5: `external content tables` para search em episódios sem duplicação de dados (sqlite.org/fts5.html)
- HNSW (Hierarchical Navigable Small World): Malkov & Yashunin (2018) — ANN com O(log N) lookup
- tree-sitter: Brunsfeld (2018) — incremental parsing com error recovery (Sprint 58 planejou mas não completou)
- MCP spec 2025-06-18: `sampling/createMessage` para server→client LLM delegation
- MCP `structuredContent` + `outputSchema`: validação de respostas com schema JSON

---

## 2. Goals & Objectives

| #   | Goal                                                               | KPI                                                         | Audit Gap Addressed                   |
| --- | ------------------------------------------------------------------ | ----------------------------------------------------------- | ------------------------------------- |
| G1  | Corrigir mismatch de `db_path` em `search_workspace_memory`        | `episodes: [N>0]` após `consolidate_memory`                 | Issue persistente v1→v5               |
| G2  | Ativar ANN (HNSW) no índice vetorial                               | `ann_enabled: true`, `elapsed_ms < 500`                     | `search_workspace` performance        |
| G3  | Implementar auto-cleanup de sessões de terminal                    | 0 sessões expiradas após 24h                                | `terminal_list` acumulação            |
| G4  | Migration de subagents legados com `profile: {}`                   | 0 subagents com `profile: {}`                               | `list_subagents` persistente          |
| G5  | Completar migração tree-sitter (se Sprint 58 não completou)        | `impl` blocks detectados, nós aninhados, nomes corretos     | AST parser regex                      |
| G6  | Implementar fallback de model providers                            | `delegation.status: "partial"` sem provider interno         | `prepare_context_pack` sem embeddings |
| G7  | Documentar schema de output de todas as tools                      | `output_schema` preenchido para 25+ tools                   | Padronização de field names           |
| G8  | Mensagens de erro amigáveis no terminal                            | Mensagem com instrução de instalação                        | `brainiak-terminal` errors            |
| G9  | Documentar `configure_subagent` e padronizar `insert_class_method` | `installed: false` documentado, `inserted: true` como alias | Issues de documentação                |

---

## 3. Tickets

---

### MCP-6001: Corrigir mismatch de `db_path` em `search_workspace_memory`

**Priority:** P0
**Type:** Bug fix
**Effort:** M (4-8h)
**Files:**

- `crates/brainiak-mcp/src/tools/memory.rs` — `consolidate_memory_tool()` e `search_workspace_memory_tool()`
- `crates/brainiak-mcp/src/lib.rs` — verificar `db_path` passado pelo registry
- `crates/brainiak-mcp/src/utils/mod.rs` — `default_db_path()`

**Problem:**

`search_workspace_memory` retorna `episodes: []` mesmo após `consolidate_memory` criar 11 episódios e 11 fatos. Este bug persiste desde v1 através de v5.

A correção do Sprint 59 (passar `db_path` do registry para a tool) não resolveu o problema porque:

1. `consolidate_memory_tool()` (linha 297 de `memory.rs`) usa `utils::default_db_path()` quando `db_path` não é passado nos args:

   ```rust
   let db_path = request
       .args
       .get("db_path")
       .and_then(|v| v.as_str())
       .map(|s| s.to_string())
       .unwrap_or_else(utils::default_db_path);
   ```

   Isso resolve para `~/.brainiak/auth.db`.

2. `search_workspace_memory_tool()` (linha 17 de `memory.rs`) usa o `db_path` passado pelo registry:

   ```rust
   let dp = request
       .args
       .get("db_path")
       .and_then(|v| v.as_str())
       .map(|s| s.to_string())
       .unwrap_or_else(|| db_path.to_string());
   ```

   O `db_path` do registry pode ser diferente de `utils::default_db_path()`.

3. Resultado: episódios são salvos em `~/.brainiak/auth.db` mas a busca procura em outro DB.

**Solution:**

#### Pesquisa base

- **SQLite FTS5**: `external content tables` permitem buscar em dados armazenados em outra tabela sem duplicação (sqlite.org/fts5.html)
- **MCP `structuredContent`**: `outputSchema` para validar tipos na resposta (MCP spec 2025-06-18)
- **Serde**: `#[derive(Serialize)]` garante serialização correta de tipos

#### Implementação

1. **Padronizar `db_path`**: Garantir que `consolidate_memory_tool` use o mesmo `db_path` que o registry passa para `search_workspace_memory_tool`:

```rust
// crates/brainiak-mcp/src/tools/memory.rs — consolidate_memory_tool()
pub fn consolidate_memory_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
    db_path: &str,  // ← ADICIONAR parâmetro db_path
) -> Result<ToolResponse> {
    // ...
    let dp = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| db_path.to_string());  // ← Usar db_path do registry
    // ...
}
```

2. **Atualizar registro no `lib.rs`**: Passar `db_path` para `consolidate_memory_tool`:

```rust
// crates/brainiak-mcp/src/lib.rs — build_registry()
registry.register_async(
    "consolidate_memory",
    |request: Arc<ToolRequest>, _index: Arc<IndexOutput>,
     resolved_project_id: Option<String>, db_path: String| {
        Box::pin(async move {
            crate::tools::memory::consolidate_memory_tool(
                &request, resolved_project_id.as_deref(), &db_path
            )
        })
    },
);
```

3. **Adicionar log de debug**: Para facilitar diagnóstico futuro:

```rust
eprintln!(
    "brainiak-mcp: consolidate_memory using db_path={}, workspace_id={}",
    dp, request.workspace_id
);
eprintln!(
    "brainiak-mcp: search_workspace_memory using db_path={}, workspace_id={}",
    dp, request.workspace_id
);
```

4. **Adicionar FTS5 index na tabela `memory_episodes`** (se não existir):

```sql
CREATE VIRTUAL TABLE IF NOT EXISTS memory_episodes_fts
USING fts5(title, summary, themes, content='memory_episodes', content_rowid='rowid');

CREATE TRIGGER IF NOT EXISTS memory_episodes_ai AFTER INSERT ON memory_episodes BEGIN
    INSERT INTO memory_episodes_fts(rowid, title, summary, themes)
    VALUES (new.rowid, new.title, new.summary, new.themes);
END;
```

5. **Teste de integração**: Criar teste que verifica o fluxo completo:

```rust
#[tokio::test]
async fn test_consolidate_then_search_returns_episodes() {
    // 1. Record events
    // 2. Consolidate
    // 3. Search — must return episodes
    assert!(result["episodes"].as_array().unwrap().len() > 0);
}
```

**Acceptance Criteria:**

- [ ] `consolidate_memory_tool` recebe `db_path` como parâmetro (não usa `default_db_path()`)
- [ ] `search_workspace_memory` retorna `episodes: [N>0]` após `consolidate_memory` criar episódios
- [ ] Log de debug mostra o mesmo `db_path` em ambas as tools
- [ ] FTS5 index existe na tabela `memory_episodes` (se aplicável)
- [ ] Novo teste de integração: consolidate → search → episodes > 0
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo test -p brainiak-memory` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6002: Ativar ANN (HNSW) no índice vetorial

**Priority:** P1
**Type:** Performance
**Effort:** M (4-8h)
**Files:**

- `crates/brainiak-search/src/lib.rs` — implementar HNSW index
- `crates/brainiak-indexer/src/lib.rs` — ativar ANN no indexer
- `crates/brainiak-mcp/src/tools/search.rs` — retornar `ann_enabled: true`

**Problem:**

`search_workspace` retorna `ann_enabled: false` em todas as versões de teste. v3: 21s, v5: 2.7s (melhorou mas ainda usa busca linear BM25). O Sprint 58 não ativou ANN.

**Solution:**

#### Pesquisa base

- **HNSW (Hierarchical Navigable Small World)**: Malkov & Yashunin (2018) — ANN com O(log N) lookup, ideal para N < 1M
- **`hnsw_rs` crate**: implementação Rust pura de HNSW com suporte a cosine distance
- **`usearch` crate**: alternativa com bindings C++ (mais rápido mas requer build nativo)
- **Fallback BM25**: já implementado, manter como fallback quando ANN não está disponível

#### Implementação

1. **Adicionar dependency `hnsw_rs`** em `brainiak-search/Cargo.toml`:

```toml
[dependencies]
hnsw_rs = "0.3"
```

2. **Implementar `VectorIndex` com HNSW** em `brainiak-search/src/lib.rs`:

```rust
use hnsw_rs::hnsw::{Hnsw, Distance};
use hnsw_rs::hnsw_io::save_hnsw;

pub struct VectorIndex {
    index: Hnsw<f32, usize>,
    dim: usize,
    enabled: bool,
}

impl VectorIndex {
    pub fn new(dim: usize, max_elements: usize) -> Self {
        let index = Hnsw::new(
            max_elements,
            dim,
            16,   // M — max connections per node
            200,  // ef_construction
            Distance::Cosine,
        );
        Self { index, dim, enabled: true }
    }

    pub fn insert(&mut self, embedding: &[f32], id: usize) {
        self.index.insert((embedding, id));
    }

    pub fn search(&self, query: &[f32], k: usize) -> Vec<(usize, f32)> {
        self.index
            .search(query, k, 50)  // ef_search = 50
            .into_iter()
            .map(|result| (result.d_id, result.distance))
            .collect()
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }
}
```

3. **Integrar no indexer**: Quando embeddings estão disponíveis, construir VectorIndex:

```rust
// crates/brainiak-indexer/src/lib.rs
pub fn build_vector_index(symbols: &[SymbolEntry]) -> Option<VectorIndex> {
    let embeddings: Vec<_> = symbols.iter()
        .filter_map(|s| s.embedding.as_ref().map(|e| (s.id, e)))
        .collect();

    if embeddings.is_empty() {
        return None;
    }

    let dim = embeddings[0].1.len();
    let mut index = VectorIndex::new(dim, symbols.len());
    for (id, emb) in &embeddings {
        index.insert(emb, *id);
    }
    Some(index)
}
```

4. **Atualizar `search_workspace` para usar ANN**:

```rust
// crates/brainiak-mcp/src/tools/search.rs
let (results, search_method) = if let Some(vector_index) = &index.vector_index {
    let ann_results = vector_index.search(&query_embedding, limit);
    let bm25_results = bm25_rank(query, &docs);
    let fused = rrf_fuse_default(&[&ann_results, &bm25_results]);
    (fused, "hybrid_ann")
} else {
    let bm25_results = bm25_rank(query, &docs);
    (bm25_results, "bm25")
};
```

5. **Serializar VectorIndex**: Salvar/carregar do disco para evitar rebuild:

```rust
pub fn save_vector_index(index: &VectorIndex, path: &Path) -> Result<()> {
    save_hnsw(&index.index, path.to_str().unwrap())?;
    Ok(())
}
```

**Acceptance Criteria:**

- [ ] `search_workspace` retorna `ann_enabled: true` quando embeddings estão disponíveis
- [ ] `search_method` retorna `"hybrid_ann"` quando ANN é usado
- [ ] `elapsed_ms < 500` para workspace com 1467 arquivos
- [ ] Fallback BM25 mantido quando ANN não está disponível
- [ ] VectorIndex pode ser salvo e carregado do disco
- [ ] `cargo test -p brainiak-search` passa
- [ ] `cargo test -p brainiak-indexer` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6003: Auto-cleanup de sessões de terminal

**Priority:** P2
**Type:** Improvement
**Effort:** S (2-4h)
**Files:**

- `crates/brainiak-terminal/src/manager.rs` — implementar TTL e cleanup
- `crates/brainiak-terminal/src/main.rs` — adicionar subcomando `cleanup`

**Problem:**

`terminal_list` retornou 10KB de output em v5 com sessões acumuladas de v1→v5. O Sprint 58 adicionou `limit` (default 50) mas sessões ainda crescem indefinidamente. Não existe TTL ou cleanup automático.

**Solution:**

#### Pesquisa base

- **TTL (Time To Live)**: padrão comum em session managers (tmux, screen)
- **Lazy cleanup**: remover sessões expiradas na chamada `list` em vez de background thread
- **Mirror logs**: sessões expiradas também devem ter seus logs removidos

#### Implementação

1. **Adicionar campos de TTL em `SessionManager`**:

```rust
// crates/brainiak-terminal/src/manager.rs
pub struct SessionManager {
    sessions: Arc<Mutex<HashMap<String, Session>>>,
    max_sessions: usize,       // default: 20
    session_ttl: Duration,     // default: 24h
}

pub struct Session {
    id: String,
    pid: u32,
    started_at: DateTime<Utc>,
    exited_at: Option<DateTime<Utc>>,
    log_path: PathBuf,
}
```

2. **Implementar `cleanup_expired()`**:

```rust
impl SessionManager {
    pub fn cleanup_expired(&self) -> usize {
        let mut sessions = self.sessions.lock().unwrap();
        let now = Utc::now();
        let mut removed = 0;

        sessions.retain(|id, session| {
            // Remove sessions that exited more than TTL ago
            if let Some(exited) = session.exited_at {
                if (now - exited).to_std().unwrap() > self.session_ttl {
                    // Remove log file
                    let _ = std::fs::remove_file(&session.log_path);
                    removed += 1;
                    return false;
                }
            }
            // Remove sessions that started more than TTL ago (even if still "running")
            if (now - session.started_at).to_std().unwrap() > self.session_ttl {
                let _ = std::fs::remove_file(&session.log_path);
                removed += 1;
                return false;
            }
            true
        });

        // Enforce max_sessions: remove oldest if over limit
        if sessions.len() > self.max_sessions {
            let mut sorted: Vec<_> = sessions.iter().collect();
            sorted.sort_by_key(|(_, s)| s.started_at);
            let to_remove = sorted.len() - self.max_sessions;
            for (id, session) in sorted.iter().take(to_remove) {
                let _ = std::fs::remove_file(&session.log_path);
                sessions.remove(*id);
                removed += 1;
            }
        }

        removed
    }
}
```

3. **Chamar `cleanup_expired()` em `list`**:

```rust
pub fn list_sessions(&self, running_only: bool) -> Vec<SessionInfo> {
    self.cleanup_expired();  // Lazy cleanup
    let sessions = self.sessions.lock().unwrap();
    // ... existing logic
}
```

4. **Adicionar subcomando `cleanup`**:

```rust
// crates/brainiak-terminal/src/main.rs
Commands::Cleanup => {
    let manager = SessionManager::load();
    let removed = manager.cleanup_expired();
    println!("Removed {} expired sessions", removed);
}
```

**Acceptance Criteria:**

- [ ] Sessões que excederam 24h de TTL são removidas automaticamente
- [ ] Sessões `exited` há mais de 24h têm seus logs removidos
- [ ] Máximo de 20 sessões ativas (configurável); as mais antigas são removidas
- [ ] `cleanup_expired()` é chamado em `list_sessions()`
- [ ] Subcomando `brainiak-terminal cleanup` remove sessões expiradas
- [ ] `cargo test -p brainiak-terminal` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6004: Migration de subagents legados com `profile: {}`

**Priority:** P2
**Type:** Bug fix
**Effort:** S (1-2h)
**Files:**

- `crates/brainiak-mcp/src/tools/audit.rs` — `list_subagents_tool()`
- `crates/brainiak-storage/src/lib.rs` — adicionar migration

**Problem:**

Subagents criados antes da correção do Sprint 59 (que mudou `v.to_string()` para `v.as_str()`) ainda retornam `profile: {}` vazio. O Sprint 59 corrigiu o código para novos subagents mas não fez migration dos existentes.

**Solution:**

#### Pesquisa base

- **SQLite migrations**: padrão de migration com `schema_migrations` table (já usado no projeto)
- **Lazy unescape**: alternativa à migration — fazer unescape na leitura se detectar string duplamente escapada

#### Implementação

1. **Adicionar migration** em `brainiak-storage/src/lib.rs`:

```rust
fn migrate_subagent_profiles(conn: &Connection) -> Result<()> {
    // Check if migration is needed
    let needs_migration: bool = {
        let mut stmt = conn.prepare(
            "SELECT profile FROM subagent_profiles
             WHERE profile LIKE '%\\\\\"%' LIMIT 1"
        )?;
        stmt.exists([])?
    };

    if !needs_migration {
        return Ok(());
    }

    // Fix doubly-escaped JSON strings
    conn.execute(
        "UPDATE subagent_profiles
         SET profile = REPLACE(REPLACE(profile, '\\\\\"', '\"'), '\\\\\"', '\"')
         WHERE profile LIKE '%\\\\\"%'",
        [],
    )?;

    // Record migration
    conn.execute(
        "INSERT OR IGNORE INTO schema_migrations(version) VALUES ('subagent_profile_unescape')",
        [],
    )?;

    Ok(())
}
```

2. **Alternativa: lazy unescape na leitura** (mais seguro):

```rust
// crates/brainiak-mcp/src/tools/audit.rs — list_subagents_tool()
fn parse_profile(raw: &str) -> serde_json::Value {
    // Try parsing as-is first
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        return v;
    }
    // Try unescaping (for legacy doubly-escaped entries)
    if let Ok(unescaped) = serde_json::from_str::<String>(raw) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&unescaped) {
            return v;
        }
    }
    serde_json::json!({})
}
```

**Acceptance Criteria:**

- [ ] Subagents legados com `profile: {}` retornam perfil correto após migration
- [ ] Migration é idempotente (pode rodar múltiplas vezes sem erro)
- [ ] Novos subagents não são afetados
- [ ] `cargo test -p brainiak-storage` passa
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6005: Completar migração tree-sitter (se Sprint 58 não completou)

**Priority:** P1
**Type:** Improvement
**Effort:** L (2-3 days) — apenas se Sprint 58 não completou
**Files:**

- `crates/brainiak-ast/src/lib.rs` — verificar status da migração tree-sitter
- `crates/brainiak-ast/src/tree_sitter_backend.rs` — completar se incompleto

**Problem:**

O Sprint 58 planejou a migração do parser AST de regex para tree-sitter, mas o status é "Active" (não "Complete"). Os bugs persistem: `impl` blocks não detectados, nós aninhados ausentes, `name` contém primeira linha do nó em vez do nome do símbolo.

**Solution:**

#### Passo 1: Verificar status do Sprint 58

Antes de iniciar, verificar se o Sprint 58 completou a migração tree-sitter:

```bash
# Verificar se tree-sitter está no Cargo.toml
grep "tree-sitter" crates/brainiak-ast/Cargo.toml

# Verificar se o backend tree-sitter existe
ls crates/brainiak-ast/src/tree_sitter_backend.rs

# Verificar se os testes passam
cargo test -p brainiak-ast
```

#### Passo 2: Se incompleto, completar a migração

Seguir o plano do Sprint 58 (MCP-5801) para:

1. Integrar `tree-sitter` com grammars para Rust, TypeScript, JavaScript
2. Migrar `outline_module`, `replace_ast_node`, `insert_class_method` para usar tree-sitter
3. Garantir que `impl` blocks, nós aninhados, e nomes de símbolos sejam corretamente extraídos

#### Passo 3: Se completo, apenas verificar e documentar

Se o Sprint 58 já completou, apenas verificar que os bugs estão resolvidos e documentar.

**Acceptance Criteria:**

- [ ] `impl` blocks são detectados corretamente por `outline_module`
- [ ] Nós aninhados aparecem como filhos na hierarquia
- [ ] `name` contém o nome do símbolo (não a primeira linha do nó)
- [ ] `insert_class_method` encontra `impl` blocks
- [ ] `cargo test -p brainiak-ast` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6006: Implementar fallback de model providers para VS Code Copilot

**Priority:** P1
**Type:** Feature
**Effort:** M (1 day)
**Files:**

- `crates/brainiak-mcp/src/tools/context.rs` — `prepare_context_pack_tool()`
- `crates/brainiak-mcp/src/utils/mod.rs` — `try_embed_query()`

**Problem:**

Tools que dependem de embeddings (`prepare_context_pack`, busca semântica) falham ou retornam resultados degradados quando não há model provider interno configurado. O Sprint 58 planejou `sampling/createMessage` mas foi deferido. Não existe mecanismo de fallback.

**Solution:**

#### Pesquisa base

- **MCP `sampling/createMessage`**: MCP spec 2025-06-18 — server→client LLM delegation
- **Delegation pattern**: retornar `delegation.status: "partial"` com instruções para o agente chamador
- **VS Code Copilot**: suporta MCP sampling desde 2025

#### Implementação

1. **Detectar ausência de provider interno**:

```rust
// crates/brainiak-mcp/src/utils/mod.rs
pub fn has_embedding_provider(db_path: &str) -> bool {
    // Check if ONNX pipeline is available
    let pipeline = brainiak_models::OnnxEmbeddingPipeline::default();
    pipeline.is_available()
}

pub async fn try_embed_query_or_delegate(
    db_path: &str,
    query: &str,
) -> EmbedResult {
    let pipeline = brainiak_models::OnnxEmbeddingPipeline::default();
    if pipeline.is_available() {
        if let Some(emb) = pipeline.embed(query) {
            return EmbedResult::Embedding(emb);
        }
    }
    EmbedResult::Delegate
}

pub enum EmbedResult {
    Embedding(Vec<f32>),
    Delegate,
}
```

2. **Retornar delegation hints em `prepare_context_pack`**:

```rust
// crates/brainiak-mcp/src/tools/context.rs
match try_embed_query_or_delegate(&db_path, &task).await {
    EmbedResult::Embedding(emb) => {
        // Use embedding for semantic search
        let snippets = semantic_search(&emb, &index, budget);
        // ...
    }
    EmbedResult::Delegate => {
        // Return delegation hint
        return Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "snippets": bm25_snippets,  // BM25 fallback
                "delegation": {
                    "status": "partial",
                    "reason": "No embedding provider configured",
                    "hint": "The calling agent should use its own LLM to generate embeddings for the task and re-query with semantic search enabled.",
                    "task": task,
                    "estimated_tokens": estimated,
                },
            }),
        });
    }
}
```

3. **Documentar o padrão de delegation**:

```rust
/// When no internal embedding provider is available, tools return
/// `delegation.status: "partial"` with BM25 fallback results and
/// a hint for the calling agent (e.g., VS Code Copilot) to use
/// its own LLM for semantic search.
```

**Acceptance Criteria:**

- [ ] `prepare_context_pack` retorna `delegation.status: "partial"` quando não há provider
- [ ] BM25 fallback é retornado junto com o delegation hint
- [ ] `delegation.hint` contém instruções claras para o agente chamador
- [ ] Quando provider está disponível, `delegation` não está presente no output
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6007: Documentar schema de output de todas as tools

**Priority:** P2
**Type:** Documentation
**Effort:** M (4-8h)
**Files:**

- `crates/brainiak-mcp/src/registry.rs` — preencher `output_schema` em `ToolMeta`
- `docs/mcp-tools.md` — documentar schema de output com exemplos
- `crates/brainiak-mcp/src/lib.rs` — adicionar `output_schema` em cada `meta()` call

**Problem:**

v3 revelou 6 tools com field names errados no script de teste: `tests` vs `test_functions`, `refs` vs `references`, `events` vs `results`, `outline_nodes` vs `outline`, `inserted` vs `patched`. O campo `output_schema` em `ToolMeta` existe como `Option<Value>` mas é `None` para todas as tools.

**Solution:**

#### Pesquisa base

- **MCP `structuredContent` + `outputSchema`**: MCP spec 2025-06-18 — schema JSON para validação de respostas
- **JSON Schema**: draft 2020-12 para descrição de tipos

#### Implementação

1. **Adicionar método `meta_with_output`** em `registry.rs`:

```rust
// crates/brainiak-mcp/src/registry.rs
pub fn meta_with_output(
    &mut self,
    name: impl Into<String>,
    description: impl Into<String>,
    input_schema: serde_json::Value,
    output_schema: serde_json::Value,
) {
    let name_str = name.into();
    self.meta.insert(
        name_str.clone(),
        ToolMeta {
            name: name_str,
            description: description.into(),
            input_schema,
            output_schema: Some(output_schema),
            streaming: false,
            public: true,
        },
    );
}
```

2. **Preencher `output_schema` para cada tool**. Exemplo para `search_workspace`:

```rust
registry.meta_with_output(
    "search_workspace",
    "Searches for a text pattern across all indexed workspace files using BM25 ranking.",
    serde_json::json!({...}),  // input schema (existing)
    serde_json::json!({
        "type": "object",
        "properties": {
            "ann_enabled": {"type": "boolean"},
            "elapsed_ms": {"type": "integer"},
            "project_id": {"type": ["string", "null"]},
            "query": {"type": "string"},
            "results": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "file": {"type": "string"},
                        "kind": {"type": "string"},
                        "line": {"type": "integer"},
                        "match_preview": {"type": ["string", "null"]},
                        "name": {"type": ["string", "null"]},
                        "score": {"type": "number"}
                    }
                }
            },
            "results_truncated": {"type": "boolean"},
            "search_method": {"type": "string"},
            "total": {"type": "integer"}
        }
    }),
);
```

3. **Criar `docs/mcp-tools.md`** com schema completo e exemplos de output para cada uma das 34 tools.

**Acceptance Criteria:**

- [ ] `output_schema` preenchido para pelo menos 10 tools prioritárias
- [ ] `docs/mcp-tools.md` criado com schema de output e exemplos JSON
- [ ] Field names documentados: `results` (não `events`), `test_functions` (não `tests`), `references` (não `refs`), `outline` (não `outline_nodes`)
- [ ] `manifest()` inclui `outputSchema` quando disponível
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6008: Mensagens de erro amigáveis no brainiak-terminal

**Priority:** P3
**Type:** UX improvement
**Effort:** S (30min)
**Files:**

- `crates/brainiak-mcp/src/tools/terminal.rs` — melhorar mensagens de erro

**Problem:**

Quando `brainiak-terminal` não está instalado, a tool retorna `internal error: failed to run brainiak-terminal: program not found` em vez de uma mensagem amigável com instruções de instalação.

**Solution:**

```rust
// crates/brainiak-mcp/src/tools/terminal.rs
fn run_terminal_binary(args: &[&str]) -> Result<String, String> {
    let output = std::process::Command::new("brainiak-terminal")
        .args(args)
        .output();

    match output {
        Ok(o) => Ok(String::from_utf8_lossy(&o.stdout).to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(format!(
                "brainiak-terminal binary not installed. \
                 Run `scripts/install-terminal.ps1` (Windows) or \
                 `scripts/install-terminal.sh` (Linux/macOS) to install."
            ))
        }
        Err(e) => Err(format!("brainiak-terminal failed: {e}")),
    }
}
```

**Acceptance Criteria:**

- [ ] Erro de "program not found" retorna mensagem com instrução de instalação
- [ ] Mensagem inclui caminho do script de instalação
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-6009: Padronizar `insert_class_method` e documentar `configure_subagent`

**Priority:** P3
**Type:** Documentation + Bug fix
**Effort:** S (1h)
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs` — adicionar campo `inserted` como alias
- `crates/brainiak-mcp/src/tools/audit.rs` — documentar `installed: false` na descrição
- `crates/brainiak-mcp/src/lib.rs` — atualizar descrição de `configure_subagent`

**Problem:**

1. `insert_class_method` retorna `patched: true` em vez de `inserted: true` — inconsistência entre nome da tool e campo de retorno.
2. `configure_subagent` sempre retorna `installed: false` sem documentação de que instalação é passo separado.

**Solution:**

1. **Adicionar `inserted` como alias em `insert_class_method`**:

```rust
// crates/brainiak-mcp/src/tools/files.rs
Ok(ToolResponse {
    ok: true,
    output: serde_json::json!({
        "inserted": true,   // ← novo campo padronizado
        "patched": true,    // ← mantido para compatibilidade
        "file_path": file_path,
        "class_name": class_name,
        "position": position,
    }),
})
```

2. **Atualizar descrição de `configure_subagent`**:

```rust
// crates/brainiak-mcp/src/lib.rs
registry.meta_internal(
    "configure_subagent",
    "(internal) Save or update a subagent profile for the workspace. \
     Note: This only registers the profile in the database. \
     Installation (deploying the binary, configuring API keys) \
     is a separate step. The response includes `installed: false` \
     to indicate that installation has not been performed.",
    serde_json::json!({...}),
);
```

**Acceptance Criteria:**

- [ ] `insert_class_method` retorna `inserted: true` (além de `patched: true`)
- [ ] `configure_subagent` descrição documenta que `installed: false` é esperado
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

## 4. Story Points

| Ticket    | Points | Owner | Wave                                    |
| --------- | ------ | ----- | --------------------------------------- |
| MCP-6001  | 5      | —     | 1 (crítico, independente)               |
| MCP-6002  | 5      | —     | 1 (independente)                        |
| MCP-6003  | 2      | —     | 1 (independente)                        |
| MCP-6004  | 2      | —     | 1 (independente)                        |
| MCP-6005  | 8      | —     | 2 (depende de verificação do Sprint 58) |
| MCP-6006  | 4      | —     | 2 (independente)                        |
| MCP-6007  | 4      | —     | 2 (independente)                        |
| MCP-6008  | 1      | —     | 1 (independente)                        |
| MCP-6009  | 1      | —     | 1 (independente)                        |
| **Total** | **32** |       |                                         |

---

## 5. Dependency Map

```
Wave 1 (parallel): MCP-6001, MCP-6002, MCP-6003, MCP-6004, MCP-6008, MCP-6009
  — Todos independentes (diferentes crates/arquivos)
  — MCP-6001 modifica brainiak-mcp/tools/memory.rs + lib.rs
  — MCP-6002 modifica brainiak-search + brainiak-indexer
  — MCP-6003 modifica brainiak-terminal
  — MCP-6004 modifica brainiak-mcp/tools/audit.rs + brainiak-storage
  — MCP-6008 modifica brainiak-mcp/tools/terminal.rs
  — MCP-6009 modifica brainiak-mcp/tools/files.rs + lib.rs
  — Max 2 paralelos (limite Umans), usar DeepSeek V4 Flash para demais
  — Conflito potencial: MCP-6001 e MCP-6009 ambos modificam lib.rs — serializar

Wave 2 (parallel): MCP-6005, MCP-6006, MCP-6007
  — MCP-6005 depende de verificação do status do Sprint 58
  — MCP-6006 modifica brainiak-mcp/tools/context.rs + utils/mod.rs
  — MCP-6007 modifica brainiak-mcp/registry.rs + lib.rs + docs/
  — Conflito potencial: MCP-6006 e MCP-6007 ambos modificam utils — serializar
```

---

## 6. What Was Deferred

| Item                                              | Reason                                             | Next Sprint |
| ------------------------------------------------- | -------------------------------------------------- | ----------- |
| `outputSchema` MCP para todas as 34 tools         | Esforço alto, priorizar 10 tools críticas primeiro | Sprint 61+  |
| Command allowlist para terminal tools             | Requer design de segurança                         | Sprint 61+  |
| Rate limiting para terminal tools                 | Requer infraestrutura de rate limiting             | Sprint 61+  |
| LSP integration para symbol resolution            | Complexidade alta                                  | Backlog     |
| Incremental parsing para file watcher             | Otimização                                         | Sprint 61+  |
| `syn` backend para transformações Rust semânticas | Complexidade adicional                             | Backlog     |
| Wasm grammar loading (`.wasm`)                    | Requer wasmtime dependency                         | Backlog     |
| YAML config para linguagens customizadas          | Requer design de schema                            | Backlog     |
| `inventory` crate para auto-registro compile-time | Adiciona complexidade de build                     | Backlog     |

---

## 7. Research References

| Topic                 | Source                                     | Key Finding                                               |
| --------------------- | ------------------------------------------ | --------------------------------------------------------- |
| SQLite FTS5           | sqlite.org/fts5.html                       | External content tables, triggers, `rebuild` command      |
| HNSW                  | Malkov & Yashunin (2018), arXiv:1603.09320 | O(log N) ANN, ideal for N < 1M                            |
| `hnsw_rs` crate       | docs.rs/hnsw_rs                            | Pure Rust HNSW with cosine distance                       |
| tree-sitter           | Brunsfeld (2018), tree-sitter.github.io    | Incremental parsing, error recovery, 100+ grammars        |
| MCP sampling          | MCP spec 2025-06-18                        | `sampling/createMessage` for server→client LLM delegation |
| MCP structuredContent | MCP spec 2025-06-18                        | `outputSchema` for machine-parseable results              |
| git2 crate            | docs.rs/git2                               | `Status::intersects()` for is_dirty/is_staged             |
| Serde best practices  | serde.rs                                   | Never construct JSON manually, use derive `Serialize`     |
| Session TTL           | tmux source code                           | Lazy cleanup on list, configurable TTL                    |
| JSON Schema           | json-schema.org/draft/2020-12              | Draft 2020-12 for type description                        |

---

## 8. Definition of Done

- [ ] MCP-6001: `search_workspace_memory` retorna episódios após `consolidate_memory`
- [ ] MCP-6002: `search_workspace` com `ann_enabled: true` e `elapsed_ms < 500`
- [ ] MCP-6003: Sessões de terminal com TTL e auto-cleanup
- [ ] MCP-6004: Subagents legados com `profile` correto
- [ ] MCP-6005: tree-sitter completo (se Sprint 58 não completou)
- [ ] MCP-6006: Fallback de model providers com delegation hints
- [ ] MCP-6007: `output_schema` preenchido para 10+ tools + `docs/mcp-tools.md`
- [ ] MCP-6008: Mensagens de erro amigáveis no terminal
- [ ] MCP-6009: `inserted: true` em `insert_class_method` + `configure_subagent` documentado
- [ ] Todos os testes passam: `cargo test --workspace`
- [ ] Clippy sem warnings: `cargo clippy --workspace -- -D warnings`
- [ ] Health check: `pwsh -File scripts/health-check.ps1` — 7/7 gates pass

