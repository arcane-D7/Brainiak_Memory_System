# Brainiak — Plano de Implementação: MCP ↔ UI Unificação + Git Watcher

> Gerado em 2026-05-28 após auditoria completa do sistema.
> Este documento substitui `brainiak-incremental-implementation-prompt.md` como plano ativo.

---

## Estado Atual (Pré-Plano)

| Artefato | Status |
|----------|--------|
| Rust workspace (21 crates) | ✅ Compilando limpo |
| Dashboard (15 páginas, React + TypeScript) | ✅ 0 erros tsc |
| MCP server (13 tools) | ✅ Funcional |
| API layer (`api.ts`) | ✅ 35 endpoints tipados |
| Binários (`brainiak` + `brainiak-desktop`) | ✅ Instalados v0.1.0 |
| Storage (SQLite 13 tabelas) | ✅ |
| Policy engine | ✅ |
| Knowledge graph | ✅ |
| Backup (AES-256-GCM + zstd) | ✅ |
| Phase 11 (Dashboard + API) | 🔄 Parcial — Dashboard refatorado, REST API endpoints precisam ser completados |

---

## Blocos de Implementação

### 🔴 BLOCO A — WorkspaceContext Global + Projetos como Sub-View

**Problema:** Workspace selector inconsistente — 3 páginas usam dropdown persistido, 4 usam `<input>` manual. Projetos são página isolada em vez de sub-view hierárquica.

**O que fazer:**
1. Criar `WorkspaceContext` (React Context) com `currentWorkspace`, `setCurrentWorkspace`, `workspaces[]`
2. Provider no `App` que carrega workspaces uma vez
3. Substituir todos os `<input>` manuais por `<select>` conectado ao contexto
4. `ProjectsPage` vira painel expansível dentro do workspace selecionado (não página isolada)
5. Adicionar `project_id` como segundo nível de contexto

**Arquivos:** `main.tsx`, `types.ts`

---

### 🔵 BLOCO B — Subagents & IDE Agents no MCP

**Problema:** Criar/editar subagents e IDE agents só existe na UI. O LLM do usuário deveria poder configurar o próprio fluxo.

**O que fazer:**
1. Adicionar `configure_subagent` ao MCP (`brainiak-mcp/lib.rs`)
2. Adicionar `read_ide_agent_file` / `write_ide_agent_file` ao MCP
3. Adicionar `list_subagents` ao MCP

**Arquivos:** `crates/brainiak-mcp/src/lib.rs`

---

### 🟡 BLOCO C — Search Bar Global na UI

**Problema:** `find_symbol`, `find_file_by_intent`, `search_workspace` só existem no MCP. Usuário não tem visibilidade.

**O que fazer:**
1. Search bar fixa no topo do dashboard (presente em todas as páginas)
2. Toggle: "symbol" / "file" / "all"
3. Resultados inline com arquivo:linha e snippet
4. Usa `api.findSymbol()`, `api.findFile()`, `api.searchWorkspace()` — novos endpoints

**Arquivos:** `main.tsx`, `api.ts`, `crates/brainiak-api/src/lib.rs`

---

### 🟢 BLOCO D — Memory Browser & Conversation Import

**Problema:** `brainiak-conversations` tem `detect_sources()` + `import_all_sources()` mas sem endpoint REST e sem UI.

**O que fazer:**
1. Endpoint `POST /conversations/import` — dispara detecção + importação
2. Endpoint `GET /conversations/sources` — lista fontes detectadas (VS Code, Claude, Cursor, etc.)
3. Botão "Detect & Import" no `ConversationsPage`
4. Expandir conversa completa inline (scroll com mensagens)
5. Compaction markers visíveis na timeline
6. Server SQLite do IDE: scan `state.vscdb` para conversas do VS Code

**Arquivos:** `crates/brainiak-api/src/lib.rs`, `main.tsx`, `api.ts`, `crates/brainiak-conversations/src/lib.rs`

---

### 🟣 BLOCO E — Global Knowledge Tech Stack

**Problema:** `search_global_knowledge` existe no MCP mas não há análise automática de stack tech.

**O que fazer:**
1. Novo MCP tool: `analyze_tech_stack(workspace_id)` — percorre manifestos de dependências
2. `fetch_docs(stack)` — busca documentação oficial, armazena em global_knowledge
3. Integração com GitHub issues para CVEs/bugs conhecidos das libs detectadas
4. Página `Global Knowledge` na UI: stack detectada, docs cached, bugs, stats

**Arquivos:** `crates/brainiak-mcp/src/lib.rs`, `main.tsx`, nova crate `brainiak-techstack`

---

### 🔶 BLOCO F — Event Memory Automático

**Problema:** `record_memory_event` é chamado manualmente. Deveria ser automático ao fim de cada rodada.

**O que fazer:**
1. Middleware no MCP: ao detectar fim de tool call, injeta prompt para update de event memory
2. `record_memory_event` ganha `upsert: true` — similaridade semântica para update vs create
3. Dedup/merge de eventos existentes

**Arquivos:** `crates/brainiak-mcp/src/lib.rs`, `crates/brainiak-memory/src/lib.rs`

---

### 🔷 BLOCO G — Operations no MCP (Self-Healing)

**Problema:** Doctor, Audit Log, Backup só existem na UI.

**O que fazer:**
1. `run_doctor()` como MCP tool
2. `search_audit_log(query)` como MCP tool
3. `run_backup(workspace_id)` + `list_backups(workspace_id)` como MCP tools

**Arquivos:** `crates/brainiak-mcp/src/lib.rs`, `crates/brainiak-api/src/lib.rs`

---

### ⚫ BLOCO H — Git Watcher

**Problema:** O sistema não reage a eventos do git (commits, push, pull, merge).

**O que fazer:**
1. Nova crate `brainiak-git-watcher` (ou extender `brainiak-git`)
2. `GitWatcher` que observa `git worktree`:
   - Detecta novos commits (autor, mensagem, arquivos alterados)
   - Detecta push/pull (branch, remote)
   - Detecta criação/troca/deleção de branches
   - Detecta merge na branch principal
3. Eventos disparam:
   - `record_memory_event` com contexto do git
   - Prompt para subagent atualizar contexto quando branch é mergeada
   - Atualização automática do knowledge graph com arquivos alterados
4. UI: painel "Git Activity" no dashboard mostrando últimos eventos
5. MCP tool: `git_status(workspace_id)` — retorna estado atual do worktree

**Arquivos:** `crates/brainiak-git/src/lib.rs` (extensão), `main.tsx`

---

## Ordem de Execução

```
Fase 1: Commit atual → BLOCO A (WorkspaceContext)
Fase 2: BLOCO B (Subagents MCP)
Fase 3: BLOCO C (Search Bar UI)
Fase 4: BLOCO D (Conversation Import)
Fase 5: BLOCO G (Operations MCP)
Fase 6: BLOCO F (Event Memory Auto)
Fase 7: BLOCO E (Tech Stack)
Fase 8: BLOCO H (Git Watcher)
```

Cada fase = 1 commit nomeado. Health checks (tsc + cargo check) entre fases.

---

## Métricas de Sucesso

- [ ] `pnpm exec tsc --noEmit` = 0 erros após cada fase
- [ ] `cargo check --workspace` = 0 erros após cada fase
- [ ] Workspace selector unificado em TODAS as páginas
- [ ] 3+ novas MCP tools expostas
- [ ] Search bar funcional na UI
- [ ] Conversation import funcional (detect + import + view)
- [ ] Git watcher detecta e registra eventos
- [ ] Event memory atualizada automaticamente