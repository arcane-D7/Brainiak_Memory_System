# Sprint 3 — Modularize Search Tools into tools/search.rs

## Meta
- **Data**: ~2026-05-25
- **Commit**: `51e161e`
- **Status**: ✅ Concluído

## Objetivo
Extrair ferramentas de busca (`find_symbol`, `find_file_by_intent`, `search_workspace`) de `lib.rs` para módulo dedicado.

## O que foi feito
1. **`tools/search.rs`** — Novo módulo com:
   - `find_symbol_tool()`
   - `find_file_by_intent_tool()`
   - `search_workspace()` (async)
2. **Re-exports** — `pub use tools::search::*` mantém compatibilidade
3. **Tests BM25** — Adicionados testes de ranking e filtragem por kind

## Arquivos alterados
- `crates/brainiak-mcp/src/lib.rs` (código movido, re-exports adicionados)
- `crates/brainiak-mcp/src/tools/search.rs` (novo)
- `crates/brainiak-mcp/src/tools/mod.rs` (re-export)

## Health Checks
- ✅ Todos testes passando
- ✅ Zero warnings

## Lições aprendidas
- `search_workspace` precisa de `index` + `db_path` + `resolved_project_id`
- BM25 fallback funciona bem quando embedding não está disponível
