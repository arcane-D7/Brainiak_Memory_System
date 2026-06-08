# Brainiak MCP — Plano de Ação: Recomendações do Usuário

> **Data:** 2026-06-08  
> **Baseado em:** `Recomendations/Recomendations.md` + análise de código vivo do `crates/brainiak-mcp/src/lib.rs` (2.500+ linhas) + `MCP_TOOLS.md`  
> **Autor:** Análise via SubAgent + verificação direta de código

---

## Resumo Executivo

O Brainiak MCP está funcional com **22 tools implementadas** em `handle_tool()`, mas só **13 são anunciadas** no `tools/list`. O documento `MCP_TOOLS.md` ainda menciona "12 tools" (número desatualizado). Existem **3 problemas de alto impacto** (H1–H3) e ~10 melhorias de robustez documentadas abaixo.

---

## 1. Inventário Real (verificado no código)

### 1.1 Tools Anunciadas em `mcp_tools_manifest()` (13)

| # | Tool | Categoria | Status |
|---|------|-----------|--------|
| 1 | `prepare_context_pack` | Contexto | ✅ Implementada |
| 2 | `get_workspace_orientation` | Contexto | ✅ Implementada |
| 3 | `find_symbol` | Busca | ✅ Implementada |
| 4 | `find_file_by_intent` | Busca | ✅ Implementada |
| 5 | `search_workspace` | Busca | ✅ Implementada |
| 6 | `get_related_tests` | Busca | ✅ Implementada |
| 7 | `search_workspace_memory` | Memória | ✅ Implementada |
| 8 | `search_global_knowledge` | Memória | ✅ Implementada |
| 9 | `preview_patch` | Operações | ✅ Implementada (parser-only) |
| 10 | `run_task` | Operações | ✅ Implementada |
| 11 | `record_memory_event` | Memória | ✅ Implementada |
| 12 | `consolidate_memory` | Memória | ✅ Implementada |
| 13 | `list_subagents` | Audit | ✅ Implementada |

> **MCP_TOOLS.md** diz "12 total" mas lista 13 — o número no heading está desatualizado.

### 1.2 Implementadas em `handle_tool()` mas NÃO Anunciadas (9)

| # | Tool | Descrição | Risco |
|---|------|-----------|-------|
| 14 | `search_conversations` | Busca histórico de conversas | Baixo — funcional, mas oculta |
| 15 | `search_event_memory` | Busca em event_memory (Phase 6) | Baixo — funcional, mas oculta |
| 16 | `configure_subagent` | Cria/salva perfil + gera config IDE | Médio — recebe JSON cru sem validação |
| 17 | `run_doctor` | Health check do workspace | Baixo — diagnóstico útil |
| 18 | `search_audit_log` | Consulta audit log | Baixo — auditoria |
| 19 | `run_backup` | Backup criptografado | Baixo — operacional |
| 20 | `list_backups` | Lista backups | Baixo — operacional |
| 21 | `git_status` | Estado do git | Baixo — utilidade |
| 22 | `upsert_memory_event` | Upsert com deduplicação semântica | Médio — mais seguro que `record_memory_event` puro |

---

## 2. Problemas de Alto Impacto (H1–H3)

### 🔴 H1: `preview_patch` é só um parser de diff

**Local:** `lib.rs:510–580` (match arm `"preview_patch"`)
**O que faz hoje:**
- Parsea unified diff do campo `"patch"`
- Conta `additions`/`deletions`
- Detecta destrutivo via `+++ /dev/null` e `deleted file mode`
- Heurística: `requires_approval` se `is_destructive || deletions > 50`

**O que NÃO faz:**
- ❌ Não aplica o diff em cópia temporária
- ❌ Não detecta tipo de projeto (Rust/Node/Python/Go)
- ❌ Não roda health checks (`cargo check`, `tsc --noEmit`, etc.)
- ❌ Não retorna `staging_id` ou estrutura intermediária

