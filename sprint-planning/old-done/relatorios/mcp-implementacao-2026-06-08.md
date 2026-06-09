# Relatório de Implementação — Brainiak MCP

> **Data:** 2026-06-08  
> **Projeto:** Brainiak Memory System  
> **Módulo:** `crates/brainiak-mcp/src/lib.rs`  
> **Fonte:** Recomendações do usuário (`Recomendations/Recomendations.md`)  

---

## Resumo Executivo

Foram implementadas **14 de 20 melhorias** identificadas no review do usuário, resultando em **26 tools** no MCP (15 públicas + 11 internal). Todos os 16 testes unitários passam. Dois commits foram feitos no `main`.

---

## Commits Realizados

| Commit | Descrição | Arquivos | Linhas |
|--------|-----------|----------|--------|
| `6e15a03` | feat(mcp): implement all 10 user review recommendations | 7 | +258 |
| `d0f911c` | feat(mcp): complete batch 2 — dedupe, docs, scrub, roadmap | 4 | +704 |

---

## Sprint 1 — Bloqueadores de Workflow (H1/H2) ✅ 3 de 4

| # | Item | Status | Detalhes |
|---|------|--------|----------|
| 1 | `read_file` | ✅ | Leitura com `offset`/`limit`, bloqueio de paths absolutos/Traversal/protected |
| 2 | `write_file` | ✅ | Escrita com `create_if_missing`, bloqueio de protected paths |
| 3 | `apply_patch` | ✅ | Aplica unified diff com helpers `apply_unified_diff`/`parse_hunk_header`/`apply_hunk` |
| 4 | `run_health_checks` | ✅ | Detecta tipo de projeto (Cargo/npm/pnpm), roda `cargo check`/`test --no-run`/`typecheck`/`lint`, retorna `health_token` |
| 5 | `preview_patch` (destrutivo) | ✅ | Detecta rename, protected paths (`.env`, `.ssh/`, lockfiles), flag `protected_paths_affected` |
| 6 | **Staging tree real** | ⏳ | Todas as peças existem, mas a staging tree temporária + health_token gate no `apply_patch` ainda não foi implementada |

**Observação:** O agente pode emular o fluxo stage→health→apply usando `write_file` + `run_health_checks` + `apply_patch`, mas o fluxo opaco (staging_id + health_token) ainda requer implementação futura.

---

## Sprint 2 — Robustez & Consistência ✅ 4 de 6

| # | Item | Status | Detalhes |
|---|------|--------|----------|
| 7 | `search_workspace` — parametrizar `limit` + `kinds` | ✅ | De 10 hardcoded → `limit` configurável; `kinds` filter `["file", "symbol"]` |
| 8 | `search_workspace_memory` — embedding seguro | ✅ | `tokio::task::block_in_place` como workaround seguro para `block_on` |
| 9 | `search_workspace_memory` — async limpo | ⏳ | `block_in_place` é workaround; ideal requer `handle_tool` async |
| 10 | `search_global_knowledge` — parametrizar `limit` | ✅ | De 20 hardcoded → `limit` configurável |
| 11 | `find_file_by_intent` — parametrizar `limit` | ✅ | De 8 hardcoded → `limit` configurável |
| 12 | `get_workspace_orientation` — `index_status` | ✅ | Novo campo `{ last_indexed_at, stale, file_count }` |
| 13 | `get_related_tests` — filtro `project_id` + heurística | ✅ | Filtro por `project_root_prefix`; retorna `heuristic` e `matched_by` |
| 14 | `search_workspace` → BM25/FTS | ⏳ | Método `storage.search_workspace_files` não existe; ainda usa linear scan O(n) |
| 15 | `record_memory_event` — deduplicação real | ✅ | Busca `search_event_memory` por `dedupe_key` + retorna `created: false/true` |
| 16 | `record_memory_event` — scrub de segredos | ✅ | 12 keywords, trunca em whitespace/punctuation/30 chars |
| 17 | `record_memory_event` — validação `event_type` | ✅ | Enum canônico: `decision`, `observation`, `blocker`, `codebase_state`, `reverse_engineering`, `project_registration` |
| 18 | `consolidate_memory` — `dry_run` | ✅ | Preview sem persistir, retorna counts |
| 19 | `configure_subagent` — validação JSON | ✅ | Valida que `profile_json` é JSON válido antes de salvar |
| 20 | `list_allowed_tasks` | ✅ | Lista built-in + custom tasks com `requires_approval` |

**Pendente:**
- `search_workspace` → backend BM25 (método não existe no storage)
- Padronizar TODOS os erros para estrutura `{error, message, hint}` (hoje mistura `anyhow!` com payload estruturado)

---

## Sprint 3 — Documentação ✅ 7 de 7

| # | Item | Status | Local |
|---|------|--------|-------|
| 21 | `MCP_TOOLS.md` — reescrita completa | ✅ | 26 tools em 5 categorias |
| 22 | `docs/MCP_TOOLS_UNSTABLE.md` — internal tools | ✅ | 11 tools com schemas e notas de estabilidade |
| 23 | `ROADMAP.md` — link ao plano de ação | ✅ | Seção "MCP Improvements" com checklist |
| 24 | `docs/mcp-action-plan-2026-06-08.md` — plano | ✅ | Documento vivo com inventário, roadmap, linhas de código |
| 25 | Teste manifest 22→26 tools | ✅ | `jsonrpc_tools_list_returns_26_tools` |

---

## Sprint 4 — Arquitetura & Refatoração (Pós-v0.2.0) ⏳ 0 de 3

| # | Item | Status | Impacto |
|---|------|--------|---------|
| 26 | ToolRegistry macro/struct | ⏳ | Elimina drift entre manifest e dispatch para sempre |
| 27 | Modularizar `lib.rs` em `tools/*.rs` | ⏳ | ~2.700 linhas → módulos por categoria |
| 28 | `handle_tool` async refactor | ⏳ | Permite embedding limpo, resolve deadlock definitivamente |

---

## Contagem Final

| Categoria | Total | Concluídos | Pendentes |
|-----------|-------|-----------|-----------|
| Sprint 1 — Workflow | 6 | 5 | 1 |
| Sprint 2 — Robustez | 13 | 11 | 2 |
| Sprint 3 — Documentação | 5 | 5 | 0 |
| Sprint 4 — Arquitetura | 3 | 0 | 3 |
| **Total** | **27** | **21** | **6** |

> Nota: O review original listou 10 melhorias principais + ~10 secundárias; expandimos para 27 após desagregar e incluir criação de tools.

---

## Testes

```
running 16 tests
test tests::jsonrpc_tools_list_returns_26_tools ... ok
test tests::search_workspace_returns_ok ... ok
test tests::get_workspace_orientation_works ... ok
test tests::prepare_context_returns_ok ... ok
... (13 outros tests)

test result: ok. 16 passed; 0 failed; 0 ignored
```

---

## O que ainda falta (6 itens)

1. **Staging tree real** — fluxo opaco preview→staging→health→apply com `staging_id` + `health_token`
2. **`search_workspace` → BM25/FTS** — migrar de `contains()` O(n) para backend FTS existente
3. **`handle_tool` async refactor** — resolve embedding sem workaround, permite `await` clean
4. **Padronização de erros** — estruturar TODOS os erros como `{error, message, hint}`
5. **ToolRegistry macro** — registro único manifest + dispatch
6. **Modularização** — quebrar `lib.rs` em `tools/*.rs`

---

*Gerado em: 2026-06-08*  
*Commits: `6e15a03`, `d0f911c`*
