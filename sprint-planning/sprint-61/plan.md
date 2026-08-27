# Sprint 61: Dead Code Cleanup — Remove Unused Code & Suppressions

> **Date:** 2026-07-13
> **Sprint:** 61
> **Theme:** Remover todo dead code silenciado por `#[allow(dead_code)]` e `#[allow(unused)]` — eliminar código não utilizado ou restaurar uso onde apropriado
> **Duration:** 1 week
> **Dependencies:** Sprint 60 (MCP Tools Post-v5 Fixes)
> **Status:** ⏳ Planned

> **Historical note:** Commit `b7d4318` implemented TF-IDF themes, multi-language parsers, pagination, tiered cache, and output schemas. It does not match this dead-code cleanup plan; the cleanup scope remains pending until a matching implementation commit is identified.
> **Audit Reference:** `cargo clippy --workspace` scan de `#[allow(dead_code)]` / `#[allow(unused)]`

---

## 1. Executive Summary

Um scan do workspace encontrou **17 ocorrências** de `#[allow(dead_code)]` ou `#[allow(unused)]` em **12 arquivos** across **9 crates**. Estas supressões escondem código que foi escrito mas nunca usado, ou que deixou de ser usado após refactors. Cada ocorrência precisa ser avaliada:

- **Remover** o código morto que não tem valor futuro
- **Restaurar o uso** do código que deveria estar sendo usado (bug de wiring)
- **Documentar** com `#[allow(dead_code)]` + comentário justificando quando o código é intencionalmente mantido (ex: API pública futura, platform-specific code)

**Categorias identificadas:**

| Categoria                                  | Ocorrências | Ação                                    |
| ------------------------------------------ | :---------: | --------------------------------------- |
| Código morto — função nunca chamada        |      4      | Remover                                 |
| Campo de struct nunca lido                 |      4      | Remover ou usar                         |
| Função de detecção duplicada               |      3      | Consolidar ou remover                   |
| Guard fields mantidos por lifetime         |      2      | Documentar (intencional)                |
| Import hack para suprimir warning          |      1      | Remover                                 |
| `#![allow(dead_code)]` module-level        |      1      | Remover e corrigir individualmente      |
| `#[allow(unused_variables)]` feature-gated |      1      | Manter (necessário para feature gates)  |
| Campo de enum nunca construído             |      1      | Já corrigido no Sprint 60 (documentado) |

---

## 2. Goals & Objectives

| #   | Goal                                                       | KPI                                            | Audit Gap Addressed |
| --- | ---------------------------------------------------------- | ---------------------------------------------- | ------------------- |
| G1  | Remover funções mortas nunca chamadas                      | 0 funções com `#[allow(dead_code)]` removíveis | 4 ocorrências       |
| G2  | Remover campos de struct nunca lidos                       | 0 campos com `#[allow(dead_code)]` removíveis  | 4 ocorrências       |
| G3  | Consolidar funções de detecção duplicadas                  | 0 duplicatas em `detect.rs`                    | 3 ocorrências       |
| G4  | Remover hack de import em `conversation_graph.rs`          | 0 hacks de import                              | 1 ocorrência        |
| G5  | Remover `#![allow(dead_code)]` module-level em `native.rs` | 0 supressões module-level                      | 1 ocorrência        |
| G6  | Documentar supressões intencionais (lifetime guards)       | 2 supressões com comentário justificativo      | 2 ocorrências       |
| G7  | Manter `#[allow(unused_variables)]` em feature gates       | 1 supressão documentada                        | 1 ocorrência        |

---

## 3. Tickets

---

### CLN-6101: Remover funções mortas nunca chamadas

**Priority:** P1
**Type:** Cleanup
**Effort:** S (2h)
**Files:**

- `crates/brainiak-api/src/lib.rs` — linha 227: `is_trusted()` método
- `crates/brainiak-conversations/src/lib.rs` — linha 304: `import_single_vscode_chat_session()`
- `crates/brainiak-mcp/src/tools/context.rs` — linha 16: `storage_small_search()`
- `crates/brainiak-mcp/src/tools/memory.rs` — linha 437: `consolidate_intelligent()`

