# Sprint 59: MCP Tools Quality Improvements — Serialization, Indexing & Persistence

> **Date:** 2026-07-06
> **Sprint:** 59
> **Theme:** Resolver todas as issues de qualidade (PARTIAL) do MCP Tools Test Plan — serialização, indexação, persistência e documentação
> **Duration:** 2 weeks
> **Dependencies:** Sprint 58 (MCP Tools Critical Fixes)
> **Status:** ✅ Complete — commit `d79b789`
> **Audit Reference:** `audits/deprecated/mcp-tools-test-plan.md` (Apêndice C — Issues de Qualidade)

---

## 1. Executive Summary

O Sprint 58 resolve os 7 FAIL críticos. Este sprint resolve as **10 issues de qualidade** (PARTIAL) identificadas no Apêndice C do test plan. Estas issues não causam falha total das tools, mas comprometem a confiabilidade e usabilidade:

1. **Serialização incorreta** — `git_status` retorna `is_dirty` como string vazia; `find_file_by_intent` com campos vazios (corrigido no Sprint 58)
2. **Indexação FTS5 ausente** — `search_event_memory` e `search_audit_log` retornam 0 resultados apesar de dados existirem
3. **Persistência de perfis** — `list_subagents` não lista perfis após `configure_subagent` criar perfis
4. **Detecção incompleta** — `get_workspace_orientation` retorna `project_id: null` e `top_files`/`hub_files` vazios
5. **Sugestões ausentes** — `preview_patch` retorna `suggested_health_checks: null`
6. **Documentação faltante** — fluxo `apply_patch` de 3 passos não documentado; `node_kind` valores aceitos não documentados
7. **Classificação de testes** — `get_related_tests` retorna 0 resultados para arquivos `*_test.rs`

**Pesquisa científica base:**

- SQLite FTS5: triggers síncronos, `rebuild` command, tokenizers (sqlite.org/fts5.html)
- git2 crate: `Status::intersects()` para derivar `is_dirty`/`is_staged` (docs.rs/git2)
- MCP spec 2025-06-18: `structuredContent` + `outputSchema` para validação de respostas
- Serde best practices: nunca construir JSON manualmente, usar derive `Serialize`

---

## 2. Goals & Objectives

| #   | Goal                                                    | KPI                                                            | Audit Gap Addressed    |
| --- | ------------------------------------------------------- | -------------------------------------------------------------- | ---------------------- |
| 1   | Corrigir serialização booleana do `git_status`          | `is_dirty` retorna `true`/`false`                              | Tool #33 PARTIAL       |
| 2   | Corrigir indexação FTS5 de eventos e audit log          | `search_event_memory` e `search_audit_log` retornam resultados | Tools #26, #29 PARTIAL |
| 3   | Corrigir persistência de subagent profiles              | `list_subagents` lista perfis após `configure_subagent`        | Tool #25 PARTIAL       |
| 4   | Implementar detecção de project_id e hub files          | `get_workspace_orientation` retorna dados completos            | Tool #1 PARTIAL        |
| 5   | Implementar suggested_health_checks no `preview_patch`  | Sugestões baseadas em linguagem do arquivo                     | Tool #15 PARTIAL       |
| 6   | Documentar fluxo `apply_patch` e valores de `node_kind` | Schema docs com exemplos                                       | Tools #18, #13 PARTIAL |
| 7   | Corrigir classificação de arquivos de teste             | `get_related_tests` encontra `*_test.rs`                       | Tool #6 PARTIAL        |

---

## 3. Tickets

---

### MCP-5901: Corrigir serialização booleana do git_status

**Priority:** P1
**Type:** Bug fix
**Effort:** S (2h)
**Files:**

- `crates/brainiak-git/src/lib.rs` — corrigir struct de status
- `crates/brainiak-mcp/src/tools/git.rs` — verificar serialização da resposta

**Problem:**
`git_status` retorna `is_dirty` como string vazia (`""`) em vez de booleano `true`/`false`. Provável causa: campo serializado através de string intermediária ou construção manual de JSON.

**Solution:**

#### Pesquisa base

