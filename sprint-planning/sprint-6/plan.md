# Sprint 6 — Extract Utils and Context Tools

## Meta
- **Data**: ~2026-06-05
- **Commit**: `0c8263e`
- **Status**: ✅ Concluído

## Objetivo
Extrair helpers utilitários e ferramentas de contexto de `lib.rs`.

## O que foi feito
1. **`utils/detect.rs`** — Detecção de CWD/workspace/project
   - `detect_workspace_from_cwd()`, `detect_project_from_cwd()`
   - `project_root_prefix()`, `make_display_paths()`
   - `load_workspace_policy_from_storage()`
2. **`utils/mod.rs`** — Re-exports organizados
3. **`tools/context.rs`** — Ferramentas de contexto
   - `prepare_context_pack()` (ranking híbrido BM25 + embedding)
   - `get_workspace_orientation()`
   - `classify_intent()` (bugfix, refactor, feature, etc.)
   - `storage_small_search()` (deduplicação)
4. **Todos re-exportados** em `lib.rs`

## Arquivos alterados
- `crates/brainiak-mcp/src/lib.rs` (mais código removido)
- `crates/brainiak-mcp/src/utils/` (novo diretório)
- `crates/brainiak-mcp/src/tools/context.rs` (novo)

## Health Checks
- ✅ Testes de contexto passando (`prepare_context_returns_ok`)
- ✅ Zero warnings

## Lições aprendidas
- `classify_intent` é heurístico por string matching — pode ser melhorado com ML
- `try_embed_query` (em `utils/mod.rs`) faz query embedding via model provider
