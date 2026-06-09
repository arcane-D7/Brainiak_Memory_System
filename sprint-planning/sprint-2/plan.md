# Sprint 2 — ToolRegistry, std_error, BM25 Symbol Fix

## Meta
- **Data**: ~2026-05-22
- **Commit**: `5e0ca43`
- **Status**: ✅ Concluído

## Objetivo
Criar infraestrutura de registro de ferramentas (`ToolRegistry`) e padronizar tratamento de erros no MCP.

## O que foi feito
1. **`ToolRegistry`** — Registro centralizado de metadata + handlers de ferramentas MCP
2. **`std_error()`** — Formato padronizado de erro JSON: `{error, message, hint}`
3. **`get_str_param()` / `get_u64_param()`** — Helpers de extração de parâmetros
4. **Fix BM25** — `find_symbol` agora retorna resultados corretos para símbolos
5. **Clippy clean** — Zero warnings implementados

## Arquivos alterados
- `crates/brainiak-mcp/src/lib.rs` (registry, error helpers)
- `crates/brainiak-mcp/src/registry.rs` (novo)

## Health Checks
- ✅ 136 testes passando
- ✅ Zero warnings (política `-D warnings` ativada)

## Bugs corrigidos
- Busca BM25 não retornava scores corretos para símbolos

## Lições aprendidas
- Padronização de erros JSON melhora muito a experiência do MCP client
- ToolRegistry é arquiteturalmente superior a match manual