- **git2 crate** (`docs.rs/git2`): `Status` é um bitflags type (backed by `u32`) com convenience methods `is_wt_modified()`, `is_index_new()`, etc.
- **Serde**: `bool` serializa corretamente como `true`/`false`. O bug é causado por construção manual de JSON ou serialização através de string intermediária.
- **MCP `structuredContent`**: usar `outputSchema` para validar tipos na resposta.

#### Implementação

```rust
#[derive(Serialize)]
struct GitStatusSummary {
    branch: String,
    is_dirty: bool,           // era string vazia — agora bool real
    is_staged: bool,
    has_untracked: bool,
    has_conflicts: bool,
    changed_files: Vec<ChangedFile>,
}

fn build_status_summary(repo: &git2::Repository) -> anyhow::Result<GitStatusSummary> {
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true);
    opts.recurse_untracked_dirs(true);
    opts.renames_head_to_index(true);
    opts.renames_index_to_workdir(true);

    let statuses = repo.statuses(Some(&mut opts))?;

    let is_dirty = statuses.iter().any(|s| {
        s.status().intersects(
            git2::Status::WT_MODIFIED
                | git2::Status::WT_DELETED
                | git2::Status::WT_RENAMED
                | git2::Status::WT_TYPECHANGE
        )
    });

    let is_staged = statuses.iter().any(|s| {
        s.status().intersects(
            git2::Status::INDEX_NEW
                | git2::Status::INDEX_MODIFIED
                | git2::Status::INDEX_DELETED
                | git2::Status::INDEX_RENAMED
                | git2::Status::INDEX_TYPECHANGE
        )
    });

    // ... build rest
}
```

**Acceptance:**

- [ ] `is_dirty` retorna `true` ou `false` (JSON boolean, não string)
- [ ] `is_staged` retorna `true` ou `false`
- [ ] `has_untracked` retorna `true` ou `false`
- [ ] `cargo test -p brainiak-git` passa
- [ ] `cargo check --workspace` passa

---

### MCP-5902: Corrigir indexação FTS5 de eventos e audit log

**Priority:** P1
**Type:** Bug fix
**Effort:** M (4h)
**Files:**

- `crates/brainiak-memory/src/store.rs` — verificar triggers FTS5
- `crates/brainiak-audit/src/lib.rs` — verificar triggers FTS5
- `crates/brainiak-memory/src/migrations.rs` — **NOVO** — migration para criar triggers + rebuild

**Problem:**
`search_event_memory` e `search_audit_log` retornam 0 resultados apesar de eventos serem criados via `record_memory_event` e `upsert_memory_event`. O log de auditoria também não está populando.

**Solution:**

#### Pesquisa base

- **SQLite FTS5** (`sqlite.org/fts5.html`): External content tables requerem triggers para sincronizar o índice FTS com a tabela fonte. Se triggers forem criados APÓS dados existirem, as rows existentes NÃO são indexadas. É necessário rodar `INSERT INTO ft(ft) VALUES('rebuild')` para indexar dados existentes.
- **Tokenizers**: `unicode61` (default), `ascii`, `porter`, `trigram`. Para código, `unicode61` com `remove_diacritics 1` é adequado.
- **Integrity check**: `INSERT INTO ft(ft) VALUES('integrity-check')` verifica consistência.

#### Diagnóstico

1. Verificar se as tabelas FTS5 existem no schema
2. Verificar se triggers INSERT/UPDATE/DELETE existem
3. Se triggers foram criados após dados, rodar `rebuild`
4. Verificar se a query de busca usa a tabela FTS correta

#### Fix