**Impacto direto:** O Safe Coder foi projetado com fluxo "stage → typecheck → auto-correção → aplicar", mas o MCP não oferece nenhuma dessas primitivas. O agent teria que improvisar com ferramentas externas do host.

**Ação de código:**
```
Componentes a implementar:
1. preview_patch v2:
   - Input: patch (string), maybe workspace_id
   - Output: + staging_id, project_type, health_checks[]
   - Behavior: cria /tmp/brainiak-staging/<staging_id>/, copia arquivos afetados, aplica diff

2. run_health_checks (nova tool):
   - Input: staging_id
   - Output: [{ check, status, output }], health_token (opaque)
   - Behavior: detecta projeto, roda checks apropriados na staging tree

3. apply_patch (nova tool):
   - Input: staging_id, health_token
   - Output: { applied: bool, files_written: [...] }
   - Behavior: valida health_token, copia da staging para real, limpa staging

4. read_file (nova tool) — leitura básica para completar toolkit:
   - Input: file_path, maybe offset/limit
   - Output: { content, lines_read, truncated }

5. write_file (nova tool) — escrita direta (com policy gate):
   - Input: file_path, content (string), create_if_missing (bool)
   - Output: { written: bool }
   - Restrição: bloquear paths protegidos (.env, .ssh, etc.)
```

---

### 🔴 H2: Não existe `apply_patch` nem `read_file`/`write_file`

**Status:** Confirmado via grep no `lib.rs` — zero matches para `apply_patch`, `read_file`, `write_file`.

**Impacto:** O agent que usa `preview_patch` fica órfão — analisa o diff mas não aplica. Depende de ferramentas do host (VS Code, Claude Code, etc.) para escrever arquivos, criando acoplamento indesejado.

**Ação:** Implementar as 3 tools acima. `apply_patch` deve ser **gated** por health_token para forçar validate-before-apply na camada MCP, não só no prompt.

---

### 🔴 H3: Drift entre anúncio, implementação e documentação

**Local:** `mcp_tools_manifest()` (lib.rs:~2032) vs `handle_tool()` match (~269) vs `MCP_TOOLS.md`.

**Matriz de divergência:**

| Fonte | Tools | Divergência |
|-------|-------|-------------|
| `MCP_TOOLS.md` | 13 listadas, heading diz "12" | Heading desatualizado |
| `mcp_tools_manifest()` | 13 anunciadas | `consolidate_memory` anunciada, mas `search_conversations`...`upsert_memory_event` não |
| `handle_tool()` match | 22 implementadas | 9 escondidas |

> **Nota:** O subagente reportou que `list_subagents` está no manifest e no `MCP_TOOLS.md` (categoria Audit & Backup), mas a contagem do heading "12 total" está errada.

**Ação de código:**

Opção A — **Registro único (ideal longo prazo):**
Criar uma `struct ToolRegistry` (ou `macro_rules!`) onde cada tool é definida UMA vez com:
- nome, descrição, schema de input
- ponteiro para handler (função ou arm do match)
- flag `public: bool` (se aparece em `tools/list`)

O `mcp_tools_manifest()` itera em `ToolRegistry::public_tools()` e `handle_tool()` faz dispatch via `registry.get(tool_name).handler()`.

Opção B — **Sincronização manual (curto prazo):**
1. Adicionar as 9 tools ocultas ao `mcp_tools_manifest()` (todas public).
2. Atualizar `MCP_TOOLS.md` para "22 tools total" com as 9 em nova seção "Audit & Operations".
3. Corrigir heading de "12" para "22".

Opção C — **Esconder explicitamente:**
Marcar as 9 como `"private": true` nos schemas, criar canal admin (tool `list_unstable_tools`), documentar em `MCP_TOOLS_UNSTABLE.md`.

**Recomendação:** Começar com B (públicas), depois migrar para A com macro.

---

## 3. Avaliação Tool a Tool (com linhas de código)

### 3.1 `prepare_context_pack` — ⭐ entry point (delegates to prepare_context_pack fn, ~1256)

