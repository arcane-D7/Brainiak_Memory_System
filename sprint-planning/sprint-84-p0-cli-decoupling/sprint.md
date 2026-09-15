# Sprint 84 — CLI Decoupling: Zero Migrated Crates Linked Into the Host, BOUNDARY Becomes a Failing Gate

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | CLI decoupling — process + plugin dispatch for every subcommand |
| **Sprint Goal**       | Remove every migrated-crate dependency from `brainiak-cli` (and `brainiak-desktop`) so `cargo tree` shows zero violations, flip the BOUNDARY health-check gate from report-only to failing, and prove the host hash is stable across a module-only change. |
| **Duration Estimate** | ~4 weeks                                            |
| **Priority**          | P0                                                  |
| **Sprint Type**       | Architecture                                        |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | Sprint 83 cutover caveat — CLI still links 13+ migrated crates for its thin dispatch layer |
| **Depends On**        | Sprint 83 (wasm modules, registry, host fns) |
| **Status**            | ✅ Complete                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

The CLI (`apps/cli`) directly imports `brainiak_agents`, `brainiak_backup`,
`brainiak_git`, `brainiak_graph`, `brainiak_indexer`, `brainiak_memory`,
`brainiak_models`, `brainiak_search`, `brainiak_subagents`, `brainiak_gateway`,
`brainiak_sync`, `brainiak_telemetry`, and more — so every domain change still
rebuilds `brainiak.exe` and resets Defender ASR hash reputation. Sprint 84
converts each subcommand into one of three dispatch shapes: (a) process call
to a `brainiak-*` binary (the S81/S82-004 path, extended to every service),
(b) WASM plugin tool dispatch through `register_plugin_tools`, or (c) host
API call for trust-anchor operations. The desktop app gets the same treatment
via its Tauri command layer. At the end, `check-host-boundary.ps1` exits 1 on
any violation and the health-check BOUNDARY gate fails the build on regress.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S84-001 — Dispatch inventory: map every CLI subcommand to its target shape

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S84-001                   |
| **Title**            | Audit all CLI subcommands: process vs plugin vs host-API |
| **Priority**         | P0                        |
| **Type**             | Architecture              |
| **Estimated Effort** | M                         |
| **Source Finding**   | `use brainiak_*` audit in apps/cli — 13+ migrated crates imported |
| **Status**            | ✅ Complete                 |

#### Context

Without a per-subcommand map, decoupling drifts: some commands keep direct
imports "temporarily" forever. This ticket produces the authoritative table
(`docs/cli-dispatch.md`): every `Commands::*` variant → target shape
(process/plugin/host-API) → owning module/binary → acceptance owner ticket
(S84-002..S84-005). The table is the definition of done for the sprint.

#### Acceptance Criteria

- [ ] `docs/cli-dispatch.md` lists every CLI subcommand with its target dispatch shape and owning ticket.
- [ ] Each row names the exact migrated-crate imports it eliminates.
- [ ] `brainiak --help` output snapshot recorded as the UX baseline (must not change except module-provenance lines).
- [ ] Run the health check command successfully.

### S84-002 — Process dispatch: index, sync, backup, sandbox, terminal subcommands

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S84-002                   |
| **Title**            | Route 5 service subcommands to brainiak-* binaries |
| **Priority**         | P0                        |
| **Type**             | Refactor                  |
| **Estimated Effort** | L                         |
| **Source Finding**   | S82-004 binaries exist but CLI still calls the crates in-process |
| **Status**            | ✅ Complete                 |

#### Context

`brainiak-sync/backup/sandbox/terminal/indexer` binaries exist (S82-004),
but `apps/cli` still calls `brainiak_indexer::IndexManager`,
`brainiak_sync::*`, `brainiak_backup::*` etc. directly. Each subcommand
becomes a thin argv-forward to its binary (the S81 `run_external_subcommand`
path), with JSON passthrough so `--json` output shapes are unchanged.

#### Acceptance Criteria

- [ ] `brainiak index|sync|backup|sandbox|terminal ...` dispatch to binaries; no `use brainiak_indexer|sync|backup|sandbox|terminal` remains in `apps/cli`.
- [ ] CLI integration tests pass unchanged (same argv, same JSON shapes).
- [ ] Missing-binary case prints actionable install guidance (not a panic).
- [ ] Run the health check command successfully.

### S84-003 — Plugin dispatch: search, graph, memory, context subcommands

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S84-003                   |
| **Title**            | Route search/graph/memory/context to WASM plugin tools |
| **Priority**         | P0                        |
| **Type**             | Refactor                  |
| **Estimated Effort** | XL                        |
| **Source Finding**   | `bm25_rank`, `build_workspace_graph`, `load_graph_db`, `search_workspace_memory_unified`, `handle_tool` used in-process |
| **Status**            | ✅ Complete                 |

#### Context