```sql
-- Migration: criar triggers ANTES de inserir dados

-- Para events
CREATE TRIGGER IF NOT EXISTS events_fts_ai AFTER INSERT ON events BEGIN
    INSERT INTO events_fts(rowid, content) VALUES (new.rowid, new.content);
END;
CREATE TRIGGER IF NOT EXISTS events_fts_ad AFTER DELETE ON events BEGIN
    INSERT INTO events_fts(events_fts, rowid, content) VALUES('delete', old.rowid, old.content);
END;
CREATE TRIGGER IF NOT EXISTS events_fts_au AFTER UPDATE ON events BEGIN
    INSERT INTO events_fts(events_fts, rowid, content) VALUES('delete', old.rowid, old.content);
    INSERT INTO events_fts(rowid, content) VALUES (new.rowid, new.content);
END;

-- Para audit_log
CREATE TRIGGER IF NOT EXISTS audit_fts_ai AFTER INSERT ON audit_log BEGIN
    INSERT INTO audit_fts(rowid, content) VALUES (new.rowid, new.content);
END;
CREATE TRIGGER IF NOT EXISTS audit_fts_ad AFTER DELETE ON audit_log BEGIN
    INSERT INTO audit_fts(audit_fts, rowid, content) VALUES('delete', old.rowid, old.content);
END;
CREATE TRIGGER IF NOT EXISTS audit_fts_au AFTER UPDATE ON audit_log BEGIN
    INSERT INTO audit_fts(audit_fts, rowid, content) VALUES('delete', old.rowid, old.content);
    INSERT INTO audit_fts(rowid, content) VALUES (new.rowid, new.content);
END;

-- Rebuild para indexar dados existentes
INSERT INTO events_fts(events_fts) VALUES('rebuild');
INSERT INTO audit_fts(audit_fts) VALUES('rebuild');

-- Integrity check
INSERT INTO events_fts(events_fts) VALUES('integrity-check');
INSERT INTO audit_fts(audit_fts) VALUES('integrity-check');
```

#### Alternativa: Direct FTS5 tables

Se o problema persistir com external content tables, migrar para direct FTS5 tables (dados armazenados diretamente na tabela FTS, eliminando o problema de sincronização de triggers):

```sql
CREATE VIRTUAL TABLE events_fts USING fts5(
    content,
    event_type UNINDEXED,
    workspace_id UNINDEXED,
    tokenize = 'unicode61 remove_diacritics 1'
);
```

**Acceptance:**

- [ ] `search_event_memory` retorna eventos criados via `record_memory_event`
- [ ] `search_audit_log` retorna operações executadas
- [ ] Eventos são imediatamente buscáveis após criação (não requer restart)
- [ ] `integrity-check` passa sem erros
- [ ] `cargo test -p brainiak-memory` passa
- [ ] `cargo test -p brainiak-audit` passa
- [ ] `cargo check --workspace` passa

---

### MCP-5903: Corrigir persistência de subagent profiles

**Priority:** P1
**Type:** Bug fix
**Effort:** M (3h)
**Files:**

- `crates/brainiak-subagents/src/lib.rs` — verificar persistência
- `crates/brainiak-subagents/src/store.rs` — verificar query de listagem
- `crates/brainiak-mcp/src/tools/subagents.rs` — verificar fluxo configure → list

**Problem:**
`configure_subagent` retorna `configured: true`, mas `list_subagents` ainda retorna 0 perfis. O perfil configurado não aparece na listagem.

**Solution:**

#### Pesquisa base

- **Profile persistence patterns**: YAML para config estática + SQLite para runtime state. Atomic writes (write to temp, rename). Cache in-memory com `RwLock<HashMap>`.
- **MCP spec**: não define agent/subagent profile persistence — é concern de implementação.

#### Diagnóstico

1. Verificar se `configure_subagent` realmente persiste o perfil (file write ou DB insert)
2. Verificar se `list_subagents` lê da mesma fonte que `configure_subagent` escreve
3. Possível causa: `configure_subagent` escreve em arquivo YAML mas `list_subagents` lê de SQLite (ou vice-versa)
4. Possível causa: perfil salvo em memória mas não persistido em disco/DB

#### Fix

```rust
// Garantir que configure e list usam a mesma fonte de dados
pub fn configure_subagent(config: &SubagentConfig, store: &SubagentStore) -> Result<()> {
    store.save(config)?;  // Persiste em SQLite
    Ok(())
}

pub fn list_subagents(store: &SubagentStore) -> Result<Vec<SubagentProfile>> {
    store.list_all()  // Lê de SQLite
}
```

SQLite table:

```sql
CREATE TABLE IF NOT EXISTS subagent_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    config_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
```

**Acceptance:**

- [ ] `list_subagents` retorna perfis criados via `configure_subagent`
- [ ] Perfis persistem após restart do servidor MCP
- [ ] `cargo test -p brainiak-subagents` passa
- [ ] `cargo check --workspace` passa

---

### MCP-5904: Implementar detecção de project_id e hub files no get_workspace_orientation

**Priority:** P2
**Type:** Feature
**Effort:** M (4h)
**Files:**