- **Forte:** Orquestra indexação + memória + grafo + snippets + política + orçamento de tokens + rerank. Excelente design.
- **Sugestão:** Adicionar campo `summary_only` (bool) e `max_tokens` ao input, para retornar `inline_summary` separado do `full_pack`. Isso resolve o bug "subAgent responde com arquivo" quando o host materializa payload grande.

### 3.2 `get_workspace_orientation` (lib.rs:~1501)

- **Forte:** Detecta `project_id` a partir do CWD, lista todos os projetos disponíveis, top files, hubs de import.
- **Fraco:** Sem frescor do índice.
- **Ação (codigo):** Adicionar `index_status: { last_indexed_at: Option<String>, stale: bool, file_count: usize }` ao output JSON. A `IndexOutput` já carrega os dados; é só expor.

### 3.3 `find_symbol` (inline, ~315)

- **Forte:** Filtra por `project_root_prefix`, consistência de escopo.
- **Fraco:** Sem score, sem limit configurável (hoje pega tudo que bate no prefixo).
- **Ação (codigo):** Aceitar `limit` e `fuzzy` no inputSchema; retornar `score`/`kind` ordenado.

### 3.4 `find_file_by_intent` (inline, ~332)

- **Forte:** Limite de 8, busca NL.
- **Fraco:** Limite hardcoded, sem score.
- **Ação (codigo):** Parametrizar `limit` e expor score.

### 3.5 `search_workspace` (lib.rs:348–380)

- **Estado hoje:**
  ```rust
  let query = request.args.get("query").and_then(|v| v.as_str()).unwrap_or_default().to_lowercase();
  let file_matches: Vec<_> = index.files.iter().filter(|f| f.to_lowercase().contains(&query)).take(10)...;
  let symbol_matches: Vec<_> = index.symbols.iter().filter(|s| s.name.to_lowercase().contains(&query)).take(10)...;
  ```
- **Problema:** Busca de substring O(n) em memória. Em repositórios grandes (milhares de arquivos/símbolos) isso é lento e sem ranking.
- **Recomendação (codigo):** Roteamento pro backend FTS/BM25 que já existe (`search_workspace_memory` usa isso). Unificar ou pelo menos aceitar `limit` e `kinds: ["file", "symbol"]`.

### 3.6 `get_related_tests` (inline, ~382)

- **Forte:** Simples e direto.
- **Fraco:** Não documenta a heurística. **Inconsistência:** não filtra por `project_id` enquanto `find_symbol` e `find_file_by_intent` filtram.
- **Ação (codigo):** Aplicar `project_root_prefix` no `related_tests` call; documentar heurística (match por nome? por import?); aceitar `limit`.

### 3.7 `search_workspace_memory` (lib.rs:388–425)

- **Forte:** Hybrid BM25 + embedding com fallback gracioso.
- **Fraco crítico:**
  ```rust
  let query_emb: Option<Vec<f32>> =
      tokio::runtime::Handle::try_current()
          .ok()
          .and_then(|handle| handle.block_on(try_embed_query(dp, query)));
  ```
  Se `handle_tool` rodar **dentro** de um runtime async (MCP stdio server usa async internamente em alguns caminhos), `block_on` no current handle causa **panic/deadlock**.
- **Ação (codigo):**
  1. Eliminar `block_on`. Tornar `handle_tool` ou caminho de embedding totalmente assíncrono (`await try_embed_query`).
  2. Parametrizar `limit` (hoje fixo em 20).
  3. Expor `match_kind` claro no output (hoje já vem de `hybrid_search_episodes`).

### 3.8 `search_global_knowledge` (~426)

- **Fraco:** Limite fixo 20.
- **Ação (codigo):** Parametrizar `limit`.

### 3.9 `preview_patch` (lib.rs:510–580) — 🔴 [ver H1 acima]

### 3.10 `run_task` (lib.rs:582–700)

- **Forte:** Sandbox + avaliação de política (load workspace policy, evaluate_task, audit logging triplo). Muito bem feito.
- **Fraco:** Não há tool para **listar** as tasks permitidas. O agent não sabe o que pode rodar.
- **Ação (codigo):**
  1. Nova tool `list_allowed_tasks` — retorna ids + descrições + se requer aprovação.
  2. Integrar com health checks (Sprint 2) para tasks de build/test.

