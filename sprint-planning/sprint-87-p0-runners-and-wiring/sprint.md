# Sprint 87 — Real Runners & Bridge Wiring: Every Module Binary Does Real Work

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | Real runners — backup/agent/driver binaries do real work, storage bridge wired end-to-end |
| **Sprint Goal**       | Replace the status-stub module binaries with real implementations (backup/restore, agent runner, first model driver), and wire `storage_tables` from manifests into every plugin request so WASM tools hit real data. |
| **Duration Estimate** | ~3 weeks                                            |
| **Priority**          | P0                                                  |
| **Sprint Type**       | Feature                                             |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | Sprint 86 wrap-up — runners are status stubs; StorageHandle exists but no module receives `storage_tables` |
| **Depends On**        | Sprint 86 (registry, update channel) |
| **Status**            | ✅ Complete                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Sprints 84-86 delivered the architecture; several binaries are still shells.
`brainiak-backup` prints "ready" but performs nothing; the agent runner is
the CLI's in-process path; no `brainiak-driver-*` exists; and although
`StorageHandle.query_json` executes real allowlisted SELECTs, the request
envelope never carries `storage_tables`, so every plugin storage call is
denied in practice. This sprint: (1) moves the existing backup logic into
the module binary, (2) creates a real `brainiak-agent` runner binary driving
the harness loop, (3) ships `brainiak-driver-anthropic` speaking the
stdio JSON-RPC driver protocol, (4) wires manifest `storage.tables` +
`net.hosts` into the dispatch envelope in the CLI and API, end-to-end
tested with the util-memory and core-search WASM tools reading real rows.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S87-001 — brainiak-backup real: move backup/restore logic into the module binary

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S87-001                   |
| **Title**            | backup/restore/list implemented in brainiak-backup binary |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Binary prints status only; logic lives in `brainiak-backup` crate unused by it |
| **Status**            | ✅ Complete                 |

#### Context

The S82-004 binary is a status stub while the real logic
(`load_graph_db`, `create_backup_payload`, `restore_with_manifest`) sits in
crates the CLI no longer links. The binary gains subcommands `run/restore/
list/test` that open auth.db itself (key at `~/.brainiak/secrets/backup.key`),
reusing the crate. Output shapes preserved from the old CLI implementation
(`backup_created:`, `backup_restored episodes:...`).

#### Acceptance Criteria

- [ ] `brainiak-backup run --workspace <id>` creates a real encrypted archive in `~/.brainiak/backups/` with manifest + latest pointer.
- [ ] `restore` re-inserts episodes/facts/events and writes the legacy `memory.json` fallback.
- [ ] `list` renders the id/created/size/workspace table; `test` round-trips encryption.
- [ ] `brainiak backup run|restore|list|test` (CLI process dispatch) produces byte-identical stdout to the pre-decoupling implementation (golden test).
- [ ] Run the health check command successfully.

### S87-002 — brainiak-agent runner binary

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S87-002                   |
| **Title**            | brainiak-agent: standalone harness-loop runner over stdio/CLI |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | Agent commands still call `run_managed_agent` in-process (boundary exception) |
| **Status**            | ✅ Complete                 |

#### Context

The runner binary removes the last direct `brainiak_agents` linkage from
the CLI's runtime path: `brainiak agent run` forwards to the binary, which
loads the agent profile JSON, drives the harness loop (tools via plugin
dispatch, model via driver resolution), and streams JSON events on stdout —
the same event shapes `brainiak run --json` emits.

#### Acceptance Criteria

- [ ] `brainiak-agent run --profile <id> --task <t> --json` streams harness events (identical shapes to `brainiak run --json`).
- [ ] Profile store read from `~/.brainiak/agents/`; `brainiak agent create/list/show` keep working through the CLI (file I/O stays in the CLI, execution in the binary).
- [ ] Boundary: `brainiak_agents` removed from CLI direct deps; agent.rs becomes dispatch-only.
- [ ] Run the health check command successfully.

### S87-003 — brainiak-driver-anthropic: first real model driver

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S87-003                   |
| **Title**            | Anthropic driver process implementing the S85-003 stdio protocol |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | `ProcessDriver` exists; no driver binary implements the protocol |
| **Status**            | ✅ Complete                 |

#### Context

The driver protocol (health/list_models/chat) is defined; the first driver
proves it. `brainiak-driver-anthropic` wraps the existing Anthropic adapter
logic (moved into the driver crate), speaks the line-delimited JSON protocol
on stdio, and reads the API key from `BRAINIAK_ANTHROPIC_API_KEY` or the
stored provider config. `load_default_model_client` prefers a resolved
driver; the in-process adapter remains the fallback (transition).

#### Acceptance Criteria

- [ ] `brainiak-driver-anthropic driver` speaks the protocol: health/list_models/chat verified with a mock-over-stdio test.
- [ ] `load_default_model_client` resolves the driver when installed (test with a fixture driver script).
- [ ] `brainiak model chat --provider anthropic` streams through the driver; provenance shows `driver: process`.
- [ ] Streaming (`stream_chat`) works through the driver (chunked JSON lines).
- [ ] Run the health check command successfully.

### S87-004 — Storage + net envelope wiring: plugins hit real data

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S87-004                   |
| **Title**            | Manifest storage.tables/net.hosts injected into every dispatch |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | `dispatch_plugin_tool` never sends `storage_tables`; util-memory/core-search calls fail closed |
| **Status**            | ✅ Complete                 |

#### Context

`dispatch_plugin_tool` (CLI) and the harness provider (API) must read the
module manifest's `storage.tables` and `net.hosts` and inject them as
`storage_tables`/`net_hosts` in the request envelope, along with the
`StorageHandle` via `call_tool_with_storage`. End-to-end proof: `util-memory`
search reads real episode rows from auth.db through the WASM guest.

#### Acceptance Criteria

- [ ] Manifests gain `storage.tables: []` / `net.hosts: []` (validated schema).
- [ ] `dispatch_plugin_tool` + harness provider inject tables/hosts + StorageHandle; `memory.search` returns real episodes on a fixture DB (integration test).
- [ ] Table allowlist still enforced end-to-end: a query for a non-listed table is denied (existing test extended).
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-87): real runners — backup/agent/driver binaries do real work, storage bridge wired end-to-end"

- S87-001: brainiak-backup real (run/restore/list/test)
- S87-002: brainiak-agent runner binary (harness loop out of CLI)
- S87-003: brainiak-driver-anthropic (first driver process)
- S87-004: storage.tables/net.hosts envelope wiring (plugins hit real data)
```


