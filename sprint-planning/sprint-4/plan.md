# Sprint 4 — Extract Task, Backup and Git Tools

## Meta
- **Data**: ~2026-05-28
- **Commit**: `09eeeb1`
- **Status**: ✅ Concluído

## Objetivo
Extrair ferramentas de tarefas (`run_task`, `list_allowed_tasks`), backup (`run_backup`, `list_backups`), e git (`git_status`) de `lib.rs`.

## O que foi feito
1. **`tools/tasks.rs`** — `run_task_tool()`, `list_allowed_tasks_tool()`
   - Integração com `brainiak_policy` para deny/allow de comandos
   - Logging de auditoria para tarefas negadas
2. **`tools/backup.rs`** — `run_backup_tool()`, `list_backups_tool()`
   - Criptografia de backups com chave rotacionável
3. **`tools/git.rs`** — `git_status_tool()`
   - Grava estado git no event memory
4. **Todos com re-exports** para backward compatibility

## Arquivos alterados
- `crates/brainiak-mcp/src/lib.rs` (mais código movido)
- `crates/brainiak-mcp/src/tools/tasks.rs` (novo)
- `crates/brainiak-mcp/src/tools/backup.rs` (novo)
- `crates/brainiak-mcp/src/tools/git.rs` (novo)

## Health Checks
- ✅ Testes de `run_task_denied` passando
- ✅ Zero warnings

## Bugs corrigidos
- `run_task` com padrões proibidos (ex: `curl`) agora retorna `ok: false`

## Lições aprendidas
- Policy evaluation deve ser feita antes da execução, não depois
- Backup precisa de testes de round-trip (criptografia + restauração)
