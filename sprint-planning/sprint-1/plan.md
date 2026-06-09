# Sprint 1 — Staging Tree + Validate-Before-Apply Flow

## Meta
- **Data**: ~2026-05-20
- **Commit**: `847e4f4`
- **Status**: ✅ Concluído

## Objetivo
Implementar o fluxo de "preview antes de apply" para patches no MCP, evitando corromper arquivos acidentalmente.

## O que foi feito
1. **`staging_dir(staging_id)`** — Diretório temporário para staging (`/tmp/brainiak-staging/{id}`)
2. **`apply_patch_to_staging()`** — Aplica patch em cópia staging, não no real
3. **`promote_staging_to_real()`** — Copia staging → real se health checks passarem
4. **Integration tests** — Testes para o fluxo completo staging→promote

## Arquivos alterados
- `crates/brainiak-mcp/src/lib.rs` (staging helpers adicionados)

## Health Checks
- ✅ `cargo test --workspace` passou
- ✅ `cargo clippy --workspace -- -D warnings` passou

## Lições aprendidas
- Staging é essencial para evitar perda de dados em patches malformados
- Pre-commit hooks (`cargo fmt`) são críticos para manter consistência
