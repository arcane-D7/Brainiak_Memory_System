# CLI Dispatch Inventory (S84-001)

Authoritative map of every `brainiak` subcommand to its target dispatch
shape after the S84 decoupling. Shapes:

- **process** — argv-forward to a `brainiak-*` binary on PATH / `~/.brainiak/bin`
- **plugin** — build a `ToolRequest`, dispatch through the registered WASM
  module (`register_plugin_tools` path)
- **host-api** — localhost REST call (the CLI becomes an API consumer)
- **host** — stays compiled in (trust anchor: storage, auth, policy, plugins)

"Eliminates" names the migrated-crate imports removed from `apps/cli`.

## main.rs subcommands

| Subcommand | Shape | Target | Eliminates | Ticket |
| ---------- | ----- | ------ | ---------- | ------ |
| `init/login/api-key/doctor/api/mcp` | host | trust anchor (auth/api/mcp loader) | — | — |
| `workspace` | host | storage | — | — |
| `index rebuild/status` | process | `brainiak-indexer` binary | `brainiak_indexer`, `AppService` | S84-002 |
| `context prepare/search-memory/search-global/preview-patch` | plugin | `core-context` + `core-search` wasm | `brainiak_indexer` (fixture default), `brainiak_mcp::handle_tool` for migrated tools | S84-003 |
| `search` | plugin | `core-search` wasm | `brainiak_search::{Doc, bm25_rank}` | S84-003 |
| `memory list/search/add-*` | plugin | `util-memory` wasm | `brainiak_memory::*` | S84-003 |
| `graph build/show/export/god-nodes` | plugin | `core-graph` wasm | `brainiak_graph::*` | S84-003 |
| `model add/list/test/models/remove/chat/catalog` | host-api + driver | driver loader (S85-003 ABI) / REST | `brainiak_models::{create_client, validate_provider_config, ChatMessage, ChatRequest}` | S84-004 |
| `agent create/list/run/show/run-history` | process | `brainiak-agent` runner binary | `brainiak_agents::*` | S84-004 |
| `subagent setup/create/models/test/install` | process | `brainiak-subagent` binary | `brainiak_subagents::*` | S84-004 |
| `gateway serve/status` | host-api | REST gateway endpoints | `brainiak_gateway::{GatewayState, serve}` | S84-004 |
| `backup setup/test/run/restore/list` | process | `brainiak-backup` binary | `brainiak_backup::*` | S84-002 |
| `sync setup/push/pull/status/schema` | process | `brainiak-sync` binary | `brainiak_sync::*` | S84-002 |
| `policy *` | host | policy crate (trust anchor) | — | — |
| `audit list/export` | host | storage | — | — |
| `security *` | host | auth | — | — |
| `skills *` | host | harness skills (file-shaped) | — | — |
| `sessions *` | host | harness | — | — |
| `plugins/prompts/modules *` | host | plugins loader | — | — |
| `service *` | host | app_service (thin, stays) | — | — |
| `dashboard` | process | spawns `brainiak-desktop` (already) | — | — |
| `run` | host | harness loop (trust anchor) | — | — |
| `conversations detect/import/import-all/list/search/mark-compaction` | plugin | `util-conversations` wasm | `brainiak_conversations::*` | S84-003 |
| `telemetry *` | plugin | `util-telemetry` wasm | `brainiak_telemetry::*` | S84-003 |
| external `brainiak-*` | process | S81 fallthrough (already) | — | — |

## commands/ modules

| File | Migrated imports today | Target shape | Ticket |
| ---- | ---------------------- | ------------ | ------ |
| `agent.rs` | `brainiak_indexer`, `brainiak_models`, `brainiak_storage` | process (runner) + host (storage via API) | S84-004 |
| `backup.rs` | `brainiak_backup`, `brainiak_memory` | process | S84-002 |
| `conversations.rs` | `brainiak_conversations` | plugin | S84-003 |
| `gateway.rs` | `brainiak_gateway` | host-api | S84-004 |
| `model.rs` | `brainiak_models` | host-api + driver | S84-004 |
| `subagent.rs` | `brainiak_subagents` | process | S84-004 |
| `sync.rs` | `brainiak_sync`, `brainiak_memory` | process | S84-002 |

## Non-goals

- `brainiak_storage`/`brainiak_auth`/`brainiak_policy`/`brainiak_core`/
  `brainiak_api`/`brainiak_harness`/`brainiak_mcp`(loader)/`brainiak_plugins`
  remain host-resident (trust anchor, `docs/plugin-abi.md` §2).
- UX baseline: `brainiak --help` and per-subcommand output shapes unchanged
  (golden snapshots in ticket tests).

## Verification

Final gate: `scripts/check-host-boundary.ps1` exits 1 on any violation;
BOUNDARY health-check gate fails the build (S84-006).
