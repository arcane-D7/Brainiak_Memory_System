# Roadmap

## Current Version: v0.3.0 (June 2026)

## Completed ✅

- **Phase 1** — Core domain types (`brainiak-core`)
- **Phase 2** — SQLite storage schema + WAL + migrations (`brainiak-storage`)
- **Phase 3** — Policy engine with tool/file/provider evaluation (`brainiak-policy`)
- **Phase 4** — Knowledge graph with nodes, edges, god-nodes (`brainiak-graph`)
- **Phase 5** — Incremental indexer with cache, .gitignore, snippets (`brainiak-indexer`)
- **Phase 6** — Hybrid retrieval (BM25 + cosine + RRF), context budget, sensitivity filter (`brainiak-retrieval`)
- **Phase 7** — Universal model providers (OpenAI, Ollama, NIM, OpenRouter, vLLM, TGI) (`brainiak-models`)
- **Phase 8** — Managed agents with tool loop + policy evaluation (`brainiak-agents`)
- **Phase 9** — Subagent profiles, IDE config installers, dry-run preview (`brainiak-subagents`)
- **Phase 10** — Encrypted backups with AES-256-GCM + zstd (`brainiak-backup`)
- **Phase 11** — REST API (~35 endpoints) + Dashboard (15 pages) + Desktop Tauri (`brainiak-api`, `apps/dashboard`, `apps/desktop`)

## In Progress 🔄

- **BitNet local model** — scaffold only, heuristic classification active under `BRAINIAK_BITNET_ENABLED` flag
- ~~**PlanetScale sync provider**~~ — **DONE** (`PlanetScaleSync` implemented with MySQL HTTP API)
- **Conversation compaction** — marker detection (`COMPACTED`/`STOP`/`HANDOFF`) present, summarisation algorithm partial

## Remaining for v0.2.0

- [x] Componentize dashboard (split `main.tsx` ~3284 lines → 31 modular files with Atomic Design + Zustand)
- [ ] Add integration tests for REST API endpoints (tower-tests)
- [x] Fix `AppState` contention (`Arc<Mutex<>>` blocks per-request)
- [ ] Full BitNet local model integration
- [ ] Per-workspace access control (currently single API key for all)
- [ ] TLS/HTTPS support on REST API
- [ ] Key rotation for API token and backup key

## Completed After Audit (June 2026)

- [x] CLI version flags (`brainiak -v`, `brainiak -v --dev`)
- [x] Dev build counter with `build-meta.json`
- [x] SemVer release bump scripts (`pnpm release:mn`, `md`, `up`)
- [x] API endpoint `GET /api/v1/version`
- [x] Inline markdown rendering in KnowledgePage dashboard
- [x] pnpm shortcuts `build:install` / `build:install:quiet`
- [x] Fix MCP test assertions (12 tools not 11; `rm_everything` task removed)
- [x] `.continue/config.json` target for subagent installer
- [x] Automatic redaction logic for `ContextPack.redacted`
- [x] `assert_cmd` CLI smoke tests (`--version`, `--help`, `workspace list`)
- [x] Storage migration test (`schema_migrations` table)
- [x] Backup key rotation test (different keys → different ciphertexts)
- [x] Componentize dashboard (Atomic Design + Zustand + lazy loading)
- [x] PlanetScale sync provider (`PlanetScaleSync` with MySQL HTTP API gRPC-web, tests passing)
- [x] Implemented sync providers are complete (Supabase, Turso, Neon, PlanetScale, Mongo Atlas all done)

## Local AI Gateway Roadmap (June 2026)

A 9-sprint roadmap implementing the Brainiak Local AI Gateway — an OpenAI-compatible
local proxy that allows GitHub Copilot BYOK to use Brainiak as a proxy with secret
firewall, context compilation, knowledge graph integration, and smart routing.

**Source plan:** [`sprint-planning/brainiak-local-ai-gateway-implementation-plan.md`](sprint-planning/brainiak-local-ai-gateway-implementation-plan.md)

### Completed ✅ (ALL 9 SPRINTS)

- [x] **Sprint 29** — Minimum Compatible Gateway (`brainiak-gateway` crate, OpenAI-compatible endpoints, canonical types, sanitizer, pass-through provider, SSE streaming)
- [x] **Sprint 30** — Provider Adapters & Capabilities (5 adapters: OpenAI, Umans, OpenRouter, Anthropic, Local; YAML config, header injector, model aliases)
- [x] **Sprint 31** — Secret Firewall (scanner with 15+ secret types, placeholder vault with HMAC, request redactor, safe rehydrator, policy audit log in SQLite)
- [x] **Sprint 32** — Context Compiler (workspace resolver, project profiles, skill library, rule compiler, context budget manager)
- [x] **Sprint 33** — Conversation Graph (graph nodes/edges, deterministic retrieval with scoring, relevance progression, cross-conversation retrieval)
- [x] **Sprint 34** — Tool Runtime (tool registry with profiles, 7-step validation, server-side execution with redaction, HITL approval)
- [x] **Sprint 35** — Observability & Telemetry (local telemetry, provider metrics normalizer, model benchmark, dashboard endpoints)
- [x] **Sprint 36** — Smart Routing & Fallback (provider router, fallback policies, provider health checks)
- [x] **Sprint 37** — Compatibility Hardening & Security (OpenAI test suite, Copilot fixtures, SSE validation, localhost binding, encrypted storage, audit mode)

**Roadmap status: ✅ COMPLETE (2026-06-19) — 775 tests passing**

---

## MCP Improvements (June 2026)

See [`docs/mcp-action-plan-2026-06-08.md`](docs/mcp-action-plan-2026-06-08.md) for the full action plan.

**Completed:**
- [x] `preview_patch` — destructive detection: rename ops, protected paths (`.env`, `.ssh/`, lockfiles)
- [x] Search tools — parametrizar `limit` (`search_workspace`, `search_workspace_memory`, `search_global_knowledge`, `find_file_by_intent`)
- [x] `get_workspace_orientation` — add `index_status` block
- [x] `get_related_tests` — add `project_id` filter + document heuristic
- [x] `search_workspace_memory` — eliminate `block_on` deadlock risk (use `block_in_place` fallback)
- [x] `record_memory_event` — validate `event_type` enum, add `dedupe_key`, server-side secret scrub
- [x] `consolidate_memory` — add `dry_run` param
- [x] `configure_subagent` — validate `profile_json` is valid JSON
- [x] `run_task` — add `list_allowed_tasks` helper tool
- [x] `read_file` / `write_file` / `apply_patch` — new file primitives with path security
- [x] `run_health_checks` — detect project type, run `cargo check`/`typecheck`/`test --no-run`
- [x] Sync `mcp_tools_manifest` — advertise all 26 tools (15 public + 11 internal)
- [x] `MCP_TOOLS.md` — full rewrite with all 26 tools
- [x] `docs/MCP_TOOLS_UNSTABLE.md` — documentation for 11 internal tools

**Remaining post-audit:**
- [ ] `search_workspace` — migrate to BM25/FTS backend (currently O(n) linear scan)
- [ ] `search_workspace_memory` — fully async embedding (requires `handle_tool` async refactor)
- [ ] `record_memory_event` — full deduplication via `save_memory_event` ON CONFLICT
- [ ] `preview_patch` → staging tree → `run_health_checks` → `apply_patch` (validate-before-apply flow)
- [ ] Standardize all error responses to `{error, message, hint}` structure
- [ ] ToolRegistry macro/struct — single source of truth for manifest + dispatch
- [ ] Modularize `lib.rs` into `tools/*.rs`
