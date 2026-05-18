# Changelog

All notable changes to Brainiak Memory System are documented here.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

---

## [0.1.0-alpha.1] - 2026-05-18

### Added

**Core infrastructure**
- 22-crate Rust workspace with edition 2024 and workspace resolver "2"
- SQLite WAL storage (`~/.brainiak/auth.db`) via `rusqlite` bundled
- Tables: `workspaces`, `model_providers`, `subagent_profiles`, `audit_events`,
  `memory_episodes`, `memory_facts`, `graph_nodes`, `graph_edges`,
  `backup_manifests`, `app_config`, `users`, `mcp_clients`, `workspace_policies`
- `brainiak init` — first-run setup (password hash, API key, directories)
- `brainiak doctor` — installation health check
- `brainiak smoke-test` — end-to-end functional test (storage, memory, MCP tools)
- `brainiak release-check` — pre-release validation command

**CLI (`brainiak`)**
- `workspace create/list/status/set-mode`
- `index rebuild/status`
- `context prepare/search-memory/search-global/preview-patch`
- `mcp start/status/clients/register-client`
- `security sessions/unlock/clients/audit`
- `subagent setup/create/models/test/install`
- `backup setup/test/run/restore/list`
- `model add/list/remove/test/models/chat` — all SQLite-backed (no file-based JSON)
- `agent create/list/show/run` — provider resolved from SQLite
- `api` — start REST API server
- `api-key` — print current Bearer token
- Legacy `~/.brainiak/providers.json` auto-migrated to SQLite on first `model` command

**MCP server** (13 tools, stdio JSON-RPC 2.0)
- `prepare_context_pack` — enriched with memory hits, graph themes, policy notes, provider constraints
- `get_workspace_orientation`
- `find_symbol`, `find_file_by_intent`, `search_workspace`, `get_related_tests`
- `record_memory_event`, `search_workspace_memory`
- `run_task`, `evaluate_policy`, `get_audit_log`
- `register_mcp_client`, `generate_subagent_config`
- `.vscode/mcp.json` generated on `brainiak init`

**REST API** (Axum 0.8, `127.0.0.1:7747`)
- Bearer token authentication (constant-time comparison)
- Per-IP rate limiting (100 req/min via `governor`)
- CORS enabled
- Endpoints: workspaces, memory, context, graph, providers, subagents, backup, index, audit, auth

**Dashboard** (single-file React, no external runtime deps)
- Workspace management, memory browser, graph view, context pack explorer,
  providers, subagents, backup pages
- Context Pack page renders real `ContextPack` shape (files, snippets, tests, decisions, risks, policy notes)
- Provider kind values match backend `snake_case` serialization

**Memory and retrieval**
- Hybrid BM25 + cosine + RRF search
- Episode recording, semantic facts, themes
- Knowledge graph (nodes + edges per workspace)
- Optional embedding provider for semantic search; BM25 fallback when not configured

**Backup**
- AES-GCM encrypted backup payload
- Manifest-based restore
- Device key at `~/.brainiak/secrets/backup.key`

**Policy engine**
- Protected path filtering (`.env`, `.ssh`, private keys)
- Workspace-scoped command allowlist
- Audit log of all decisions

**CI**
- GitHub Actions: Rust (Ubuntu + Windows), Dashboard (Node 22), Security audit
- Checks: `cargo fmt`, `cargo clippy -D warnings`, `cargo build --release`, `cargo test`
- Dashboard: `tsc --noEmit`, `vite build`

### Changed

- `model_providers` and `subagent_profiles` fully migrated from file-based JSON to SQLite
- Shared conversion helpers `provider_config_to_stored` / `stored_to_provider_config` moved to `brainiak-storage` crate (used by both API and CLI)
- `prepare_context_pack` now populates `prior_decisions`, `themes`, `policy_notes`, `provider_constraints` from SQLite instead of returning empty arrays
- CLI `parse_kind` now returns an error on unknown kind values instead of silently defaulting

### Fixed

- Dashboard ContextPackPage expected old `{ files: ContextFile[], token_budget, tokens_used }` shape; now renders real `ContextPack` backend shape
- Dashboard provider kind dropdown used PascalCase values (`OpenAiCompatible`); fixed to `snake_case` (`open_ai_compatible`)
- Dashboard memory browser called wrong endpoint; now calls `/api/v1/memory/:id/episodes`
- Dashboard graph page called `/context/prepare`; now calls dedicated `/api/v1/graph/:id`
- Clippy `collapsible_if` lints in `list_backups` handler

### Known Limitations

- **Alpha quality** — storage schema may change between releases without migration
- **Managed agents are experimental** — not suitable for production use
- **Dashboard is minimal** — functional but not polished
- **BitNet local model** — scaffold only, not functional
- **Cloud/online storage** — scaffold only; no working cloud integration
- **No binary releases** — install from source only
- **No team/multi-user support** — single-user local only
- **Embeddings require an external provider** — no bundled embedding model

---

[Unreleased]: https://github.com/Freitas-MA/Brainiak_Memory_System/compare/v0.1.0-alpha.1...HEAD
[0.1.0-alpha.1]: https://github.com/Freitas-MA/Brainiak_Memory_System/releases/tag/v0.1.0-alpha.1