- `crates/brainiak-mcp/src/tools/orientation.rs` — implementar detecção
- `crates/brainiak-indexer/src/lib.rs` — calcular hub files

**Problem:**
`get_workspace_orientation` retorna `project_id: null` e `top_files`/`hub_files` vazios apesar de 13059 símbolos indexados.

**Solution:**

#### Pesquisa base

- **Aider repo map**: graph ranking (PageRank-like) para identificar arquivos mais referenciados — estes são os "hub files"
- **Import graph**: `IndexOutput.import_graph` já tem os dados de dependência entre arquivos
- **Project detection**: procurar por `Cargo.toml`, `package.json`, `pyproject.toml` no root do workspace

#### 1. Project ID detection

```rust
fn detect_project_id(workspace_root: &Path) -> Option<String> {
    // Procurar por manifestos de projeto
    if workspace_root.join("Cargo.toml").exists() {
        // Ler [package].name do Cargo.toml
        let cargo_toml = fs::read_to_string(workspace_root.join("Cargo.toml"))?;
        extract_cargo_package_name(&cargo_toml)
    } else if workspace_root.join("package.json").exists() {
        let pkg = fs::read_to_string(workspace_root.join("package.json"))?;
        serde_json::from_str::<serde_json::Value>(&pkg)?["name"].as_str().map(String::from)
    } else {
        None
    }
}
```

#### 2. Hub files (PageRank-like)

```rust
fn calculate_hub_files(index: &IndexOutput, top_n: usize) -> Vec<HubFile> {
    // Contar quantas vezes cada arquivo é importado por outros
    let mut import_counts: HashMap<&str, usize> = HashMap::new();
    for (_, imports) in &index.import_graph {
        for imported in imports {
            *import_counts.entry(imported.as_str()).or_default() += 1;
        }
    }

    // Ordenar por número de importações (desc)
    import_counts
        .into_iter()
        .sorted_by(|a, b| b.1.cmp(&a.1))
        .take(top_n)
        .map(|(path, count)| HubFile {
            path: path.to_string(),
            import_count: count,
        })
        .collect()
}
```

#### 3. Top files (by symbol count)

```rust
fn calculate_top_files(index: &IndexOutput, top_n: usize) -> Vec<TopFile> {
    index.files
        .iter()
        .sorted_by(|a, b| b.symbol_count.cmp(&a.symbol_count))
        .take(top_n)
        .map(|f| TopFile {
            path: f.path.clone(),
            symbol_count: f.symbol_count,
        })
        .collect()
}
```

**Acceptance:**

- [ ] `project_id` retorna o nome do projeto (ex: "brainiak-memory-system")
- [ ] `top_files` retorna os 5 arquivos com mais símbolos
- [ ] `hub_files` retorna os 5 arquivos mais importados
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-5905: Implementar suggested_health_checks no preview_patch

**Priority:** P2
**Type:** Feature
**Effort:** S (2h)
**Files:**

- `crates/brainiak-mcp/src/tools/patch.rs` — implementar sugestões

**Problem:**
`preview_patch` retorna `suggested_health_checks: null`. Deveria sugerir health checks baseados na linguagem do arquivo modificado.

**Solution:**

```rust
fn suggest_health_checks(patch_diff: &str) -> Vec<HealthCheckSuggestion> {
    let mut suggestions = Vec::new();

    // Detectar linguagem pelos caminhos de arquivo no diff
    if patch_diff.contains(".rs") {
        suggestions.push(HealthCheckSuggestion {
            check: "cargo_check".into(),
            command: "cargo check --workspace".into(),
            reason: "Rust file modified".into(),
        });
        suggestions.push(HealthCheckSuggestion {
            check: "cargo_test".into(),
            command: "cargo test --workspace".into(),
            reason: "Rust file modified".into(),
        });
        suggestions.push(HealthCheckSuggestion {
            check: "cargo_clippy".into(),
            command: "cargo clippy --workspace -- -D warnings".into(),
            reason: "Rust file modified".into(),
        });
    }

    if patch_diff.contains(".ts") || patch_diff.contains(".tsx") {
        suggestions.push(HealthCheckSuggestion {
            check: "tsc".into(),
            command: "npx tsc --noEmit".into(),
            reason: "TypeScript file modified".into(),
        });
    }

    if patch_diff.contains(".tsx") || patch_diff.contains(".jsx") {
        suggestions.push(HealthCheckSuggestion {
            check: "vitest".into(),
            command: "npx vitest run".into(),
            reason: "React component modified".into(),
        });
    }

    suggestions
}
```