### 3.11 `record_memory_event` (lib.rs:702–740)

- **Forte:** Dual write (`event_memory` Phase 6 + `memory_raw_events` legacy). Robusto.
- **Fracos:**
  1. Sem deduplicação — aceita duplicatas silenciosas.
  2. `event_type` aceita qualquer string. Hoje: `unwrap_or("agent.event")` — não valida contra enum.
  3. Sem scrub de segredos.
  4. Warning em stderr (`eprintln!("audit WARN...")`) mas retorna `ok:true` — estado parcial mascarado.
- **Ação (codigo):**
  1. Adicionar `dedupe_key` opcional ao input; retornar `{ created: bool, event_id }`.
  2. Validar `event_type` contra lista canônica: `[decision, observation, blocker, codebase_state, reverse_engineering, project_registration]`.
  3. Regex server-side para scrub de tokens/keys antes de persistir (padrões comuns: `sk-`, `ghp_`, `api_key`, `password`, `secret`).
  4. Refletir no output se raw event SECUNDÁRIO falhou: `raw_event_recorded: bool`.

### 3.12 `consolidate_memory` (lib.rs:753–840)

- **Forte:** Agrupa por type, cria episodes + facts.
- **Fraco:** Ausente de `MCP_TOOLS.md` (mas presente no manifest). `limit` default 50.
- **Ação (codigo):** Adicionar `dry_run` (bool) ao input para retornar preview do que seria consolidado sem gravar. Verificar e corrigir `MCP_TOOLS.md`.

### 3.13 `list_subagents` (lib.rs:936–960) / `configure_subagent` (lib.rs:961–1010)

- **Fraco:** `configure_subagent` recebe `profile` como string JSON crua sem validação de schema:
  ```rust
  let profile_json = request.args.get("profile").map(|v| v.to_string()).unwrap_or_else(|| "{}".to_string());
  ```
  Não valida se é JSON válido, nem se o schema bate com a struct `StoredSubagentProfile`.
- **Ação (codigo):** Validar `profile_json` com `serde_json::from_str` antes de salvar; retornar erro estruturado se inválido.

---

## 4. Recomendações Transversais (código)

### 4.1 Contrato único de tools → eliminar drift H3

Ver opções em **H3** acima. A opção ideal (registro centralizado) evita que novas tools caiam no esquecimento de serem anunciadas.

### 4.2 Erros estruturados consistentes

Hoje alguns retornos usam `anyhow!("missing X")` (vira erro MCP genérico `-32603`); outros retornam `ok: false` com payload estruturado (ex: `PolicyDecision`).

**Ação:** Padronizar para todo input inválido: `ok: false` + `{ error, message, hint }`. Erros MCP estáveis (`-32600` params, `-32602` method not found) nos níveis certos.

### 4.3 `limit` e paginação em tools de busca

Aplicar `limit` a: `search_workspace`, `search_workspace_memory`, `search_global_knowledge`, `find_symbol`, `find_file_by_intent`.

### 4.4 Async limpo — remover `block_on`

Alvo: `search_workspace_memory` line 395. Se o MCP server for async no entry point, usar `await` em todo caminho. Se for sync, mover para thread dedicada via `tokio::task::spawn_blocking`.

### 4.5 Segurança server-side

Scrub de segredos em `record_memory_event` (item 3.11). Lista de paths protegidos em `preview_patch`/`apply_patch` (`.env`, `.ssh/`, `*.key`, `*.pem`, lockfiles).

---

## 5. Roadmap de Implementação (Priorizado)

### Sprint 1 — Bloqueadores de workflow (H1, H2, H3)

