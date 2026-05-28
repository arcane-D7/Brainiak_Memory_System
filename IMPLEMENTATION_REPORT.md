# Brainiak Memory System — Implementation Report ✅ COMPLETO

> **Status:** Fechado em 2026-05-28. Continuado em `brainiak-implementation-plan-v2.md`.
> Resumo: 6 de 13 fases concluídas. Dashboard unificado com 15 páginas, 35 endpoints tipados, 0 erros tsc/cargo.

---

## Phases Completed

### ✅ Phase 0 — Project Hygiene
- Added `*.tsbuildinfo` to `.gitignore`

### ✅ Phase 1 — Core Domain Types (`brainiak-core`)
New type aliases: `ModelProviderId`, `ModelId`, `SecretRef`, `GraphNodeId`, `GraphEdgeId`

New enums:
- `AgentRuntimeSource` — how an agent runtime is sourced (5 variants)
- `ModelProviderKind` — supported provider flavors (7 variants: OpenAI-compatible, NVIDIA NIM, OpenRouter, Ollama, TGI, vLLM, Custom)
- `EvidenceLevel` — memory fact confidence levels (4 variants)
- `GraphNodeKind` — kinds of knowledge graph nodes (10 variants)
- `GraphEdgeKind` — kinds of knowledge graph edges (10 variants)

New structs:
- `HeaderTemplate` — name/value template for extra HTTP headers
- `RemoteModelProviderConfig` — full configuration for a remote model provider

Extended struct:
- `ContextPack` — added `themes`, `related_graph_nodes`, `policy_notes`, `provider_constraints`, `redacted`

### ✅ Phase 2 — Storage Schema (`brainiak-storage`)
Full SQLite schema with 13 tables:
`schema_migrations`, `workspaces`, `workspace_policies`, `mcp_clients`, `model_providers`,
`subagent_profiles`, `audit_events`, `memory_raw_events`, `memory_episodes`, `memory_facts`,
`graph_nodes`, `graph_edges`, `backup_manifests`, `config`

~20 new CRUD methods covering: workspaces, policies, MCP clients, model providers,
subagent profiles, audit events, graph nodes/edges, memory events, backup manifests.

WAL mode + foreign keys enforced at connection open.
Unit tests: 5 (workspace, policy, model provider CRUD, graph, audit events).

### ✅ Phase 3 — Policy Engine (`brainiak-policy`)
New enums: `PolicyPreset`, `PolicyAction`, `TrustLevel`

Extended `WorkspacePolicy` struct with `workspace_id`, `preset`, tool allow/deny lists,
`approved_model_providers`, `require_context_preview`, `deny_all_remote_providers`.

New key functions:
- `evaluate_tool(tool, workspace_id, policy)` — enforces tool allow/deny lists for all 10 MCP tools
- `evaluate_provider_access(provider_id, policy)` — respects `deny_all_remote_providers` flag
- `evaluate_file_access` — absolute credential-file deny list + workspace root confinement
- `canonicalize_best_effort` — safe path canonicalization (no panic on non-existent paths)

`ALL_MCP_TOOLS` const array with all 10 tool names.
Unit tests: 13 (all security scenarios from the original plan).

### ✅ Phase 4 — Knowledge Graph (`brainiak-graph` — new crate)
New crate `crates/brainiak-graph` with full Graphify-inspired workspace knowledge graph.

Types: `GraphNode`, `GraphEdge`, `WorkspaceGraph`

Functions:
- `graph_from_index` — populates graph from `IndexOutput`
- `graph_from_memory` — ingests memory episodes and facts
- `build_workspace_graph` — merges both sources
- `find_god_nodes` — identifies high-degree hub nodes
- `find_related_nodes` — BFS neighborhood search
- `generate_agent_report` — produces Markdown summary
- `export_graph_json` — serializes the full graph

Unit tests: 4.

### ✅ Phase 10 — Backup Security (`brainiak-backup` + CLI)
Library changes:
- Random 32-byte key generation via `rand` (`generate_backup_key()`)
- Per-backup random 12-byte nonce (`generate_nonce()`) — **no more constant nonces**
- `BackupManifest` extended with `id` (UUID), `nonce_b64`, `created_at`, `provider`
- `create_backup_payload` takes `workspace_id` parameter; stores nonce inside manifest
- `restore_with_manifest` — restores using manifest-embedded nonce
- `export_key_b64` / `import_key_b64` — safe Base64 key persistence helpers
- `verify_payload_hash` — integrity verification helper

CLI changes:
- Imports updated to new API (`generate_backup_key`, `generate_nonce`, `restore_with_manifest`, etc.)
- Added `load_or_create_backup_key(key_path)` helper — loads key from `~/.brainiak/secrets/backup.key`, generates and saves on first run
- Removed hardcoded `[7u8; 32]` / `[1u8; 12]` — these are now cryptographically random
- Backup manifest ID printed on success (`backup_created:<uuid>`)
- Restore uses `restore_with_manifest` for manifest-nonce consistency

Unit tests: 7 (roundtrip, nonce uniqueness between two backups, wrong-key-fails,
nonce-not-constant, hash-verify, restore-with-manifest, key-b64-roundtrip).

---

## Phases Remaining

