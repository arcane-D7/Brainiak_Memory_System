# Sprint 5 — Wire Transport Module, Remove Inline Code

## Meta
- **Data**: ~2026-06-02
- **Commit**: `79738e6`
- **Status**: ✅ Concluído

## Objetivo
Extrair todo o código de transporte HTTP/stdio/JSON-RPC de `lib.rs` para módulo `transport/`.

## O que foi feito
1. **`transport/http.rs`** — Servidor HTTP MCP (`serve_http`)
2. **`transport/stdio.rs`** — Transporte stdio com locking (`serve_stdio`)
3. **`transport/proxy.rs`** — Proxy stdio para múltiplas instâncias (`serve_stdio_proxy`)
4. **`transport/jsonrpc.rs`** — Handler JSON-RPC 2.0 (`handle_jsonrpc_message`)
5. **Remoção de código inline** de `lib.rs` (caiu para ~1,500 linhas)
6. **Re-exports** — `pub use transport::*` mantém backward compat

## Arquivos alterados
- `crates/brainiak-mcp/src/lib.rs` (código removido)
- `crates/brainiak-mcp/src/transport/` (novo diretório)

## Health Checks
- ✅ Testes JSON-RPC passando (`jsonrpc_tools_list_returns_26_tools`, etc.)
- ✅ Zero warnings

## Bugs corrigidos
- Nenhum (refatoração pura)

## Lições aprendidas
- `load_index_for_workspace()` é chamado por `transport/jsonrpc.rs`, então precisa ser público
- Stdio locking com PID file evita múltiplas instâncias simultâneas