**Acceptance:**

- [ ] `suggested_health_checks` retorna lista não-vazia para patches em `.rs`
- [ ] Sugestões incluem `cargo_check`, `cargo_test`, `cargo_clippy` para Rust
- [ ] Sugestões incluem `tsc`, `vitest` para TypeScript/React
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-5906: Documentar fluxo apply_patch e valores de node_kind

**Priority:** P2
**Type:** Documentation
**Effort:** S (2h)
**Files:**

- `crates/brainiak-mcp/src/tools/patch.rs` — adicionar docs no schema
- `crates/brainiak-mcp/src/tools/files.rs` — documentar valores de `node_kind`
- `crates/brainiak-mcp/src/schema.rs` — atualizar descrições das tools

**Problem:**

1. O fluxo obrigatório `preview_patch → run_health_checks → apply_patch` (com `staging_id` + `health_token`) não está documentado
2. `node_kind` deve ser keyword do Rust (`fn`, `struct`), não nome semântico (`function`, `class`) — mas isso não está documentado

**Solution:**

#### 1. Documentar fluxo apply_patch

Atualizar a descrição da tool `apply_patch` no schema:

```rust
ToolSchema {
    name: "apply_patch",
    description: "Apply a unified diff patch to a file. \
        \n\n**Required flow:** \
        \n1. Call `preview_patch` to get a `staging_id` \
        \n2. Call `run_health_checks` to get a `health_token` \
        \n3. Call `apply_patch` with both `staging_id` and `health_token` \
        \n\nThis 3-step flow ensures patches are validated before application.",
    ..
}
```

#### 2. Documentar valores de node_kind

Atualizar a descrição do parâmetro `node_kind`:

```rust
ParameterSchema {
    name: "node_kind",
    description: "Type of AST node to find. Accepted values (semantic names): \
        `function`, `struct`, `enum`, `trait`, `impl`, `module`, `macro`. \
        \n\nAlso accepts Rust keywords as aliases: `fn` → `function`, \
        `struct` → `struct`, `impl` → `impl`, etc.",
    ..
}
```

#### 3. Aceitar ambos keywords e nomes semânticos

Após o Sprint 58 (MCP-5801), o parser tree-sitter usará nomes semânticos. Mas para backward compatibility, aceitar ambos:

```rust
fn normalize_node_kind(kind: &str) -> &str {
    match kind {
        "fn" | "function" => "function",
        "struct" => "struct",
        "enum" => "enum",
        "trait" => "trait",
        "impl" => "impl",
        "mod" | "module" => "module",
        "macro" => "macro",
        other => other,
    }
}
```

**Acceptance:**

- [ ] Descrição do `apply_patch` documenta o fluxo de 3 passos
- [ ] Descrição do `node_kind` lista valores aceitos
- [ ] `replace_ast_node` aceita tanto `function` quanto `fn`
- [ ] `cargo check --workspace` passa

---

### MCP-5907: Corrigir classificação de arquivos de teste no get_related_tests

**Priority:** P2
**Type:** Bug fix
**Effort:** S (2h)
**Files:**

- `crates/brainiak-indexer/src/lib.rs` — melhorar classificação de testes
- `crates/brainiak-mcp/src/tools/files.rs` — verificar query de testes

**Problem:**
`get_related_tests` retorna 0 resultados para `target = "registry"` apesar do workspace ter arquivos `*_test.rs` que deveriam ser encontrados.

**Solution:**

#### Diagnóstico

1. Verificar se o indexador classifica arquivos `*_test.rs` como test files
2. Verificar se a query de `get_related_tests` busca pela classificação correta
3. Possível causa: indexador não marca arquivos como "test" ou a query busca por um campo diferente

#### Fix

```rust
// No indexador: classificar arquivos de teste
fn is_test_file(path: &str) -> bool {
    path.ends_with("_test.rs")
        || path.ends_with(".test.ts")
        || path.ends_with(".test.tsx")
        || path.ends_with(".spec.ts")
        || path.ends_with(".spec.tsx")
        || path.ends_with("_test.go")
        || path.contains("/test/")
        || path.contains("/tests/")
}

// Adicionar campo is_test ao FileEntry
#[derive(Serialize)]
struct FileEntry {
    path: String,
    symbol_count: usize,
    is_test: bool,  // NOVO
}
```