**Problem:**

Quatro funções marcadas com `#[allow(dead_code)]` nunca são chamadas em nenhum lugar do código:

1. **`TrustedProxies::is_trusted()`** (`brainiak-api/src/lib.rs:227`) — Método de verificação de IP confiável que nunca é chamado. O middleware de rate limiting não usa trusted proxies.

2. **`import_single_vscode_chat_session()`** (`brainiak-conversations/src/lib.rs:304`) — Função de importação de sessão de chat do VS Code que nunca é chamada. Provavelmente um recurso planejado mas não integrado.

3. **`storage_small_search()`** (`brainiak-mcp/src/tools/context.rs:16`) — Função auxiliar de busca que nunca é chamada. Substituída por `hybrid_search_episodes` no fluxo de context pack.

4. **`consolidate_intelligent()`** (`brainiak-mcp/src/tools/memory.rs:437`) — Função de consolidação de memória que NUNCA é chamada pelo `consolidate_memory_tool`. **Isto pode ser a causa raiz do bug MCP-6001** — a tool deveria estar usando `consolidate_intelligent()` mas usa `consolidate_intelligent()` indiretamente? Verificar se a função é chamada.

**Solution:**

Para cada função:

1. **Verificar se a função é realmente não utilizada** (pode ser chamada via reflection, macro, ou test):

   ```bash
   # Buscar referências
   grep -rn "is_trusted" crates/
   grep -rn "import_single_vscode_chat_session" crates/
   grep -rn "storage_small_search" crates/
   grep -rn "consolidate_intelligent" crates/
   ```

2. **Se não referenciada, remover a função inteira** junto com o `#[allow(dead_code)]`.

3. **Para `consolidate_intelligent()`**: Verificar se `consolidate_memory_tool()` deveria estar chamando esta função. Se sim, este é um bug de wiring (não apenas dead code) e deve ser corrigido no Sprint 60 (MCP-6001).

**Acceptance Criteria:**

- [ ] `is_trusted()` removida (ou restaurada se houver caller)
- [ ] `import_single_vscode_chat_session()` removida (ou restaurada se houver caller)
- [ ] `storage_small_search()` removida (ou restaurada se houver caller)
- [ ] `consolidate_intelligent()` — verificar wiring com `consolidate_memory_tool()`
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo test --workspace` passa

---

### CLN-6102: Remover campos de struct nunca lidos

**Priority:** P1
**Type:** Cleanup
**Effort:** S (1h)
**Files:**

- `crates/brainiak-api/src/lib.rs` — linha 2780: `theme` em `SaveSettingsRequest`
- `crates/brainiak-gateway/src/pipeline/mod.rs` — linha 138: `provider_router`
- `crates/brainiak-models/src/lib.rs` — linha 361: `pinning_verifier` em `OpenAiCompatibleClient`
- `crates/brainiak-mcp/src/registry.rs` — linha 35: `output_schema` em `ToolMeta`

**Problem:**

Quatro campos de struct marcados com `#[allow(dead_code)]` nunca são lidos:

1. **`SaveSettingsRequest.theme`** (`brainiak-api/src/lib.rs:2780`) — Campo `theme: Option<String>` que é desserializado mas nunca usado. O dashboard não tem funcionalidade de tema via API.

2. **`GatewayPipeline.provider_router`** (`brainiak-gateway/src/pipeline/mod.rs:138`) — Campo `ProviderRouter` armazenado mas nunca acessado. O router foi substituído por lógica inline.

3. **`OpenAiCompatibleClient.pinning_verifier`** (`brainiak-models/src/lib.rs:361`) — Verificador de certificate pinning armazenado mas nunca usado. O pinning é feito no builder, não no client.

4. **`ToolMeta.output_schema`** (`brainiak-mcp/src/registry.rs:35`) — Campo `Option<Value>` que existe mas é sempre `None`. **Nota:** O Sprint 60 (MCP-6007) planeja preencher este campo. Manter até lá.

