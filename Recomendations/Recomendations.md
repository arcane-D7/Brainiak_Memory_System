# Brainiak MCP — Avaliação de Tools & Recomendações

**Data:** 2026-06-08
**Fonte analisada:** `crates/brainiak-mcp/src/lib.rs`, `MCP_TOOLS.md`
**Método:** leitura do dispatcher `handle_tool` + handlers individuais + `tools/list` (JSON-RPC).

---

## 0. Sumário executivo

O MCP está funcional e bem estruturado (resolução de `project_id`, fallback BM25↔embedding, escopo por projeto). Porém há **3 problemas de alto impacto** que afetam diretamente o workflow de agents:

| # | Severidade | Problema | Tool(s) |
|---|---|---|---|
| H1 | 🔴 Alta | `preview_patch` é só um **parser de diff** — não faz staging em arquivo temporário nem health checks (typecheck/lint). O fluxo "validate-before-apply" do Safe Coder não tem suporte real no MCP. | `preview_patch` |
| H2 | 🔴 Alta | **Não existe `apply_patch`** nem `read_file`/`write_file` no MCP. O agent depende de ferramentas do host para escrever, então `preview_patch` fica desconectado da aplicação real. | (faltando) |
| H3 | 🔴 Alta | **Drift de documentação/contrato**: `MCP_TOOLS.md` diz "12 tools" e lista `list_subagents`; o código expõe **13** em `tools/list` (inclui `consolidate_memory`) e implementa `configure_subagent` que **não é anunciado**. `list_subagents` está documentado mas não aparece no `tools/list`. | meta |

Além desses, há ~10 melhorias de robustez/UX descritas abaixo.

---

## 1. Inventário real de tools

### Anunciadas em `tools/list` (13)
`prepare_context_pack`, `get_workspace_orientation`, `find_symbol`, `find_file_by_intent`, `search_workspace`, `get_related_tests`, `search_workspace_memory`, `search_global_knowledge`, `preview_patch`, `run_task`, `record_memory_event`, `consolidate_memory`, **(+1 a confirmar)**.

### Implementadas em `handle_tool` mas potencialmente NÃO anunciadas
- `list_subagents` — documentada em `MCP_TOOLS.md`, mas não apareceu na lista de `"name"` do `tools/list`.
- `configure_subagent` — implementada (cria/salva profile + gera config de IDE), **não documentada e não anunciada**.

> **Ação H3:** reconciliar três fontes de verdade — `handle_tool` (dispatch), `tools/list` (anúncio) e `MCP_TOOLS.md` (doc). Idealmente gerar `tools/list` e o markdown a partir de uma única tabela/registro de tools para nunca dessincronizar.

---

## 2. Avaliação tool a tool

### 2.1 `prepare_context_pack` — ⭐ entry point
- **Forte:** orquestra indexação, memória, temas de grafo, snippets, filtro de política, orçamento de tokens e rerank por embedding numa única chamada. Excelente design.
- **Fraco:** retorno pode ser grande; quando consumido por um subAgent que repassa a um Orchestrator, o host tende a materializar em arquivo (causa do bug "responde com arquivo"). 
- **Recomendação:** suportar `max_tokens`/`summary_only` no input e sempre devolver um campo `inline_summary` curto (paths + símbolos + 1 linha de rationale) separado do `full_pack`, para o agent escolher o que propagar.

### 2.2 `get_workspace_orientation`
- **Forte:** visão geral útil (top files, símbolos, hubs de import, tech detectada).
- **Fraco:** não há indicação de frescor do índice (timestamp / se está stale).
- **Recomendação:** incluir `index_status: { last_indexed_at, stale: bool, file_count }` no retorno para o Workspace Steward reportar saúde sem outra chamada.

### 2.3 `find_symbol`
- **Forte:** filtro por `project_id` via `project_root_prefix`. Correto.
- **Fraco:** match exato/contains? Não há indicação de estratégia nem ranking. Sem limite configurável.
- **Recomendação:** aceitar `limit` e `fuzzy: bool`; retornar `score`/`kind` ordenado.

