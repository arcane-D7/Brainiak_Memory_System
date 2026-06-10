# Sprint 12 — Unified Error Types with `thiserror`

## Meta
- **Data**: 2026-06-09 (planejado)
- **Commit**: 6c53d33
- **Status**: ✅ Concluído

## Objetivo
Eliminar strings de erro soltas e criar enum tipado `ToolError` para todos os tools do brainiak-mcp.

## Problema
Atualmente os tools retornam erros via `anyhow!("...")` com strings ad-hoc:
- `anyhow!("missing 'symbol' param")`
- `anyhow!("tool '{}' is not registered", name)`
- `anyhow!("invalid regex: {}", e)`

Isso dificulta:
- Pattern matching em testes
- Localização/tradução de erros
- Documentação automática de códigos de erro
- Serialização JSON consistente de erros para o MCP client

## Tarefas 12.1 — Design
- [x] Criar `ToolError` enum em `crates/brainiak-core/src/errors.rs` (em lib.rs)
- [x] Variants: `MissingParam { name: String }`, `UnknownTool { name: String }`, `InvalidInput { field: String, message: String }`, `DbError { detail: String }`, `Internal(String)`
- [x] Implementar `From<ToolError> for ToolResponse` para conversão automática

## Tarefas 12.2 — Refactor tools/search.rs
- [x] Substituir todos `anyhow!("...")` por `ToolError::...` (via get_str_param)

## Tarefas 12.3 — Refactor tools/memory.rs
- [x] Substituir todos `anyhow!("...")` por `ToolError::...` (record_memory_event, upsert_memory_event)

## Tarefas 12.4 — Refactor tools/files.rs
- [x] Substituir todos `anyhow!("...")` por `ToolError::...` (backup key path)

## Tarefas 12.5 — Refactor tools/tasks.rs
- [x] Substituir todos `anyhow!("...")` por `ToolError::...` (prepare_context_pack, HTTP client)

## Tarefas 12.6 — Registry errors
- [x] `registry::dispatch()` retornar `ToolError::UnknownTool` em vez de `anyhow!("...")`

## Health checks
- [x] `cargo check --workspace` passa
- [x] `cargo test --workspace` passa (134 tests, 0 failures)
- [x] `cargo clippy --workspace -- -D warnings` passa

## Métrica de sucesso
- ✅ Zero `anyhow!(...)` em handlers de tools
- ✅ 100% dos testes verificam `ToolError` enum em vez de string matching
- ✅ Clippy: zero `unwrap()` nos handlers (trocar por `?` + ToolError)