**Solution:**

1. **`SaveSettingsRequest.theme`**: Remover o campo. Se o frontend envia `theme` no payload, o `#[serde(deny_unknown_fields)]` não está ativo, então a remoção é segura.

2. **`GatewayPipeline.provider_router`**: Remover o campo. Se o router não é usado, remover também a inicialização no construtor.

3. **`OpenAiCompatibleClient.pinning_verifier`**: Remover o campo. O pinning é feito no `reqwest::Client` builder, não no client runtime.

4. **`ToolMeta.output_schema`**: **NÃO remover** — o Sprint 60 (MCP-6007) vai preencher este campo. Apenas remover o `#[allow(dead_code)]` quando o campo começar a ser usado.

**Acceptance Criteria:**

- [ ] `SaveSettingsRequest.theme` removido (ou usado se houver necessidade)
- [ ] `GatewayPipeline.provider_router` removido (ou restaurado se houver uso)
- [ ] `OpenAiCompatibleClient.pinning_verifier` removido (ou restaurado se houver uso)
- [ ] `ToolMeta.output_schema` mantido (Sprint 60 vai preencher)
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo test --workspace` passa

---

### CLN-6103: Consolidar funções de detecção duplicadas em detect.rs

**Priority:** P2
**Type:** Refactor
**Effort:** S (1-2h)
**Files:**

- `crates/brainiak-mcp/src/utils/detect.rs` — linhas 4, 35, 40

**Problem:**

Três funções em `detect.rs` marcadas com `#[allow(dead_code)]`:

1. **`detect_workspace_from_cwd_explicit()`** (linha 4) — Detecta workspace a partir do CWD com option de explicit_cwd
2. **`detect_workspace_from_cwd()`** (linha 35) — Wrapper que chama `detect_workspace_from_cwd_explicit(base_dir, None)`
3. **`detect_project_from_cwd()`** (linha 40) — Detecta project a partir do CWD

Estas funções existem em `detect.rs` mas **as versões em `lib.rs`** (`detect_workspace_from_cwd_explicit` e `detect_project_from_cwd` em `lib.rs`) são as que são realmente usadas. As versões em `detect.rs` são duplicatas.

**Solution:**

1. **Verificar se as funções em `detect.rs` são duplicatas das em `lib.rs`**:

   ```bash
   grep -rn "detect_workspace_from_cwd" crates/brainiak-mcp/src/
   grep -rn "detect_project_from_cwd" crates/brainiak-mcp/src/
   ```

2. **Se duplicatas**: Remover as funções de `detect.rs` e garantir que `lib.rs` exporta as versões corretas.

3. **Se não duplicatas**: Consolidar as versões, mantendo a mais completa e removendo a outra.

**Acceptance Criteria:**

- [ ] Duplicatas identificadas e removidas
- [ ] Funções em `lib.rs` continuam funcionando
- [ ] `detect.rs` não tem `#[allow(dead_code)]`
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo test --workspace` passa

---

### CLN-6104: Remover hack de import em conversation_graph.rs

**Priority:** P2
**Type:** Cleanup
**Effort:** XS (15min)
**Files:**

- `crates/brainiak-storage/src/conversation_graph.rs` — linha 244

**Problem:**

Existe uma função hack `_ensure_storage_error_imported()` que existe apenas para suprimir um warning de unused import:

```rust
#[allow(dead_code)]
fn _ensure_storage_error_imported() -> StorageError {
    StorageError::NotFound(String::new())
}
```

Isso é um anti-pattern. Se `StorageError` não é usado, o import deve ser removido. Se é usado, o hack é desnecessário.

**Solution:**

1. Verificar se `StorageError` é usado no arquivo:

   ```bash
   grep -n "StorageError" crates/brainiak-storage/src/conversation_graph.rs
   ```

2. Se não usado: remover o import e a função hack.
3. Se usado: remover apenas a função hack (o import já é justificado pelo uso real).

**Acceptance Criteria:**

- [ ] Função `_ensure_storage_error_imported()` removida
- [ ] Import de `StorageError` ajustado (removido se não usado)
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa

---

### CLN-6105: Remover `#![allow(dead_code)]` module-level em native.rs

