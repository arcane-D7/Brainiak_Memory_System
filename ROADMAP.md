# Roadmap

## Current Version: v0.1.0-alpha.1 (June 2026)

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
- [ ] Fix `AppState` contention (`Arc<Mutex<>>` blocks per-request)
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
