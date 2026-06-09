# Sprint 12 — Unified Error Types with `thiserror`

## Meta
- **Data**: 2026-06-09 (planejado)
- **Commit**: TBD
- **Status**: ⏳ Planejado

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
- [ ] Criar `ToolError` enum em `crates/brainiak-core/src/errors.rs`
- [ ] Variants: `MissingParam { name: String }`, `UnknownTool { name: String }`, `InvalidInput { field: String, message: String }`, `DbError { source: String }`, `Internal`
- [ ] Implementar `From<ToolError> for ToolResponse` para conversão automática

## Tarefas 12.2 — Refactor tools/search.rs
- [ ] Substituir todos `anyhow!("...")` por `ToolError::...`

## Tarefas 12.3 — Refactor tools/memory.rs
- [ ] Substituir todos `anyhow!("...")` por `ToolError::...`

## Tarefas 12.4 — Refactor tools/files.rs
- [ ] Substituir todos `anyhow!("...")` por `ToolError::...`

## Tarefas 12.5 — Refactor tools/tasks.rs
- [ ] Substituir todos `anyhow!("...")` por `ToolError::...`

## Tarefas 12.6 — Registry errors
- [ ] `registry::dispatch()` retornar `ToolError::UnknownTool` em vez de `anyhow!("...")`

## Health checks
- [ ] `cargo check --workspace` passa
- [ ] `cargo test --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa

## Métrica de sucesso
- Zero `anyhow!(...)` em handlers de tools
- 100% dos testes verificam `ToolError` enum em vez de string matching
- Clippy: zero `unwrap()` nos handlers (trocar por `?` + ToolError)