| Tarefa | Arquivo | Impacto | Estimativa |
|--------|---------|---------|------------|
| [ ] Corrigir contrato de tools (sincronizar manifest+docs) | `MCP_TOOLS.md`, `lib.rs` | H3 | 1h |
| [ ] `preview_patch` v2: staging real + detect project type + health check discovery | `lib.rs` | H1 | 4h |
| [ ] Nova tool: `run_health_checks` | `lib.rs` | H1 | 3h |
| [ ] Nova tool: `apply_patch` (gated por health_token) | `lib.rs` | H2 | 3h |
| [ ] Nova tools: `read_file` + `write_file` | `lib.rs` | H2 | 2h |

### Sprint 2 — Robustez & segurança

| Tarefa | Arquivo | Motivação | Estimativa |
|--------|---------|-----------|------------|
| [ ] `search_workspace` → BM25/FTS + parametrizar limit | `lib.rs` | Performance | 2h |
| [ ] Eliminar `block_on` de `search_workspace_memory` | `lib.rs` | Deadlock risk | 2h |
| [ ] `record_memory_event`: dedupe + scrub + event_type enum | `lib.rs` | Segurança/qualidade | 3h |
| [ ] `list_allowed_tasks` (para `run_task`) | `lib.rs` | UX | 1h |

### Sprint 3 — UX & observabilidade

| Tarefa | Arquivo | Motivação | Estimativa |
|--------|---------|-----------|------------|
| [ ] `index_status` em `get_workspace_orientation` + `prepare_context_pack` | `lib.rs` | Observabilidade | 1h |
| [ ] `dry_run` em `consolidate_memory` | `lib.rs` | UX | 30min |
| [ ] Parametrizar `limit` em todas as buscas | `lib.rs` | Consistência | 1h |
| [ ] `get_related_tests` filtro `project_id` | `lib.rs` | Consistência | 30min |
| [ ] `configure_subagent` validação de schema | `lib.rs` | Robustez | 1h |

---

## 6. Ações de Documentação (código + markdown)

| Arquivo | Ação |
|---------|------|
| `MCP_TOOLS.md` | Corrigir heading "12 total" → "13 total" (ou "22 total" se adicionarmos as ocultas) |
| `MCP_TOOLS.md` | Adicionar `consolidate_memory` com seu schema de input |
| `MCP_TOOLS.md` | Adicionar seção para as 9 tools "Audit & Operations" ou criar `MCP_TOOLS_UNSTABLE.md` |
| `MCP_TOOLS.md` | Atualizar descrição de `preview_patch`: "Parser-only; staging + apply em desenvolvimento" |
| `ROADMAP.md` | Adicionar link para este plano |
| `docs/mcp-action-plan-2026-06-08.md` | Este arquivo (rastreabilidade) |

---

## 7. Anexo — Mapeamento de Linhas

Para referência rápida ao implementar:

| Tool | Match Arm | Função Inline/Delegate |
|------|-----------|-----------------------|
| `prepare_context_pack` | ~269 | `prepare_context_pack()` (fn externa, ~1256) |
| `get_workspace_orientation` | ~269 | `get_workspace_orientation()` (fn, ~1501) |
| `find_symbol` | ~315 | inline |
| `find_file_by_intent` | ~332 | inline |
| `search_workspace` | ~348 | inline |
| `get_related_tests` | ~382 | inline |
| `search_workspace_memory` | ~388 | inline (⚠️ `block_on`) |
| `search_global_knowledge` | ~426 | inline |
| `preview_patch` | ~510 | inline |
| `run_task` | ~582 | inline |
| `record_memory_event` | ~702 | inline |
| `consolidate_memory` | ~753 | inline |
| `search_conversations` | ~842 | inline |
| `search_event_memory` | ~873 | inline |
| `list_subagents` | ~936 | inline |
| `configure_subagent` | ~961 | inline |
| `run_doctor` | ~1011 | inline |
| `search_audit_log` | ~1061 | inline |
| `run_backup` | ~1091 | inline |
| `list_backups` | ~1121 | inline |
| `git_status` | ~1131 | inline |
| `upsert_memory_event` | ~1151 | inline |
| `mcp_tools_manifest()` | ~2032 | fn (static JSON array, 13 entries) |