### 2.4 `find_file_by_intent`
- **Forte:** busca em linguagem natural, limitada a 8.
- **Fraco:** limite hardcoded (8); sem score exposto.
- **Recomendação:** parametrizar `limit` e expor score de relevância.

### 2.5 `search_workspace`
- **Fraco:** usa `.to_lowercase().contains()` — busca de substring O(n) em memória, **sem usar índice FTS**, limites hardcoded (10+10), sem ranking. Para repos grandes isso é lento e raso.
- **Recomendação:** rotear para o backend FTS/BM25 já existente (usado em memória) e unificar; aceitar `limit` e `kinds: [file|symbol]`.

### 2.6 `get_related_tests`
- **Forte:** simples e direto.
- **Fraco:** heurística não documentada (por nome? por import?). Não filtra por `project_id` (os outros filtram — inconsistência).
- **Recomendação:** aplicar o mesmo filtro de `project_root_prefix` para consistência; documentar a heurística; aceitar `limit`.

### 2.7 `search_workspace_memory`
- **Forte:** hybrid BM25 + embedding com fallback gracioso quando não há provider. Muito bom.
- **Fraco crítico:** usa `tokio::runtime::Handle::try_current().block_on(...)` para embeddar a query. Se `handle_tool` rodar **dentro** de um runtime async, `block_on` em handle corrente causa panic/deadlock. É frágil.
- **Recomendação:** tornar `handle_tool` async (ou ter uma variante async) e `await` o embedding; eliminar o `block_on`. Expor `limit` (hoje fixo em 20).

### 2.8 `search_global_knowledge`
- **Forte:** backend SQLite com workspace reservado `"global"`.
- **Fraco:** limite fixo 20; mesma observação de embedding/async que 2.7 se aplicar futuramente.
- **Recomendação:** parametrizar `limit`; documentar como conhecimento entra no `global`.

### 2.9 `preview_patch` — 🔴 maior gap
- **Estado atual:** parseia unified diff e conta `additions/deletions`, detecta `is_destructive` (via `/dev/null` e `deleted file mode`) e `requires_approval` (`is_destructive || deletions > 50`). **Não toca em disco, não cria staging, não roda nenhum health check.**
- **Por que importa:** o Safe Coder foi redesenhado para "stage em cópia temporária → typecheck/lint → auto-corrige → aplica" (estilo Claude Code). Hoje o MCP não oferece nada disso; o agent teria que improvisar com ferramentas do host.
- **Recomendação (prioritária):** evoluir para um verdadeiro fluxo de staging:
  1. `preview_patch` deve **aplicar o diff numa árvore temporária** (cópia dos arquivos afetados) e retornar:
     - `staging_id` / `staging_path` (handle opaco)
     - `project_type` detectado (de `Cargo.toml`/`package.json`/`pyproject.toml`/`go.mod`)
     - `health_checks: [{ name, command }]` aplicáveis ao projeto/linguagem
  2. Nova tool `run_health_checks(staging_id)` → roda os checks na cópia e retorna `[{ check, status, output }]` + `health_token` quando tudo passa.
  3. Nova tool `apply_patch(staging_id, health_token)` → só aplica no arquivo real **se** o `health_token` for válido (validate-before-apply forçado na camada MCP, não só no prompt).
- **Detecção destrutiva:** hoje só cobre `/dev/null` e `deleted file mode`. Considerar renomeações (`rename from/to`), truncamentos grandes e mudanças em arquivos protegidos (`.env`, `.ssh`, lockfiles) → marcar `requires_approval`.

### 2.10 `run_task`
- **Forte:** sandbox + avaliação de política; resolve `cwd` do root do workspace com fallback. Bom.
- **Fraco:** só executa tasks pré-definidas (`task_id`). Não há tool para **listar** as tasks permitidas — o agent não sabe o que pode rodar.
- **Recomendação:** adicionar `list_allowed_tasks` (retorna ids + descrição + se exige aprovação). Integrar com o item 2.9 (health checks também passam pela política do sandbox).