**Priority:** P2
**Type:** Cleanup
**Effort:** S (1h)
**Files:**

- `crates/brainiak-terminal/src/native.rs` — linha 2

**Problem:**

O arquivo `native.rs` tem `#![allow(dead_code)]` no nível do módulo, que suprime **todos** os warnings de dead code no arquivo inteiro. Isso esconde potenciais problemas.

O arquivo contém funções de detecção de shell nativo (`detect_shell()`, `which()`, etc.) com branches `#[cfg(unix)]` e `#[cfg(windows)]`. Em Windows, os branches Unix são dead code e vice-versa.

**Solution:**

1. **Substituir `#![allow(dead_code)]` por supressões granulares**:

```rust
// Remover: #![allow(dead_code)]

/// Detect the native shell to use.
pub fn detect_shell() -> PathBuf {
    // ...
    #[cfg(unix)]
    if let Ok(shell) = std::env::var("SHELL") {
        // ...
    }

    #[cfg(windows)]
    {
        // Windows-specific code
    }
    // ...
}

/// Unix-only `which` implementation.
#[cfg(unix)]
fn which(cmd: &str) -> Option<PathBuf> {
    // ...
}

/// Windows-only `which` implementation.
#[cfg(windows)]
fn which(cmd: &str) -> Option<PathBuf> {
    // ...
}
```

2. **Adicionar `#[cfg(unix)]` ou `#[cfg(windows)]`** em cada função que é platform-specific.

3. **Para funções usadas em ambas as plataformas**: garantir que a compilação condicional está correta.

**Acceptance Criteria:**

- [ ] `#![allow(dead_code)]` removido de `native.rs`
- [ ] Cada função platform-specific tem `#[cfg(unix)]` ou `#[cfg(windows)]`
- [ ] `cargo check --workspace` passa em Windows
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo test --workspace` passa

---

### CLN-6106: Documentar supressões intencionais (lifetime guards)

**Priority:** P3
**Type:** Documentation
**Effort:** XS (30min)
**Files:**

- `crates/brainiak-indexer/src/lib.rs` — linhas 1153, 1156: `WatchGuard.handle` e `WatchGuard.watcher`
- `crates/brainiak-mcp/src/lib.rs` — linha 1494: `AuthState::Awaiting` (já documentado no Sprint 60)

**Problem:**

Dois campos em `WatchGuard` são marcados com `#[allow(dead_code)]` porque são mantidos apenas pelo lifetime do guard (para manter o watcher ativo), mas nunca lidos diretamente. Isso é um padrão válido (RAII guard), mas o `#[allow(dead_code)]` não tem comentário justificativo.

**Solution:**

Adicionar comentário explicativo:

```rust
pub struct WatchGuard {
    stop: Arc<AtomicBool>,
    /// Join handle for the watcher thread. Never read — kept alive by the guard
    /// to ensure the thread is dropped when the guard is dropped (RAII pattern).
    #[allow(dead_code)] // RAII: field kept for lifetime, not read
    handle: Option<std::thread::JoinHandle<()>>,
    /// The notify watcher. Never read — kept alive by the guard to ensure
    /// file watching continues until the guard is dropped (RAII pattern).
    #[allow(dead_code)] // RAII: field kept for lifetime, not read
    watcher: Option<Box<dyn notify::Watcher>>,
}
```

**Acceptance Criteria:**

- [ ] `WatchGuard.handle` tem comentário `// RAII: field kept for lifetime, not read`
- [ ] `WatchGuard.watcher` tem comentário `// RAII: field kept for lifetime, not read`
- [ ] `AuthState::Awaiting` já documentado (Sprint 60)
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa

---

### CLN-6107: Documentar `#[allow(unused_variables)]` em feature gates

**Priority:** P3
**Type:** Documentation
**Effort:** XS (15min)
**Files:**

