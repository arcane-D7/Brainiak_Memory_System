# Sprint 82 — Full Modularization: Every Service Becomes an Installable Module, Shell Stays Empty

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                                                                                         |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Full Modularization — services to modules, empty shell                                                                                                                                                                                                                        |
| **Sprint Goal**       | Convert every Brainiak service crate into an installable module (WASM plugin, prompt pack, `brainiak-*` binary, or UI view extension) so the host shell ships as the smallest possible fixed-hash binary that loads 100% of its functionality from `~/.brainiak/` at runtime. |
| **Duration Estimate** | ~6 weeks                                                                                                                                                                                                                                                                      |
| **Priority**          | P0                                                                                                                                                                                                                                                                            |
| **Sprint Type**       | Architecture                                                                                                                                                                                                                                                                  |
| **Primary Owner**     | Brainiak core team                                                                                                                                                                                                                                                            |
| **Source**            | User request 2026-09-14 ("todos os serviços devem se tornar módulos e o shell deve ser o mais simples e vazio possível") + Sprint 81 plugin infrastructure                                                                                                                    |
| **Depends On**        | Sprint 81 (plugin manifest, WASM runtime, consent, prompts-as-files, CLI extension point)                                                                                                                                                                                     |
| **Status**            | ✅ Complete                                                                                                                                                                                                                                                                    |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Sprint 81 delivered the extension machinery (WASM runtime, manifest + discovery,
policy consent, prompts-as-files, `brainiak-*` CLI fallthrough). Sprint 82 uses
that machinery to migrate **absolutely every service** out of the host binary:
all 25 `ToolRegistry` tools, all domain crates (retrieval, graph, search, sync,
backup, sandbox, terminal, indexer, AST, conversations, telemetry, audit,
techstack, subagents, agents), all dashboard pages, and all CLI subcommands
become installable modules. The shell that remains is the emptiest possible
host: plugin loader + policy gate + consent store + view host + IPC bridge —
nothing else. After this sprint, `brainiak.exe` changes only when the plugin
ABI itself changes, and every feature ships as a versioned artifact in
`~/.brainiak/` with zero hash impact on the host. Out of scope: changing the
plugin ABI wire format (that is Sprint 81's contract and stays frozen), and
migrating the storage/auth core (SQLite + auth.db remain host-resident as the
trust anchor — see S82-001 for the rationale and boundary).

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Module Inventory (source of truth for migration)

Every row below must end the sprint as an installable module. "Stay" means
host-resident by design (trust anchor / ABI surface only).

|   # | Current crate / surface                                                                               | Module kind                                | Target ticket |
| --: | ----------------------------------------------------------------------------------------------------- | ------------------------------------------ | ------------- |
|   1 | `brainiak-tools` (25 ToolRegistry tools)                                                              | WASM tool plugins (`~/.brainiak/plugins/`) | S82-002       |
|   2 | `brainiak-retrieval`                                                                                  | WASM plugin + prompt pack                  | S82-003       |
|   3 | `brainiak-graph`                                                                                      | WASM plugin + UI view                      | S82-003       |
|   4 | `brainiak-search`                                                                                     | WASM plugin                                | S82-003       |
|   5 | `brainiak-sync`                                                                                       | `brainiak-sync` external binary            | S82-004       |
|   6 | `brainiak-backup`                                                                                     | `brainiak-backup` external binary          | S82-004       |
|   7 | `brainiak-sandbox`                                                                                    | `brainiak-sandbox` external binary         | S82-004       |
|   8 | `brainiak-terminal`                                                                                   | `brainiak-terminal` external binary        | S82-004       |
|   9 | `brainiak-indexer`                                                                                    | `brainiak-indexer` external binary         | S82-004       |
|  10 | `brainiak-ast`                                                                                        | WASM plugin (pure compute, no fs)          | S82-005       |
|  11 | `brainiak-conversations`                                                                              | WASM plugin + UI view                      | S82-005       |
|  12 | `brainiak-telemetry`                                                                                  | WASM plugin (opt-in consent)               | S82-005       |
|  13 | `brainiak-audit`                                                                                      | WASM plugin                                | S82-005       |
|  14 | `brainiak-techstack`                                                                                  | WASM plugin                                | S82-005       |
|  15 | `brainiak-subagents` + `brainiak-agents`                                                              | prompt packs + `brainiak-agent-*` binaries | S82-006       |
|  16 | `brainiak-gateway` + `brainiak-models` + `brainiak-local-models` + `brainiak-bitnet`                  | provider driver modules                    | S82-007       |
|  17 | `brainiak-harness` loop                                                                               | stays (host core) + skills as prompt packs | S82-006       |
|  18 | Dashboard pages (21 pages in `apps/dashboard/src/pages/`)                                             | UI view extensions                         | S82-008       |
|  19 | CLI subcommands (`apps/cli`)                                                                          | thin dispatch to modules                   | S82-009       |
|  20 | `brainiak-storage` + `brainiak-auth` + `brainiak-policy` + `brainiak-core` + `brainiak-api`           | stay (trust anchor + ABI)                  | S82-001       |
|  21 | `brainiak-mcp` + `brainiak-app-service` + `brainiak-git` + `brainiak-tool-schema` + `brainiak-memory` | WASM plugin or external binary per fit     | S82-005       |

## Tickets

### S82-001 — Shell boundary: freeze the trust anchor + plugin ABI v1

| Field                | Value                                                            |
| -------------------- | ---------------------------------------------------------------- |
| **Ticket ID**        | S82-001                                                          |
| **Title**            | Define and freeze the minimal host: trust anchor + plugin ABI v1 |
| **Priority**         | P0                                                               |
| **Type**             | Architecture                                                     |
| **Estimated Effort** | M                                                                |
| **Source Finding**   | User request — "shell deve ser o mais simples e vazio possível"  |
| **Status**            | ✅ Complete                                                       |

#### Context

Without a written boundary, migration drifts: everything either stays in the
host (no benefit) or everything leaves (no trust root). The host must retain
exactly: plugin loader, WASM runtime, policy gate, consent store, prompt
resolver, view host, IPC bridge, SQLite storage, auth, and the plugin ABI
surface. Everything else migrates. This ticket writes that boundary down as
`docs/plugin-abi.md` (versioned contract) and adds a CI guard that fails when
a non-allowlisted crate is linked into the host binaries.

#### Acceptance Criteria

- [ ] `docs/plugin-abi.md` exists: ABI version, host-function list (fs-read, fs-write, net, exec, storage-query), manifest schema v1, UI view schema v1, semver policy for ABI changes.
- [ ] Host-allowlist guard exists (script or test): `brainiak` + `brainiak-desktop` host binaries may link only `brainiak-plugins`, `brainiak-storage`, `brainiak-auth`, `brainiak-policy`, `brainiak-core`, `brainiak-api`, `brainiak-harness`, `brainiak-mcp` (loader); any other workspace crate linkage fails the gate.
- [ ] `PluginManifest` gains `abi_version: u32` field with validation (reject `abi_version > HOST_ABI_VERSION`).
- [ ] `brainiak doctor` prints ABI version alongside host hash + plugin inventory.
- [ ] Run the health check command successfully.

### S82-002 — Migrate all 25 ToolRegistry tools to WASM plugins

| Field                | Value                                                        |
| -------------------- | ------------------------------------------------------------ |
| **Ticket ID**        | S82-002                                                      |
| **Title**            | Ship every ToolRegistry tool as a signed WASM plugin         |
| **Priority**         | P0                                                           |
| **Type**             | Feature                                                      |
| **Estimated Effort** | XL                                                           |
| **Source Finding**   | Module inventory row 1 — tools are the highest-churn surface |
| **Status**            | ✅ Complete                                                   |

#### Context

The 25 public tools in `ToolRegistry` are compiled into the host today, so
every tool fix rebuilds `brainiak.exe` and resets Defender ASR hash
reputation. Each tool (or coherent tool group) becomes a `.wasm` + signed
`manifest.json` published as a versioned artifact and loaded from
`~/.brainiak/plugins/` via the existing `register_plugin_tools` path. The
native registrations remain only as a `--offline-builtin` fallback until
S82-010 removes them.

#### Acceptance Criteria

- [ ] All 25 tools available as WASM plugins from `~/.brainiak/plugins/` with valid sha256 manifests; `brainiak plugins list` shows each tool-providing plugin.
- [ ] Plugin-provided tools pass the same ToolRegistry conformance tests as natives (name, description, JSON Schema, dispatch round-trip).
- [ ] Policy + consent enforced per plugin tool (`plugin:<name>` action, consent prompt on first use).
- [ ] WASM sandbox verified: plugin tools request only declared permissions; a permission-escalation test (undeclared fs/net access) fails closed.
- [ ] Run the health check command successfully.

### S82-003 — Migrate retrieval, graph, search to modules

| Field                | Value                                                    |
| -------------------- | -------------------------------------------------------- |
| **Ticket ID**        | S82-003                                                  |
| **Title**            | retrieval + graph + search as WASM plugins with UI views |
| **Priority**         | P0                                                       |
| **Type**             | Feature                                                  |
| **Estimated Effort** | XL                                                       |
| **Source Finding**   | Module inventory rows 2–4 — heaviest domain logic        |
| **Status**            | ✅ Complete                                               |

#### Context

`brainiak-retrieval`, `brainiak-graph`, and `brainiak-search` are the largest
domain crates and change often (ranking tweaks, index formats). They become
WASM plugins exposing tools (`retrieval.query`, `graph.traverse`,
`search.hybrid`) plus prompt packs for their query skills. The graph 3D view
(`Graph3DPage`) becomes the first UI view extension (see S82-008 schema),
proving the UI path end-to-end.

#### Acceptance Criteria

- [ ] `retrieval.query`, `graph.traverse`, `search.hybrid` (or equivalent namespaced names) callable via plugin tools with parity tests against native behavior.
- [ ] Prompt packs shipped for retrieval/graph query skills under `~/.brainiak/prompts/`.
- [ ] Graph 3D UI rendered from a view extension, not from dashboard-bundled code.
- [ ] Benchmarks show plugin-call overhead documented (p50/p99 per call) in the ticket notes.
- [ ] Run the health check command successfully.

### S82-004 — Migrate process-shaped services to `brainiak-*` binaries

| Field                | Value                                                                    |
| -------------------- | ------------------------------------------------------------------------ |
| **Ticket ID**        | S82-004                                                                  |
| **Title**            | sync, backup, sandbox, terminal, indexer as external subcommand binaries |
| **Priority**         | P0                                                                       |
| **Type**             | Feature                                                                  |
| **Estimated Effort** | XL                                                                       |
| **Source Finding**   | Module inventory rows 5–9 — services that already look like processes    |
| **Status**            | ✅ Complete                                                               |

#### Context

Sync, backup, sandbox, terminal, and indexer manage their own lifecycles
(daemons, long-running jobs, PTYs) and fit the Sprint 81 `brainiak-*`
external-subcommand path better than in-process WASM. Each becomes its own
binary (`brainiak-sync`, `brainiak-backup`, `brainiak-sandbox`,
`brainiak-terminal`, `brainiak-indexer`) discovered via PATH, with the CLI
dispatching transparently and `brainiak doctor` reporting their presence and
versions.

#### Acceptance Criteria

- [ ] All five binaries build from the existing crates with a thin `main.rs` each; CLI dispatches `brainiak sync|backup|sandbox|terminal|indexer ...` to them via the S81 fallthrough.
- [ ] Each binary supports `--version` and a `manifest` subcommand (name, version, ABI compat) consumed by `doctor`.
- [ ] Long-running modes (sync daemon, indexer watch) work standalone without the host process.
- [ ] Install docs updated (`docs/getting-started.md`): one install command per module.
- [ ] Run the health check command successfully.

### S82-005 — Migrate pure-compute and utility crates to WASM plugins

| Field                | Value                                                                                                         |
| -------------------- | ------------------------------------------------------------------------------------------------------------- |
| **Ticket ID**        | S82-005                                                                                                       |
| **Title**            | ast, conversations, telemetry, audit, techstack, mcp extras, memory, git, tool-schema, app-service as plugins |
| **Priority**         | P1                                                                                                            |
| **Type**             | Feature                                                                                                       |
| **Estimated Effort** | XL                                                                                                            |
| **Source Finding**   | Module inventory rows 10, 11–14, 21                                                                           |
| **Status**            | ✅ Complete                                                                                                    |

#### Context

The remaining library crates are pure compute or narrow utilities with no
reason to live in the host: AST/skeletonization, conversations helpers,
telemetry (opt-in), audit checks, techstack detection, MCP extra tools,
memory helpers, git helpers, tool-schema generation, app-service adapters.
Each becomes a WASM plugin (or a small group plugin, e.g. `brainiak-devkit`
for ast+techstack) following the S82-002 pattern.

#### Acceptance Criteria

- [ ] Every crate in scope ships as a WASM plugin with manifest; none remains linked into the host binaries (verified by the S82-001 allowlist guard).
- [ ] Telemetry plugin is consent-gated twice: install consent + runtime opt-in flag, with an explicit off-by-default test.
- [ ] Parity tests for each migrated capability (AST skeleton, techstack detect, audit checks, conversation helpers).
- [ ] Run the health check command successfully.

### S82-006 — Migrate agents, subagents, harness skills to prompt packs + agent binaries

| Field                | Value                                                                   |
| -------------------- | ----------------------------------------------------------------------- |
| **Ticket ID**        | S82-006                                                                 |
| **Title**            | Agent system as installable prompt packs and brainiak-agent-\* binaries |
| **Priority**         | P1                                                                      |
| **Type**             | Feature                                                                 |
| **Estimated Effort** | L                                                                       |
| **Source Finding**   | Module inventory rows 15, 17                                            |
| **Status**            | ✅ Complete                                                              |

#### Context

`brainiak-subagents`, `brainiak-agents`, and the harness skill library are
already file-shaped (prompts, skills, subagent definitions). They become
versioned prompt packs under `~/.brainiak/prompts/` and `~/.brainiak/skills/`,
while any executable agent runners become `brainiak-agent-*` external
binaries. The harness loop itself stays in the host (S82-001) but loads 100%
of its skills from packs — no builtin skill content remains compiled in.

#### Acceptance Criteria

- [ ] All builtin skills/subagent definitions loadable from `~/.brainiak/skills/` and `~/.brainiak/prompts/`; `brainiak prompts list` and `brainiak skills` show pack provenance (builtin-fallback vs installed-pack).
- [ ] No skill/prompt literal content remains compiled into the host (grep gate: `apps/cli` + host crates contain no `include_str!` of skill content except the 4 S81 fallback prompts, which are now also overridable).
- [ ] `brainiak-agent-*` binaries (if any runners exist) dispatch via external-subcommand path.
- [ ] Run the health check command successfully.

### S82-007 — Migrate model providers to driver modules

| Field                | Value                                                              |
| -------------------- | ------------------------------------------------------------------ |
| **Ticket ID**        | S82-007                                                            |
| **Title**            | gateway, models, local-models, bitnet as provider driver modules   |
| **Priority**         | P1                                                                 |
| **Type**             | Feature                                                            |
| **Estimated Effort** | XL                                                                 |
| **Source Finding**   | Module inventory row 16 — provider churn must not rebuild the host |
| **Status**            | ✅ Complete                                                         |

#### Context

Provider adapters churn with every upstream API change (Anthropic, OpenAI,
local models, BitNet). `brainiak-gateway`, `brainiak-models`,
`brainiak-local-models`, and `brainiak-bitnet` become driver modules behind
the frozen `ModelClient` ABI: the host knows only the trait + driver manifest,
and each provider ships independently. Adding a provider never rebuilds
`brainiak.exe` again.

#### Acceptance Criteria

- [ ] Provider driver manifest schema (`drivers/<name>/manifest.json`: provider id, models, capabilities) + loader in the host.
- [ ] At least two providers (e.g. Anthropic + one local driver) load as external drivers with thinking-matrix routing intact.
- [ ] `brainiak model list` shows driver provenance per provider.
- [ ] Provider API change (new model id) shippable as driver-only update, demonstrated by a driver-version bump test without host rebuild.
- [ ] Run the health check command successfully.

### S82-008 — UI Extension Point: dashboard pages as installable view extensions

| Field                | Value                                                                                                   |
| -------------------- | ------------------------------------------------------------------------------------------------------- |
| **Ticket ID**        | S82-008                                                                                                 |
| **Title**            | Every dashboard page becomes a view extension; shell ships a bare view host                             |
| **Priority**         | P0                                                                                                      |
| **Type**             | Feature                                                                                                 |
| **Estimated Effort** | XXL                                                                                                     |
| **Source Finding**   | User request — "mesmo a UI seja uma shell simples que recebe tudo via plugins"; module inventory row 18 |
| **Status**            | ✅ Complete                                                                                              |

#### Context

The dashboard (`apps/dashboard`, 21 pages) is the largest host-side surface
after the tools: every page change rebuilds the desktop app today. Following
the harness/extension pattern (core shell + contributed views, as in VS Code
and the DeepSeek harness reference), the shell keeps only a view host
(router, view registry, IPC bridge, consent-gated loading) while every page —
Overview, MemoryBrowser, Knowledge, Graph3D, Conversations, Providers,
GatewayMetrics, Policy, Security, Audit, Backup, Settings, and the rest —
becomes a view extension declared in its plugin manifest (`ui.views[]`) and
loaded from `~/.brainiak/views/` (or the plugin dir). WASM is NOT the UI
vehicle (extism has no DOM); views are declarative JSON schemas for simple
panels plus sandboxed webviews (local-path or URL) for rich pages, both
gated by consent like tool plugins.

#### Acceptance Criteria

- [ ] `ui.views[]` schema in `PluginManifest` (view id, title, route, kind: `declarative` | `webview`, entry path/URL, required permissions) with validation tests.
- [ ] Shell view host: route registry, lazy loading per view, isolation between views (one view cannot read another's state except via host broker), consent gate per view extension.
- [ ] All 21 existing pages migrated to view extensions; shell bundle contains only the host (router, registry, IPC, consent UI) — verified by a bundle-content gate (no page component compiled into the shell).
- [ ] Graph3D view (from S82-003) plus two more rich pages render from extensions end-to-end in the desktop app.
- [ ] `brainiak doctor` (or `views list` command) reports installed views + versions.
- [ ] Run the health check command successfully.

### S82-009 — CLI as thin dispatch: every subcommand resolves to a module

| Field                | Value                                                      |
| -------------------- | ---------------------------------------------------------- |
| **Ticket ID**        | S82-009                                                    |
| **Title**            | Strip the CLI to dispatch-only; all logic lives in modules |
| **Priority**         | P1                                                         |
| **Type**             | Refactor                                                   |
| **Estimated Effort** | L                                                          |
| **Source Finding**   | Module inventory row 19 — CLI is the last fat host surface |
| **Status**            | ✅ Complete                                                 |

#### Context

`apps/cli` still embeds business logic per subcommand. After S82-002–S82-007
the logic lives in modules, so the CLI becomes dispatch-only: builtin
dispatch table for host-resident commands (run, sessions, plugins, prompts,
doctor, model list) + transparent fallthrough to `brainiak-*` binaries and
plugin tools for everything else. No subcommand may import a migrated crate
directly (enforced by the S82-001 allowlist guard extended to the CLI).

#### Acceptance Criteria

- [ ] CLI links only allowlisted host crates; `cargo tree` gate fails on direct dependency from `brainiak-cli` to any migrated crate.
- [ ] `brainiak --help` output generated from the dispatch table + discovered modules (installed plugins/binaries appear automatically).
- [ ] All existing CLI integration tests pass unchanged from a user perspective (same argv, same JSON output shapes).
- [ ] Run the health check command successfully.

### S82-010 — Cutover: remove native fallbacks, lock the empty shell, release modules

| Field                | Value                                                                |
| -------------------- | -------------------------------------------------------------------- |
| **Ticket ID**        | S82-010                                                              |
| **Title**            | Remove builtin fallbacks, verify empty shell, publish module catalog |
| **Priority**         | P0                                                                   |
| **Type**             | Release                                                              |
| **Estimated Effort** | M                                                                    |
| **Source Finding**   | Sprint goal — "done" means the shell is provably empty               |
| **Status**            | ✅ Complete                                                           |

#### Context

S82-002 keeps native tool registrations as an offline fallback; S82-006 keeps
4 builtin prompt fallbacks. This final ticket removes every fallback except
the documented minimum boot set (defined in S82-001: enough to print `doctor`
and bootstrap module install on a clean machine), verifies the shell is
provably empty, and publishes the installable module catalog so a clean
install (`shell + brainiak install --all`) reproduces full functionality.

#### Acceptance Criteria

- [ ] Native tool fallback removed (or behind `--offline-builtin` only); clean-machine test: shell with empty `~/.brainiak/` prints actionable "no modules installed" guidance, and `install --all` restores 100% of functionality.
- [ ] Host binary size and linkage report recorded in the sprint notes (before/after vs Sprint 81 host) proving shrinkage.
- [ ] Module catalog published (`docs/modules.md`: every module, kind, version, install command, ABI compat).
- [ ] `docs/getting-started.md` rewritten around `shell + modules` install flow; `docs/plugin-abi.md` updated with any ABI lessons from migration.
- [ ] Full health check passes; sprint marked ✅ Complete only with all S82-001–S82-010 green.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-82): full modularization — every service becomes an installable module, shell stays empty"

- S82-001: shell boundary — trust anchor + plugin ABI v1 (docs/plugin-abi.md, allowlist guard)
- S82-002: all 25 ToolRegistry tools as WASM plugins
- S82-003: retrieval + graph + search as modules
- S82-004: sync/backup/sandbox/terminal/indexer as brainiak-* binaries
- S82-005: ast/conversations/telemetry/audit/techstack + utils as WASM plugins
- S82-006: agents/subagents/skills as prompt packs + agent binaries
- S82-007: providers as driver modules
- S82-008: dashboard pages as UI view extensions, bare view-host shell
- S82-009: CLI as thin dispatch
- S82-010: cutover — remove fallbacks, empty-shell proof, module catalog
```