The read/query subcommands (`brainiak search`, `brainiak graph build|show|
export|god-nodes`, `brainiak memory list|search|add-*`, `brainiak context
prepare|search-*|preview-patch`) call `brainiak_search`, `brainiak_graph`,
`brainiak_memory`, `brainiak_indexer` types directly. They become plugin
tool invocations: build a `ToolRequest` from CLI args, dispatch through the
registered WASM module (S83 guests), print the `ToolResponse`. The native
`handle_tool` path stays only for host-resident tools.

#### Acceptance Criteria

- [ ] No `use brainiak_search|graph|memory|indexer|retrieval` remains in `apps/cli`; subcommands dispatch via plugin tools with identical stdout/JSON.
- [ ] Parity tests: CLI output before/after matches on the fixture workspace (recorded golden files).
- [ ] `brainiak search --help` etc. unchanged from the UX baseline.
- [ ] Run the health check command successfully.

### S84-004 — Host-API dispatch: model, agent, subagent, gateway, policy, audit

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S84-004                   |
| **Title**            | Route model/agent/subagent/gateway/policy/audit to host API or drivers |
| **Priority**         | P0                        |
| **Type**             | Refactor                  |
| **Estimated Effort** | XL                        |
| **Source Finding**   | `brainiak_models::create_client`, `brainiak_agents::*`, `brainiak_subagents::*`, `brainiak_gateway::*` in-process |
| **Status**            | ✅ Complete                 |

#### Context

The remaining subcommands touch providers and agents. `brainiak model
add|test|chat|catalog` moves to the driver-manifest path (S82-007 loader:
resolve provider → driver, never link the adapter crate). `brainiak agent|
subagent` moves to `brainiak-agent-*` process dispatch + agent-module tools.
`brainiak gateway serve|status`, `policy`, and `audit` move to the host REST
API client (localhost) — the CLI becomes an API consumer like the dashboard.

#### Acceptance Criteria

- [ ] No `use brainiak_models|agents|subagents|gateway` remains in `apps/cli`.
- [ ] `brainiak model list` shows driver provenance; `chat` works through the driver loader.
- [ ] `brainiak agent run` dispatches to the external runner binary.
- [ ] `gateway/policy/audit` subcommands call the local REST API (same JSON as direct calls).
- [ ] Run the health check command successfully.

### S84-005 — Desktop decoupling: Tauri commands via the same dispatch

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S84-005                   |
| **Title**            | Remove migrated crates from brainiak-desktop |
| **Priority**         | P0                        |
| **Type**             | Refactor                  |
| **Estimated Effort** | L                         |
| **Source Finding**   | Boundary guard reports ~20 violations for brainiak-desktop |
| **Status**            | ✅ Complete                 |

#### Context

The desktop app links nearly every migrated crate (it embeds the API server
+ dashboard). Its Tauri commands must go through the same three dispatch
shapes: process calls for services, plugin dispatch for tools, localhost
REST for everything the API already serves. The desktop binary keeps only:
window management, tray, IPC bridge, view host.

#### Acceptance Criteria

- [ ] `cargo tree -p brainiak-desktop` shows zero migrated crates.
- [ ] Desktop smoke test: launch, dashboard loads, one tool call + one view render succeed.
- [ ] Run the health check command successfully (including `-WithUI` Tauri gate at least once).

### S84-006 — Enforce: BOUNDARY becomes a failing gate + hash-stability proof

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S84-006                   |
| **Title**            | Flip boundary guard to failing; prove host hash stable across module change |
| **Priority**         | P0                        |
| **Type**             | Release                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Sprint goal — the shell is provably fixed-hash |
| **Status**            | ✅ Complete                 |

#### Context

With S84-001..S84-005 done, `check-host-boundary.ps1` must exit 1 on any
violation and the health-check BOUNDARY gate must fail the build. Proof:
record `brainiak.exe` SHA-256, ship a module-only change (e.g. tweak a tool
description + rebuild the wasm), re-verify the host hash is byte-identical.
Record before/after binary sizes in the sprint notes.

#### Acceptance Criteria

- [ ] `check-host-boundary.ps1` exits 1 on violations (report-only mode removed); BOUNDARY gate fails the health check on regress (verified by a temporary re-added dep test).
- [ ] Hash-stability proof documented: host SHA-256 unchanged across a module-only change; binary sizes recorded.
- [ ] `docs/plugin-abi.md` + `docs/modules.md` updated with the dispatch shapes.
- [ ] Full health check passes; sprint marked ✅ Complete only with all S84-001–S84-006 green.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-84): CLI decoupling — zero migrated crates in host, BOUNDARY enforced, hash-stable shell"

- S84-001: dispatch inventory (docs/cli-dispatch.md)
- S84-002: service subcommands → brainiak-* binaries
- S84-003: search/graph/memory/context → WASM plugin dispatch
- S84-004: model/agent/gateway → drivers, runners, host API
- S84-005: desktop decoupling
- S84-006: BOUNDARY failing gate + hash-stability proof
```