- `crates/brainiak-ast/src/registry.rs` — linha 85

**Problem:**

A função `register_builtin()` tem `#[allow(unused_variables)]` porque o parâmetro `reg` pode não ser usado quando todas as features de linguagem estão desativadas (compilação minimal). Isso é legítimo mas não documentado.

**Solution:**

Adicionar comentário explicativo:

```rust
/// Register built-in language backends based on enabled features.
/// The `reg` parameter may be unused when all language features are disabled
/// (minimal build). The `#[allow(unused_variables)]` suppresses the warning
/// for this configuration.
#[allow(unused_variables)] // reg may be unused when all lang-* features are off
fn register_builtin(reg: &mut LanguageRegistry) {
    #[cfg(feature = "lang-rust")]
    reg.register(Arc::new(crate::languages::rust::RustBackend));
    // ...
}
```

**Acceptance Criteria:**

- [ ] `register_builtin()` tem comentário explicando o `#[allow(unused_variables)]`
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa

---

## 4. Story Points

| Ticket    | Points  | Owner | Wave             |
| --------- | ------- | ----- | ---------------- |
| CLN-6101  | 2       | —     | 1 (independente) |
| CLN-6102  | 1       | —     | 1 (independente) |
| CLN-6103  | 2       | —     | 1 (independente) |
| CLN-6104  | 0.5     | —     | 1 (independente) |
| CLN-6105  | 1       | —     | 1 (independente) |
| CLN-6106  | 0.5     | —     | 2 (independente) |
| CLN-6107  | 0.5     | —     | 2 (independente) |
| **Total** | **7.5** |       |                  |

---

## 5. Dependency Map

```
Wave 1 (parallel): CLN-6101, CLN-6102, CLN-6103, CLN-6104, CLN-6105
  — Todos independentes (diferentes crates/arquivos)
  — CLN-6101 modifica brainiak-api, brainiak-conversations, brainiak-mcp/tools/context.rs, brainiak-mcp/tools/memory.rs
  — CLN-6102 modifica brainiak-api, brainiak-gateway, brainiak-models, brainiak-mcp/registry.rs
  — CLN-6103 modifica brainiak-mcp/utils/detect.rs
  — CLN-6104 modifica brainiak-storage/conversation_graph.rs
  — CLN-6105 modifica brainiak-terminal/native.rs
  — Conflito potencial: CLN-6101 e CLN-6102 ambos podem modificar brainiak-api/src/lib.rs — serializar
  — Max 2 paralelos (limite Umans)

Wave 2 (parallel): CLN-6106, CLN-6107
  — CLN-6106 modifica brainiak-indexer/lib.rs, brainiak-mcp/lib.rs
  — CLN-6107 modifica brainiak-ast/registry.rs
  — Independentes
```

---

## 6. Inventory Completo de `#[allow(dead_code)]` / `#[allow(unused)]`