### 2.11 `record_memory_event`
- **Forte:** grava em `event_memory` (entity-linked) **e** em `memory_raw_events` (compat). Robusto.
- **Fraco:** **não deduplica** — o Memory Keeper foi instruído a buscar antes via prompt, mas o MCP aceita duplicatas silenciosamente. Também não valida `event_type` contra um enum conhecido (aceita qualquer string, default `agent.event`).
- **Recomendação:**
  - Aceitar `dedupe_key` opcional (hash de conteúdo normalizado) e retornar `{created: bool, event_id}` em vez de sempre criar.
  - Validar/normalizar `event_type` contra a lista canônica (`decision`, `observation`, `blocker`, `codebase_state`, `reverse_engineering`, `project_registration`) e avisar se desconhecido.
  - **Scrub de segredos** server-side antes de persistir (regex de tokens/keys) — não confiar só na Hard Constraint do prompt.

### 2.12 `consolidate_memory`
- **Forte:** agrupa raw events em episódios temáticos.
- **Fraco:** anunciado em `tools/list` mas **ausente** do `MCP_TOOLS.md` (drift). `limit` default 50.
- **Recomendação:** documentar; expor `dry_run` para o agent ver o que seria consolidado antes de gravar.

### 2.13 `list_subagents` / `configure_subagent`
- **Fraco (H3):** `list_subagents` documentada mas aparentemente fora do `tools/list`; `configure_subagent` implementada porém não documentada/anunciada — superfície inconsistente. `configure_subagent` também grava `profile_json` como string crua (sem validar schema).
- **Recomendação:** decidir se são tools públicas; se sim, anunciar+documentar ambas; validar `profile_json` contra um schema; se não, mover para um canal admin separado.

---

## 3. Recomendações transversais (todas as tools)

1. **Contrato único de tools.** Gerar `tools/list`, o dispatch e `MCP_TOOLS.md` a partir de um único registro (macro/array) para eliminar drift (H3). Adicionar teste que falha se as três fontes divergirem.
2. **Erros estruturados consistentes.** Hoje alguns retornam `anyhow!("missing X")` (vira erro MCP genérico) e outros retornam `ok:false` com payload estruturado (ex.: `project_ambiguity`). Padronizar: todo erro de input → `ok:false` com `{error, message, hint}` e código MCP estável.
3. **`limit` e paginação** em todas as tools de busca (`search_workspace`, `search_workspace_memory`, `search_global_knowledge`, `find_*`) — vários têm limites hardcoded.
4. **Inline-vs-file.** Garantir que toda tool retorne payload JSON consumível inline; documentar tamanho máximo. (Causa raiz do bug "subAgent responde com arquivo" foi do lado do host/agent, mas tools enxutas ajudam.)
5. **Async limpo.** Remover `block_on` em `try_current()` (2.7) — tornar o caminho de embedding totalmente async para evitar panics sob runtime.
6. **Frescor do índice.** Expor `index_status` (timestamp/stale) em `get_workspace_orientation` e opcionalmente em `prepare_context_pack`.
7. **Segurança server-side.** Scrub de segredos em `record_memory_event`; lista de paths protegidos em `preview_patch`/`apply_patch` — não depender só do prompt do agent.

---

## 4. Roadmap sugerido (ordem de implementação)

1. **`preview_patch` → staging real + `run_health_checks` + `apply_patch`** (H1/H2) — desbloqueia o fluxo autônomo do Safe Coder.
2. **Reconciliar contrato de tools** (H3) — registro único + teste de consistência.
3. **`record_memory_event` dedupe + scrub de segredos** — qualidade e segurança da memória.
4. **`list_allowed_tasks`** + integração de health checks no sandbox.
5. **`limit`/paginação + async embedding** nas tools de busca.
6. **`index_status`** em orientation/context pack.

---

## 5. Anexo — observações de implementação pontuais

- `search_workspace` usa busca linear em memória (`contains`) — migrar para FTS já existente.
- `get_related_tests` não aplica filtro de `project_id` (inconsistente com `find_symbol`/`find_file_by_intent`).
- `preview_patch.requires_approval` usa heurística `deletions > 50` — razoável, mas tornar configurável por política do workspace.
- `record_memory_event` loga warning em stderr se o raw event falhar mas ainda retorna `ok:true` — considerar refletir esse parcial no payload (`raw_event_recorded: bool`).
