# Brainiak Memory System — Implementation Report ✅ COMPLETO

> **Status:** Atualizado em 2026-06-02. Resumo: **12 de 12 fases concluídas**. Dashboard componentizado (31 arquivos), ~35 endpoints tipados, 0 erros tsc/cargo, 0 testes falhando. Ver `ROADMAP.md` para trabalho além das 12 fases.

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
- `evaluate_tool(tool, workspace_id, policy)` — enforces tool allow/deny lists for all 12 MCP tools
- `evaluate_provider_access(provider_id, policy)` — respects `deny_all_remote_providers` flag
- `evaluate_file_access` — absolute credential-file deny list + workspace root confinement
- `canonicalize_best_effort` — safe path canonicalization (no panic on non-existent paths)

`ALL_MCP_TOOLS` const array with all 12 tool names.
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

### ✅ Phase 5 — Indexer Improvements (`brainiak-indexer`)
- [x] Added `FileInfo` struct with `path`, `hash_sha256`, `size_bytes`, `language`, `is_test`, `ignored`
- [x] Extended `IndexOutput` with `file_infos: Vec<FileInfo>`
- [x] Parse `.brainiakignore` files via `WalkBuilder` + `add_custom_ignore_filename`
- [x] File hash cache at `~/.brainiak/workspaces/{ws}/cache/file_hashes.json`
- [x] `extract_snippet(path, start_line, max_lines)` function
- [x] `extract_symbol_snippet(symbol, index)` function

Unit tests: 4.

### ✅ Phase 6 — Retrieval + Context Pack Upgrade (`brainiak-retrieval` + `brainiak-mcp`)
- [x] Full retrieval pipeline: `prepare_context_pack` orchestrates classify → graph themes → related nodes → files/symbols → decisions → tests → snippets → policy → redact → budget → `ContextPack`
- [x] Real snippet content via `extract_snippets` calling `brainiak-indexer::extract_snippet`
- [x] MCP tool `get_workspace_orientation` — top themes, god nodes, important files
- [x] Token budget management with `enforce_budget()` and `estimate_tokens()`
- [x] `ContextPack.redacted` field with automatic redaction logic (true when sensitive paths are excluded or task references secrets)

Unit tests: 4 (`brainiak-retrieval`).

### ✅ Phase 7 — Universal Model Provider Layer (`brainiak-models`)
- [x] `ModelClient` trait with `health_check`, `list_models`, `chat`, `embed`, `stream_chat`
- [x] `ChatMessage`, `ChatRequest`, `ChatResponse`, `ModelInfo`, `ProviderHealth` structs
- [x] `OpenAiCompatibleClient` using `reqwest` (covers OpenAI, NVIDIA NIM, Ollama, OpenRouter, vLLM, TGI)
- [x] Provider secret resolution: `env:VAR_NAME` and `keychain:...` refs
- [x] CLI commands: `brainiak model add/list/test/models/remove/chat --stream`

### ✅ Phase 8 — Managed Remote Agents (`brainiak-agents` — new crate)
- [x] Crate `crates/brainiak-agents` created
- [x] `ManagedAgentProfile`, `ManagedAgentRole` types
- [x] `run_managed_agent(profile, task)` — tool loop with per-step policy evaluation
- [x] JSON-schema fallback for providers without native tool calling
- [x] CLI: `brainiak agent create/list/run/show/run-history`

Unit tests: 6.

### ✅ Phase 9 — Subagent Config System Upgrade (`brainiak-subagents`)
- [x] `SubagentProviderKind` enum: `IdeProvider`, `ManagedRemoteApi`, `LocalMicroAgent`
- [x] Extend `SubagentProfile` with `model_provider_id`, `model_id`, `provider_kind`
- [x] File installers with backup-before-overwrite (`.brainiak.bak`)
- [x] Generated config targets: `.github/copilot-instructions.md`, `AGENTS.md`, `CLAUDE.md`, `.cursor/rules/*.mdc`, `.clinerules`, `.opencode/AGENTS.md`, `codex-cli/AGENTS.md`, `.continue/config.json`
- [x] Dry-run preview mode via `install_profile(..., dry_run: bool)`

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

### ✅ Phase 11 — Dashboard & REST API (`brainiak-api` + `apps/dashboard`)
- [x] `brainiak-api` crate with Axum: **~34 REST routes** implemented:
  - `GET/POST/DELETE /workspaces`, `GET /workspaces/:id`
  - `POST /context/prepare`, `GET /context/orientation/:id`
  - `GET /graph/:id`
  - `GET/POST /memory/:ws/record`, `GET /event-memory/:ws`
  - `GET /audit`, `GET/POST/DELETE /providers`, `GET /providers/:id/test/models`
  - `POST /backup/run`, `POST /backup/:id/restore`, `GET /backup/:id/list`
  - `GET /api/v1/version`, `GET /api/v1/local-key`
  - `GET/POST /subagents`, `GET/PUT /subagents/ide-file`, `GET /subagents/ide-files`
  - `GET/POST /projects`, `GET /projects/discover`, `POST /projects/confirm`
  - `GET/POST /conversations`, `GET /conversations/search/sources/messages/:id`, `POST /conversations/import/sync-vscode`
  - `GET /skills/:ws`, `POST /embedding/configure/batch`
  - `POST/GET /ops/index/graph/doctor/knowledge/populate/:id`, `POST/GET /settings`, `GET /knowledge`