| #   | Arquivo                                      | Linha | Tipo                         | Item                                      | Ação                          | Ticket   |
| --- | -------------------------------------------- | :---: | ---------------------------- | ----------------------------------------- | ----------------------------- | -------- |
| 1   | `brainiak-api/src/lib.rs`                    |  227  | `#[allow(dead_code)]`        | `TrustedProxies::is_trusted()`            | Remover                       | CLN-6101 |
| 2   | `brainiak-api/src/lib.rs`                    | 2780  | `#[allow(dead_code)]`        | `SaveSettingsRequest.theme`               | Remover                       | CLN-6102 |
| 3   | `brainiak-ast/src/registry.rs`               |  85   | `#[allow(unused_variables)]` | `register_builtin(reg)`                   | Documentar                    | CLN-6107 |
| 4   | `brainiak-conversations/src/lib.rs`          |  304  | `#[allow(dead_code)]`        | `import_single_vscode_chat_session()`     | Remover                       | CLN-6101 |
| 5   | `brainiak-gateway/src/pipeline/mod.rs`       |  138  | `#[allow(dead_code)]`        | `GatewayPipeline.provider_router`         | Remover                       | CLN-6102 |
| 6   | `brainiak-indexer/src/lib.rs`                | 1153  | `#[allow(dead_code)]`        | `WatchGuard.handle`                       | Documentar (RAII)             | CLN-6106 |
| 7   | `brainiak-indexer/src/lib.rs`                | 1156  | `#[allow(dead_code)]`        | `WatchGuard.watcher`                      | Documentar (RAII)             | CLN-6106 |
| 8   | `brainiak-mcp/src/lib.rs`                    | 1494  | `#[allow(dead_code)]`        | `AuthState::Awaiting`                     | ✅ Já documentado (Sprint 60) | —        |
| 9   | `brainiak-mcp/src/registry.rs`               |  35   | `#[allow(dead_code)]`        | `ToolMeta.output_schema`                  | Manter (Sprint 60 vai usar)   | CLN-6102 |
| 10  | `brainiak-mcp/src/tools/context.rs`          |  16   | `#[allow(dead_code)]`        | `storage_small_search()`                  | Remover                       | CLN-6101 |
| 11  | `brainiak-mcp/src/tools/memory.rs`           |  437  | `#[allow(dead_code)]`        | `consolidate_intelligent()`               | Verificar wiring              | CLN-6101 |
| 12  | `brainiak-mcp/src/utils/detect.rs`           |   4   | `#[allow(dead_code)]`        | `detect_workspace_from_cwd_explicit()`    | Consolidar                    | CLN-6103 |
| 13  | `brainiak-mcp/src/utils/detect.rs`           |  35   | `#[allow(dead_code)]`        | `detect_workspace_from_cwd()`             | Consolidar                    | CLN-6103 |
| 14  | `brainiak-mcp/src/utils/detect.rs`           |  40   | `#[allow(dead_code)]`        | `detect_project_from_cwd()`               | Consolidar                    | CLN-6103 |
| 15  | `brainiak-models/src/lib.rs`                 |  361  | `#[allow(dead_code)]`        | `OpenAiCompatibleClient.pinning_verifier` | Remover                       | CLN-6102 |
| 16  | `brainiak-storage/src/conversation_graph.rs` |  244  | `#[allow(dead_code)]`        | `_ensure_storage_error_imported()`        | Remover hack                  | CLN-6104 |
| 17  | `brainiak-terminal/src/native.rs`            |   2   | `#![allow(dead_code)]`       | Module-level                              | Remover, usar `#[cfg]`        | CLN-6105 |

---

## 7. What Was Deferred

| Item                                   | Reason                                                    | Next Sprint |
| -------------------------------------- | --------------------------------------------------------- | ----------- |
| `ToolMeta.output_schema` preenchimento | Sprint 60 (MCP-6007) já planeja preencher                 | Sprint 60   |
| `consolidate_intelligent()` wiring fix | Se for bug de wiring, é corrigido no Sprint 60 (MCP-6001) | Sprint 60   |
| Dashboard TypeScript dead code         | Requer scan separado com `tsc --noUnusedLocals`           | Sprint 62+  |
| `#[allow(clippy::*)]` supressões       | Requer auditoria separada de clippy lints                 | Backlog     |

---

## 8. Definition of Done

- [ ] CLN-6101: 4 funções mortas removidas (ou wiring corrigido)
- [ ] CLN-6102: 3 campos de struct removidos (1 mantido para Sprint 60)
- [ ] CLN-6103: 3 funções duplicadas em `detect.rs` consolidadas
- [ ] CLN-6104: Hack de import em `conversation_graph.rs` removido
- [ ] CLN-6105: `#![allow(dead_code)]` em `native.rs` removido, `#[cfg]` granular adicionado
- [ ] CLN-6106: 2 supressões RAII documentadas com comentário
- [ ] CLN-6107: 1 supressão de feature gate documentada
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo test --workspace` passa
- [ ] Health check: `pwsh -File scripts/health-check.ps1` — 7/7 gates pass
- [ ] Zero `#[allow(dead_code)]` sem comentário justificativo (exceto RAII guards e feature gates)
