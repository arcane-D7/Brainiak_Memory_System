# Sprint 10 — Migrate Tests to #[tokio::test]

## Meta
- **Data**: 2026-06-09
- **Commit**: `2577f07`
- **Status**: ✅ Completa

## Objetivo
Eliminar `tokio::runtime::Runtime::new().unwrap().block_on()` dos testes do crate `brainiak-mcp` e migrar todos para `#[tokio::test] async fn`.

## Problema
Os testes em `crates/brainiak-mcp/src/lib.rs` criavam um novo tokio runtime para cada teste:
```rust
#[test]
fn foo() {
    let resp = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(handle_tool(&r, &index));
}
```
Isso:
- Era verboso (20+ linhas por teste)
- Criava overhead de inicialização de runtime
- Impossibilitava execução paralela eficiente via tokio test harness

## Tarefas
- [x] Mapear todos os testes usando `Runtime::new()`
- [x] Migrar 19 testes para `#[tokio::test] async fn`
- [x] Manter 2 testes síncronos como `#[test]` (registry_deduplicates_clients, write_jsonrpc_message_produces_correct_framing)
- [x] Trazer `handle_tool(&r, &index).await` (sem block_on)
- [x] async_handle_tool_concurrent_calls: usar `futures_util::join!(...).await` direto

## Resultado
| Métrica | Antes | Depois |
|---------|-------|--------|
| Testes async | 0 (block_on) | 19 (#[tokio::test]) |
| Linhas de teste | ~180 | ~120 |
| Tempo (lib) | ~4.2s | ~2.9s |
| Runtime::new() | 21 chamadas | 0 |

## Health checks
- [x] `cargo check --workspace` passa
- [x] `cargo test --workspace` passa (137 tests)
- [x] `cargo clippy --workspace -- -D warnings` passa
- [x] `cargo fmt` passa

## Commits
- `2577f07` Sprint 10: migrate all tests to #[tokio::test]
