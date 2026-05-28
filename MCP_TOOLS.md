# MCP Tools (v2 — 20 tools)

## Knowledge & Context (6)
- `prepare_context_pack` — ranked snippets for a coding task
- `get_workspace_orientation` — workspace summary (files, symbols, hubs)
- `find_symbol` — locate function/class/type by name
- `find_file_by_intent` — natural-language file search
- `search_workspace` — full-text search across files and symbols
- `get_related_tests` — find tests for a source file

## Memory & Events (4)
- `search_workspace_memory` — hybrid search past decisions and episodes
- `search_global_knowledge` — cross-workspace knowledge base
- `record_memory_event` — record observations, decisions, errors
- `search_workspace_memory` — hybrid BM25+embedding search

## Conversations & Event Memory (2)
- `search_conversations` — search imported chat transcripts
- `search_event_memory` — search events by type and project

## Operations & Safety (3)
- `preview_patch` — analyze diff before applying
- `run_task` — sandboxed execution with policy evaluation
- `run_doctor` — system health check (DB, workspaces, providers, memory, backup, git)

## Audit & Backup (3)
- `search_audit_log` — query audit events
- `run_backup` — create encrypted backup
- `list_backups` — list backup manifests

## Subagents (2)
- `list_subagents` — list configured subagent profiles
- `configure_subagent` — create/update subagent profiles, optionally install IDE config files
