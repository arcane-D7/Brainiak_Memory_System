# Changelog

All notable changes to Brainiak Memory System are documented here.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

### Added

**Local AI Gateway** (`brainiak-gateway` crate — Sprints 29-37 COMPLETE)

- OpenAI-compatible local proxy for GitHub Copilot BYOK
- Endpoints: `GET /health`, `GET /v1/models`, `POST /v1/chat/completions` (streaming + non-streaming)
- Canonical internal types separating Copilot format from provider format
- Response sanitizer (strips provider extras, normalizes usage)
- SSE streaming with `data: [DONE]` terminator
- 5 provider adapters with per-provider capabilities:
  - OpenAI-compatible, Umans (reasoning effort, websearch), OpenRouter, Anthropic (format conversion), Local (Ollama)
- `brainiak.providers.yaml` configuration with providers, models, and aliases
- Model alias resolver (`brainiak/home_app/debug` → provider + upstream model)
- Header injector (custom headers, reasoning effort, websearch provider)
- Secret firewall:
  - Secret scanner (15+ types: OpenAI, Anthropic, GitHub, JWT, private keys, AWS, Google, Azure, Stripe, Supabase, DB URLs, high-entropy)
  - Placeholder vault (memory-only, HMAC-SHA256 fingerprinting, `NeverStore` policy for private keys)
  - Request redactor (all surfaces: messages, tool calls, parameters)
  - Safe rehydrator (rejects model-invented placeholders, policy-controlled)
  - Policy audit log (`policy_audit_log` SQLite table with query by request/workspace/date)
- Context compiler:
  - Workspace resolver (alias-based + path inference fallback)
  - Project profiles (`brainiak.profiles.yaml` with per-project stack, rules, skills, tools)
  - Skill library (external to Copilot, index.json loader, wildcard selection)
  - Rule compiler (6 priority-ordered sections, budget-aware)
  - Context budget manager (Minimal/Default/DeepDebug profiles)
- Conversation graph:
  - Graph nodes (17 types) and edges (11 types) with SQLite storage
  - Deterministic retrieval with scoring formula (semantic, project, files, task, recency, pinned)
  - Relevance progression (9 lifecycle states: candidate→selected→used→validated→pinned, stale, superseded, contradicted, discarded)
  - Cross-conversation retrieval (same-project, security-filtered, pinned decisions)
- Tool runtime:
  - Tool registry with 9 categories and 4 profiles (readonly, coder, troubleshooter, web_debug)
  - Tool call validation (7 checks: exists, schema, workspace boundary, path safety, secret policy, destructive, approval)
  - Server-side execution with secret redaction on tool results
  - HITL approval for sensitive actions (delete, write outside, read .env, git push, deploy)
- Observability & telemetry:
  - Local telemetry with 20+ metrics per request (TTFT, latency, tokens, retries, rate limits)
  - Provider metrics normalizer (OpenAI, Anthropic, OpenRouter, Umans)
  - Model benchmark with 8 ranking categories (debugging, latency, cost, stability)
  - Internal dashboard endpoints (`/dashboard`, `/metrics/models`, `/metrics/providers`, etc.)
  - `gateway_telemetry` SQLite table with indexes
- Smart routing & fallback:
  - Provider router (task type, capabilities, latency/cost targets, privacy level, context size)
  - Fallback policies (rate limit, 5xx, timeout triggers with configurable chain)
  - Provider health checks (error rate, rate limit count, avg latency, availability)
  - Health status: healthy/degraded/unhealthy used in routing decisions
- Compatibility hardening & security:
  - OpenAI compatibility test suite (12 integration tests)
  - Copilot-specific fixtures (5 JSON payloads: simple-chat, code-edit, tool-call, streaming, large-context)
  - SSE compatibility validation (strict `data: {...}\ndata: [DONE]` format)
  - Localhost binding (`127.0.0.1` default) + optional bearer token auth (`BRAINIAK_GATEWAY_TOKEN`)
  - Encrypted local storage (AES-256-GCM key derivation)
  - Audit mode (diagnostic mode, pre-redaction prompt never saved by default)
- 775 tests total, clippy clean

### Changed

- `GatewayState` extended with optional `gateway_config` for provider aliases and `metrics_collector` for telemetry
- `GET /v1/models` returns aliases when gateway config is present
- `build_router()` now includes metrics endpoints (`/dashboard`, `/metrics/*`)
- `serve()` defaults to `127.0.0.1` binding (not `0.0.0.0`)
- `brainiak-storage` migrations add `policy_audit_log`, `conversation_nodes`, `conversation_edges`, `gateway_telemetry` tables with indexes

## [0.3.0] - 2026-06-09

### Added

- 14 new MCP tools (total: 26 — 15 public + 11 internal)
- ToolRegistry dispatch (single source of truth for manifest + dispatch)
- Event memory table (raw events, episodes, facts, themes)
- 5 sync providers fully implemented
- `SensitivityLevel` enum (`Public`, `Internal`, `Sensitive`, `Secret`)
- `DataGovernanceService` trait
- PII scrubbing pipeline
- Consent flow (`brainiak consent` CLI)
- Data retention policies
- Diversity re-ranking (MMR)
- Sensitivity enforcement at retrieval

### Changed

- Dashboard componentized (single-file → 31 modular files, Atomic Design + Zustand)
- MCP tool count: 12 → 26
- Context budget default: 4,000 → 12,000 tokens
- AppState contention fix (`Arc<Mutex<>>` → `Arc<RwLock>`)

### Fixed

- `search_workspace_memory` block_on deadlock risk
- `record_memory_event` event_type validation
- `preview_patch` protected path detection
- Dashboard `ContextPackPage` shape mismatch
- Dashboard provider kind dropdown PascalCase → snake_case
- Clippy `collapsible_if` lints

---

## [0.2.0] - 2026-05-28

### Added

- REST API (Axum 0.8, ~35 endpoints with Bearer auth and rate limiting)
- Dashboard (React SPA, 15 pages)
- Desktop app (Tauri v2, single-instance, system tray)
- Managed agents with tool loop and policy evaluation
- Subagent profiles with IDE config installers
- Backup encryption (AES-256-GCM + zstd)
- Knowledge graph (nodes, edges, god-nodes)
- Conversations import and search
- Skills workflow (create, approve, reject)
- Sync providers scaffold (Supabase, Turso, Neon, PlanetScale, Mongo Atlas)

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

**MCP server** (11 tools, stdio JSON-RPC 2.0)
- `prepare_context_pack` — enriched with memory hits, graph themes, policy notes, provider constraints
- `get_workspace_orientation`
- `find_symbol`, `find_file_by_intent`, `search_workspace`, `get_related_tests`
- `record_memory_event`, `search_workspace_memory`, `search_global_knowledge`
- `run_task`, `preview_patch`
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
- **Cloud/online backup** — implemented in v0.3.0 via 5 sync providers; local AES-GCM backup remains available
- **No binary releases** — install from source only
- **No team/multi-user support** — single-user local only
- **Embeddings require an external provider** — no bundled embedding model

---

[Unreleased]: https://github.com/Freitas-MA/Brainiak_Memory_System/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/Freitas-MA/Brainiak_Memory_System/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Freitas-MA/Brainiak_Memory_System/compare/v0.1.0-alpha.1...v0.2.0
[0.1.0-alpha.1]: https://github.com/Freitas-MA/Brainiak_Memory_System/releases/tag/v0.1.0-alpha.1