```rust
// Na tool get_related_tests: buscar arquivos de teste relacionados
fn find_related_tests(target: &str, index: &IndexOutput) -> Vec<TestFile> {
    index.files
        .iter()
        .filter(|f| f.is_test)
        .filter(|f| {
            // Arquivo de teste relacionado ao target
            f.path.contains(target)
                || f.path.contains(&target.replace('-', "_"))
        })
        .map(|f| TestFile {
            path: f.path.clone(),
            test_count: f.symbol_count,
        })
        .collect()
}
```

**Acceptance:**

- [ ] `get_related_tests` retorna arquivos `*_test.rs` para targets válidos
- [ ] Indexador marca arquivos de teste com `is_test: true`
- [ ] `cargo test -p brainiak-indexer` passa
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

## 4. Story Points

| Ticket    | Points | Owner | Wave             |
| --------- | ------ | ----- | ---------------- |
| MCP-5901  | 2      | —     | 1 (independente) |
| MCP-5902  | 4      | —     | 1 (independente) |
| MCP-5903  | 3      | —     | 1 (independente) |
| MCP-5904  | 4      | —     | 1 (independente) |
| MCP-5905  | 2      | —     | 1 (independente) |
| MCP-5906  | 2      | —     | 1 (independente) |
| MCP-5907  | 2      | —     | 1 (independente) |
| **Total** | **19** |       |                  |

---

## 5. Dependency Map

```
Wave 1 (parallel): MCP-5901, MCP-5902, MCP-5903, MCP-5904
  — Todos independentes (diferentes crates/arquivos)
  — MCP-5901 modifica brainiak-git + brainiak-mcp/tools/git.rs
  — MCP-5902 modifica brainiak-memory + brainiak-audit
  — MCP-5903 modifica brainiak-subagents
  — MCP-5904 modifica brainiak-mcp/tools/orientation.rs + brainiak-indexer
  — Max 2 paralelos (limite Umans), usar DeepSeek V4 Flash para demais

Wave 2 (parallel): MCP-5905, MCP-5906, MCP-5907
  — MCP-5905 modifica brainiak-mcp/tools/patch.rs
  — MCP-5906 modifica brainiak-mcp/schema.rs + tools/files.rs
  — MCP-5907 modifica brainiak-indexer + brainiak-mcp/tools/files.rs
  — MCP-5906 e MCP-5907 podem conflitar em files.rs — serializar
```

---

## 6. What Was Deferred

| Item                                   | Reason                                     | Next Sprint |
| -------------------------------------- | ------------------------------------------ | ----------- |
| `outputSchema` MCP para todas as tools | Requer mudança no schema de todas as tools | Backlog     |
| Command allowlist para terminal tools  | Requer design de segurança                 | Sprint 60+  |
| Rate limiting para terminal tools      | Requer infraestrutura de rate limiting     | Sprint 60+  |
| LSP integration para symbol resolution | Complexidade alta                          | Backlog     |
| Incremental parsing para file watcher  | Otimização                                 | Sprint 60+  |

---

## 7. Research References

| Topic                 | Source                             | Key Finding                                                          |
| --------------------- | ---------------------------------- | -------------------------------------------------------------------- |
| SQLite FTS5           | sqlite.org/fts5.html               | Triggers before data, `rebuild` for late triggers, `integrity-check` |
| git2 crate            | docs.rs/git2                       | `Status::intersects()` for is_dirty/is_staged, `StatusOptions`       |
| Serde bool            | serde.rs/custom-serialization.html | `bool` serializes as `true`/`false`; never manual JSON               |
| MCP structuredContent | MCP spec 2025-06-18                | `outputSchema` for machine-parseable results                         |
| Profile persistence   | General best practices             | YAML for config + SQLite for runtime; atomic writes                  |
| Aider repo map        | aider.chat/2023/10/22/repomap.html | Graph ranking (PageRank-like) for hub files                          |
| MCP audit logging     | MCP spec 2025-06-18                | Log tool usage, sanitize sensitive args, session correlation         |