- [x] Dashboard React SPA (single-file `main.tsx` ~5000 lines, state-based routing without React Router):
  - Workspaces, Projects, Settings, Graph 2D, Memory, Event Memory, Conversations, Skills, Providers, Context, Audit, Security, Backup, Knowledge

### ✅ Phase 12 — Comprehensive Test Suite
- [x] Unit tests for all major crates (34+ passing across workspace)
- [x] Integration tests for MCP tool pipeline in `brainiak-mcp` (15 passing, 0 failing)
- [x] Policy evaluation edge-case matrix in `brainiak-policy` (15 tests)
- [x] `assert_cmd` CLI smoke tests for `--version`, `--help`, `workspace list`
- [x] Storage migration test: `schema_migrations` table tracks versions
- [x] Backup key rotation test: different keys produce different ciphertexts

---

## Summary Statistics

| Phase | Status | Crates Affected |
|-------|--------|-----------------|
| 0 | ✅ Done | `.gitignore` |
| 1 | ✅ Done | `brainiak-core`, `brainiak-mcp` |
| 2 | ✅ Done | `brainiak-storage` |
| 3 | ✅ Done | `brainiak-policy` |
| 4 | ✅ Done | `brainiak-graph` (new) |
| 5 | ✅ Done | `brainiak-indexer` |
| 6 | ✅ Done | `brainiak-retrieval`, `brainiak-mcp` |
| 7 | ✅ Done | `brainiak-models` |
| 8 | ✅ Done | `brainiak-agents` (new) |
| 9 | ✅ Done | `brainiak-subagents` |
| 10 | ✅ Done | `brainiak-backup`, `apps/cli` |
| 11 | ✅ Done | `brainiak-api`, `apps/dashboard`, `apps/desktop` |
| 12 | ✅ Done | All crates |

**12 of 12 phases complete.**

All completed code passes VS Code diagnostics (`cargo check`) with no errors.
Test suite: 66+ passing, **0 failing** (all workspace + CLI tests green).

---

## Priority Order for Remaining Work

1. ✅ ~~**Componentize dashboard**~~ — **DONE** (split `main.tsx` ~3284 lines → 31 modular files with Atomic Design + Zustand)
2. ✅ ~~**Add graph audit and backup routes**~~ — **DONE** (AuditPage, BackupPage, GraphPage all present in App.tsx routing)
3. ✅ ~~**PlanetScale sync provider**~~ — **DONE** (`PlanetScaleSync` implemented with MySQL HTTP API gRPC-web endpoint, `create_sync_provider` updated, 3 new tests passing)
4. **BitNet local model** — full integration beyond scaffold/heuristic (Phase beyond 12)
5. **Conversation compaction** — complete summarisation algorithm (markers present, algorithm partial)
6. **Integration tests for REST API** — tower-tests for ~34 endpoints
7. ✅ ~~**Fix `AppState` contention**~~ — **DONE** (moved `Connection` into `std::sync::Mutex<Connection>`; removed `tokio::sync::Mutex<AppState>` so `SharedState = Arc<AppState>`)
8. **Per-workspace access control** — currently single API key for all
9. **TLS/HTTPS support** on REST API
10. **Key rotation** for API token and backup key
11. **brainiak-sync tests** — no test module exists in the crate

---

## Appendix: Dashboard Componentization Details

The dashboard was refactored from a single 3284-line `main.tsx` into a modular architecture:

### Architecture
- **Atomic Design**: atoms → molecules → organisms → templates → pages
- **State Management**: Zustand 5.0.14 with persist middleware (replaces React Context)
- **Routing**: React.lazy + Suspense for code splitting (17 chunks)
- **Styling**: Inline CSS with oklch() color palette, CSS-in-JS via style objects

### File Structure (31 files)
- `main.tsx` — entrypoint (~80 lines: CSS injection + error handlers + createRoot)
- `App.tsx` — root with lazy-loaded routes, Suspense, Zustand integration
- `store/` — Zustand stores (workspace, ui, settings)
- `components/atoms/` — Bdg, Btn, Card, Icon, Input, Link, Spinner, Txt
- `components/molecules/` — NavItem, SearchBar, StatCard, Toast
- `components/organisms/` — Header, Sidebar, DataTable, Modal, Terminal
- `components/templates/` — DashboardLayout, AuthLayout, EmptyState
- `pages/` — 16 page components (Workspaces, Projects, Settings, Graph, Memory, etc.)
