# Sprint 8 — Activate ToolRegistry, Eliminate Manual Match in handle_tool

## Meta
- **Data**: 2026-06-09 (planejado)
- **Commit**: TBD
- **Status**: ⏳ Planejado

## Objetivo
Migrar `handle_tool()` de match manual (`match request.tool.as_str()`) para usar `ToolRegistry::dispatch()`, eliminando 21 braços hardcoded.

## Problema
`registry.rs` já implementa `ToolRegistry` com `register()`/`dispatch()`/`manifest()`, mas `handle_tool()` em `lib.rs` ainda usa match manual de 21 braços. Resultado:
- Duplicação: cada nova tool precisa ser adicionada em **3 lugares**: match, manifest JSON, e registry
- `Box::leak` em `registry.rs:262` causa **memory leak** a cada chamada

## Tarefas

### 8.1 — Corrigir memory leak em `registry.rs`
- [ ] Refatorar `ToolHandler` type: receber `Arc<ToolRequest>` + `Arc<IndexOutput>` em vez de `&'static`
- [ ] Remover `Box::leak` de `req_owned` e `idx_owned`
- [ ] Testar que múltiplas chamadas não vazam memória

### 8.2 — Migrar handle_tool para registry
- [ ] Criar `build_registry()` que registra todas as 26 ferramentas
- [ ] Substituir match por `registry.dispatch(tool_name, request, index)`
- [ ] Preservar lógica de `resolve_project_id` (chamado antes do dispatch)

### 8.3 — Gerar mcp_tools_manifest() do registry
- [ ] Substituir JSON manual por `registry.manifest()`
- [ ] Preservar flags `public: true/false` para tools internas
- [ ] Testar que `tools/list` retorna 26 ferramentas corretas

### 8.4 — Health checks
- [ ] `cargo test --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] Commit com mensagem descritiva

## Arquivos esperados
- `crates/brainiak-mcp/src/registry.rs` (modificado)
- `crates/brainiak-mcp/src/lib.rs` (reduzido significativamente)

## Dependências
- Nenhuma (registry.rs já existe)

## Riscos
- **`Box::leak` removal** — Requer mudança no tipo `ToolHandler`; pode quebrar callers
- **Async compat** — `dispatch()` retorna `Pin<Box<dyn Future>>`; precisa ser `.await` corretamente
