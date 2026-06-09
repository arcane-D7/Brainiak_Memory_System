# Sprint 7 — Extract Core: AmbiguityError, resolve_project_id, load_index_for_workspace

## Meta
- **Data**: 2026-06-09
- **Commit**: `795e785`
- **Status**: ✅ Concluído

## Objetivo
Extrair a lógica de resolução de projetos (`resolve_project_id`) e carregamento de índices (`load_index_for_workspace`) de `lib.rs` para módulo `core.rs`.

## O que foi feito
1. **`core.rs`** — Novo módulo com:
   - `AmbiguityError` — Struct para erros de ambiguidade de projeto
   - `resolve_project_id()` — Resolve `project_id` efetivo (CWD matching + fallback)
   - `load_index_for_workspace()` — Carrega ou constrói `IndexOutput` para workspace
2. **Re-exports** — `pub use core::{AmbiguityError, resolve_project_id, load_index_for_workspace}`
3. **`lib.rs` caiu para ~1,142 linhas**

## Arquivos alterados
- `crates/brainiak-mcp/src/core.rs` (novo)
- `crates/brainiak-mcp/src/lib.rs` (código removido, re-exports adicionados)

## Health Checks
- ✅ `cargo check --workspace` passou
- ✅ `cargo test --workspace` — 136 testes passando
- ✅ `cargo clippy --workspace -- -D warnings` — zero warnings
- ✅ `cargo build --workspace --release` — 29.81s
- ✅ Pre-commit (`cargo fmt`) passou

## Bugs corrigidos
- `load_index_for_workspace` precisava ser `pub` (não `pub(crate)`) para re-export

## Lições aprendidas
- Funções `pub(crate)` não podem ser re-exportadas via `pub use`
- `resolve_project_id` é usada por `tools/context.rs` via `crate::resolve_project_id`
