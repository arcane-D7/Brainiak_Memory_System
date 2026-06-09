# Sprint 10 — Modularize brainiak-storage (2,489 linhas → alvos)

## Meta
- **Data**: 2026-06-09 (planejado)
- **Commit**: TBD
- **Status**: ⏳ Planejado

## Objetivo
Começar a modularização do maior crate do workspace: `brainiak-storage` (2,489 linhas).

## Problema
`brainiak-storage` contém:
- Schema DDL SQLite (criação de tabelas)
- ~20+ tabelas: workspaces, projects, episodes, facts, events, audit, providers, agents, etc.
- Métodos CRUD para cada tabela
- Lógica de migração de schema
- Tudo em um único `lib.rs`

## Tarefas 10.1 — Analysis
- [ ] Mapear todas as funções em `lib.rs` por domínio:
  - Workspace CRUD
  - Project CRUD + relations
  - Episode CRUD + embedding storage
  - Fact CRUD + deduplication
  - Event memory CRUD
  - Audit log append
  - Model provider CRUD
  - Agent run CRUD
  - Conversation/message CRUD
  - Backup metadata
  - Sync metadata
  - Settings / config

## Tarefas 10.2 — Extract Module: `storage/workspaces.rs`
- [ ] `Storage::create_workspace()`, `get_workspace()`, `list_workspaces()`
- [ ] `Storage::delete_workspace()`

## Tarefas 10.3 — Extract Module: `storage/projects.rs`
- [ ] `Storage::create_project()`, `get_project()`, `list_projects()`
- [ ] `Storage::create_project_relation()`, `list_project_relations()`

## Tarefas 10.4 — Extract Module: `storage/episodes.rs`
- [ ] `Storage::save_episode()`, `load_graph()`, `hybrid_search_episodes()`
- [ ] Embedding storage (vectors SQLite)

## Health checks
- [ ] `cargo check --workspace` passa
- [ ] `cargo test --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa

## Nota
Esta sprint é **explorativa**. O objetivo é estabelecer o padrão de modularização para `brainiak-storage`, não completá-la. Sprints 10.x continuarão a extração.

## Métrica de sucesso
- `lib.rs` de `brainiak-storage` reduzido em pelo menos 500 linhas
- Mínimo 3 submódulos criados
- Zero regressões
