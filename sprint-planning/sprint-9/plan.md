# Sprint 9 — Extract Patch Helpers and Param Helpers

## Meta
- **Data**: 2026-06-09 (planejado)
- **Commit**: TBD
- **Status**: ⏳ Planejado

## Objetivo
Extrair helpers restantes de `lib.rs`: patch/staging e parâmetros.

## Problema
`lib.rs` ainda contém código de patching e de extração de parâmetros que são usados por múltiplas tools. Isso mantém `lib.rs` com ~1,142 linhas quando poderia estar em ~950.

## Tarefas

### 9.1 — Extrair `utils/patch.rs`
- [ ] Mover `apply_unified_diff()` de `lib.rs` → `utils/patch.rs`
- [ ] Mover `parse_hunk_header()` → `utils/patch.rs`
- [ ] Mover `apply_hunk()` → `utils/patch.rs`
- [ ] Mover `staging_dir()` → `utils/patch.rs`
- [ ] Mover `apply_patch_to_staging()` → `utils/patch.rs`
- [ ] Mover `promote_staging_to_real()` → `utils/patch.rs`
- [ ] Verificar que `tools/files.rs` ainda compila (usa `crate::apply_patch_to_staging`)

### 9.2 — Extrair `utils/params.rs`
- [ ] Mover `std_error()` → `utils/params.rs`
- [ ] Mover `get_str_param()` → `utils/params.rs`
- [ ] Mover `get_u64_param()` → `utils/params.rs`
- [ ] Re-exportar em `lib.rs`: `pub use utils::{std_error, get_str_param, get_u64_param}`
- [ ] Verificar que `tools/audit.rs`, `tools/files.rs`, `tools/memory.rs`, `tools/tasks.rs` compilam

### 9.3 — Health checks
- [ ] `cargo check --workspace` passa
- [ ] `cargo test --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] Commit

## Arquivos esperados
- `crates/brainiak-mcp/src/utils/patch.rs` (novo)
- `crates/brainiak-mcp/src/utils/params.rs` (novo)
- `crates/brainiak-mcp/src/utils/mod.rs` (re-exports)
- `crates/brainiak-mcp/src/lib.rs` (reduzido ~200 linhas)

## Métrica de sucesso
- `lib.rs` < 950 linhas
- Zero regressões em testes