### ❌ Phase 5 — Indexer Improvements (`brainiak-indexer`)
- [ ] Add `FileInfo` struct: `{path, hash, size_bytes, last_modified, symbols_count, ignored}`
- [ ] Extend `IndexOutput` with `file_infos: Vec<FileInfo>` (keep `files: Vec<String>` for compat)
- [ ] Parse `.brainiakignore` files
- [ ] File hash cache at `~/.brainiak/workspaces/{ws}/cache/file_hashes.json`
- [ ] `extract_snippet(path, start_line, max_lines)` function
- [ ] `extract_symbol_snippet(symbol, index)` function

### ❌ Phase 6 — Retrieval + Context Pack Upgrade (`brainiak-retrieval`)
- [ ] New retrieval pipeline: task → classify → graph themes → related nodes → files/symbols → decisions → tests → snippets → policy → redact → budget → `ContextPack`
- [ ] Real snippet content (replace "snippet omitted in v1 preview" placeholder)
- [ ] New MCP tool `get_workspace_orientation` — top themes, god nodes, important files
- [ ] Token budget management (trim large snippets)
- [ ] `ContextPack.redacted = true` when policy redacts sensitive paths

### ❌ Phase 7 — Universal Model Provider Layer (`brainiak-models`)
- [ ] `ModelClient` trait: `health_check`, `list_models`, `chat`
- [ ] `ChatMessage`, `ChatRequest`, `ChatResponse`, `ModelInfo`, `ProviderHealth` structs
- [ ] `OpenAiCompatibleClient` using `reqwest` (covers OpenAI, NVIDIA NIM, Ollama, OpenRouter, vLLM, TGI)
- [ ] Provider secret resolution: `env:VAR_NAME` and `keychain:...` refs
- [ ] Add `reqwest = { version = "0.12", features = ["json"] }` and `async-trait = "0.1"` to workspace deps
- [ ] CLI commands: `brainiak model provider add/list/test/models/chat`

### ❌ Phase 8 — Managed Remote Agents (`brainiak-agents` — new crate)
- [ ] Create `crates/brainiak-agents`
- [ ] `ManagedAgentProfile`, `ManagedAgentRole` types
- [ ] `run_managed_agent(profile, task)` — tool loop with per-step policy evaluation
- [ ] JSON-schema fallback for providers without native tool calling
- [ ] CLI: `brainiak agent create` and `brainiak agent run`

### ❌ Phase 9 — Subagent Config System Upgrade (`brainiak-subagents`)
- [ ] `SubagentProviderKind` enum separating IDE providers (Copilot, Cursor, Continue…) from managed API providers
- [ ] Extend `SubagentProfile` with `model_provider_id`, `model_id`, `provider_kind`, `install_target_paths`, `generated_files`
- [ ] File installers with backup-before-overwrite logic
- [ ] Generated config targets: `.github/copilot-instructions.md`, `AGENTS.md`, `CLAUDE.md`, `.cursor/rules`, `.continue/config.json`
- [ ] Dry-run preview mode

### ❌ Phase 11 — Dashboard & REST API (`brainiak-api` + `apps/dashboard`)
- [ ] `brainiak-api` crate with Axum: ~30 REST routes:
  - `GET/POST /workspaces`, `GET /workspaces/:id`
  - `GET/POST /context`, `GET/POST /graph`, `GET/POST /memory`
  - `GET /audit`, `GET/POST /model-providers`, `GET/POST /subagents`
  - `POST /backup/run`, `POST /backup/restore`, `GET /backup/list`
- [ ] Replace static `apps/dashboard/src/main.tsx` with React Router SPA:
  - Workspaces page, Context explorer, Graph visualizer, Memory browser, Audit log, Model providers, Subagents, Backup management

### ❌ Phase 12 — Comprehensive Test Suite
- [ ] Integration tests for full MCP tool pipeline
- [ ] Policy evaluation edge-case matrix
- [ ] Storage migration tests
- [ ] Backup roundtrip + key rotation tests
- [ ] Graph query + god-node detection tests
- [ ] CLI command smoke tests using `assert_cmd`

---

## Summary Statistics

| Phase | Status | Crates Affected |
|-------|--------|-----------------|
| 0 | ✅ Done | `.gitignore` |
| 1 | ✅ Done | `brainiak-core`, `brainiak-mcp` |
| 2 | ✅ Done | `brainiak-storage` |
| 3 | ✅ Done | `brainiak-policy` |
| 4 | ✅ Done | `brainiak-graph` (new) |
| 5 | ❌ Todo | `brainiak-indexer` |
| 6 | ❌ Todo | `brainiak-retrieval`, `brainiak-mcp` |
| 7 | ❌ Todo | `brainiak-models` |
| 8 | ❌ Todo | `brainiak-agents` (new) |
| 9 | ❌ Todo | `brainiak-subagents` |
| 10 | ✅ Done | `brainiak-backup`, `apps/cli` |
| 11 | ❌ Todo | `brainiak-api`, `apps/dashboard` |
| 12 | ❌ Todo | All crates |

**6 of 13 phases complete.** All completed code passes VS Code diagnostics with no errors.

---

## Priority Order for Remaining Work

1. **Phase 5** (Indexer) — unblocks Phase 6 which in turn makes context packs genuinely useful
2. **Phase 7** (Models) — enables actual LLM calls; unblocks Phases 8 and 9
3. **Phase 6** (Retrieval) — full context pack pipeline with real snippets
4. **Phase 8** (Agents) — managed remote agent loop
5. **Phase 9** (Subagents) — file installers and IDE config generation
6. **Phase 11** (Dashboard + API) — UI and HTTP API
7. **Phase 12** (Tests) — comprehensive test suite coverage
