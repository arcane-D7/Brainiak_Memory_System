# Sprint 83 — WASM Tool Port: Every Module Executes in the Sandbox, Shell Goes Truly Fixed-Hash

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | WASM tool port — native `ExecutionMode::Native` → `ExecutionMode::Wasm` |
| **Sprint Goal**       | Port every native-execution module (24 tools across 6 tool modules, 7 domain tools, 18 utility/agent tools) to real WASM plugins on the extism PDK, flip their manifests to `execution: wasm`, and enforce the host boundary guard as a failing health-check gate — making the shell truly fixed-hash. |
| **Duration Estimate** | ~5 weeks                                            |
| **Priority**          | P0                                                  |
| **Sprint Type**       | Architecture                                        |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | Sprint 82 cutover caveat — modules shipped as `ExecutionMode::Native`; boundary guard reported expected violations |
| **Depends On**        | Sprint 82 (module manifests, tool_modules/domain_modules/utility_modules packaging, boundary guard) |
| **Status**            | ✅ Complete                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Sprint 82 delivered the module packaging (manifests, consent, policy gates,
`brainiak modules install`) but every module still runs as native code linked
into the host — so the shell hash still changes on every tool fix. Sprint 83
closes that gap with the **brainiak-pdk**: a Rust SDK that compiles tool
modules to `wasm32-wasip1` against the extism PDK, exposing each tool as a
`tool_<name>` entry function per the S81 runtime contract. Each of the 21
native modules migrates behind the unchanged `ToolModule` manifest, the
`ExecutionMode::Native` path is deleted at cutover, and
`scripts/check-host-boundary.ps1` becomes a failing BOUNDARY health-check
gate proving no migrated crate links into host binaries anymore. Out of
scope: UI view porting (views are declarative/webview by design, no WASM
involved), provider driver execution (drivers keep the `ModelClient` trait
linkage — separate ABI work), and the 5 service binaries (already
process-isolated).

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Migration inventory (native → wasm)

| Module | Tools | Est. complexity | Ticket |
| ------ | ----- | --------------- | ------ |
| `core-files` | 5 | M (fs host fns) | S83-002 |
| `core-search` | 4 | L (index access via storage-query host fn) | S83-002 |
| `core-index` | 3 | L (AST workloads in WASM) | S83-003 |
| `core-graph` | 3 | M | S83-003 |
| `core-context` | 3 | M | S83-003 |
| `core-system` | 3 | M (exec host fn, strictest policy) | S83-004 |
| `domain-retrieval/graph/search` | 7 | XL (heaviest logic) | S83-005 |
| `util-ast`, `util-memory`, `util-git`, `util-techstack` | 7 | M | S83-006 |
| `util-conversations`, `util-audit`, `util-mcp`, `util-tool-schema`, `util-app-service`, `agent-*` | 11 | M | S83-006 |

## Tickets

### S83-001 — brainiak-pdk: the Rust SDK for tool modules

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-001                   |
| **Title**            | Create brainiak-pdk crate: guest-side SDK on extism PDK |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | Without a guest SDK, every module hand-rolls PDK plumbing |
| **Status**            | ✅ Complete                 |

#### Context

The S81 runtime expects each plugin to expose `tool_<name>(args_json) ->
output_json` and call `host_fs_read`/`host_fs_write`/`host_http_fetch`/
`host_exec`/`host_storage_query` via extism host functions. Modules need a
typed SDK that hides this: `#[tool]` macro or explicit registration, typed
`ToolContext` with permission-scoped host calls, JSON (de)serialization of
`ToolRequest.args`/output, and error mapping to the `ToolResponse` shape.

#### Acceptance Criteria

- [ ] `crates/brainiak-pdk` exists: `define_tool!`/`#[tool]` entry, `ToolContext` (workspace, project, db handle via `host_storage_query`), permission-scoped fs/net/exec helpers that panic-at-compile-time on undeclared permission use.
- [ ] pdk compiles to `wasm32-wasip1` (CI build job or documented target check); host-side `WasmRuntime` loads a pdk-built hello-world plugin and executes a round-trip test.
- [ ] Template project `crates/brainiak-pdk/examples/echo` builds to `.wasm` and passes the S81 `WasmToolAdapter` conformance tests.
- [ ] Docs: `docs/plugin-abi.md` §3.1 updated with pdk usage.
- [ ] Run the health check command successfully.

### S83-002 — Port core-files and core-search to WASM

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-002                   |
| **Title**            | core-files (5 tools) + core-search (4 tools) as wasm modules |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | XL                        |
| **Source Finding**   | Migration inventory rows 1–2 — highest-churn tools first |
| **Status**            | ✅ Complete                 |

#### Context

File ops and search are the most frequently changed tools (the whole reason
for the modularization). Their logic moves into pdk guest crates that call
`host_fs_read/write` (files) and `host_storage_query` (index lookup) — the
host keeps zero tool logic. Parity: every wasm tool must produce
byte-identical `ToolResponse` output for the native conformance test suite
before the native path is disabled for it.

#### Acceptance Criteria

- [ ] `core-files` and `core-search` guest crates build `.wasm` artifacts + manifests with `execution: wasm` and minimal permissions (files: fs_read+fs_write; search: fs_read + storage).
- [ ] Parity tests: for each of the 9 tools, wasm output == recorded native output on the fixture workspace.
- [ ] Policy/consent gates verified for wasm execution path (`plugin/<module>/<tool>`).
- [ ] `brainiak plugins list` shows both modules as wasm.
- [ ] Run the health check command successfully.

### S83-003 — Port core-index, core-graph, core-context to WASM

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-003                   |
| **Title**            | core-index (3) + core-graph (3) + core-context (3) as wasm modules |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | XL                        |
| **Source Finding**   | Migration inventory rows 3–5 |
| **Status**            | ✅ Complete                 |

#### Context

Index/AST workloads are compute-heavy — the 30s timeout and 64 MiB memory
cap from `WasmRuntime::with_limits` must be validated against the largest
fixture file, with limits configurable per module in the manifest if needed.
Graph and context tools use `host_storage_query` for SQLite reads/writes via
the host (the guest never opens the DB directly).

#### Acceptance Criteria

- [ ] 9 tools ported as wasm with parity tests against native outputs.
- [ ] Timeout/memory behavior documented: benchmark on the largest fixture; per-module limits wired through `WasmRuntime::with_limits` if defaults are insufficient.
- [ ] `host_storage_query` proven injection-safe (parameterized only) by a test.
- [ ] Run the health check command successfully.

### S83-004 — Port core-system to WASM with strict exec policy

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-004                   |
| **Title**            | core-system (3 tools) as wasm; exec host fn hardened |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | Migration inventory row 6 — `run_terminal_command` is the highest-risk tool |
| **Status**            | ✅ Complete                 |

#### Context

`run_terminal_command` grants subprocess execution — the most dangerous host
function. The wasm boundary adds a second enforcement layer: the exec host
fn must validate the requested argv against the workspace policy allowlist
(policy engine, levels 0–5) *inside the host function*, so even a malicious/
compromised wasm module cannot escape the allowlist. `git_status` and
`backup_workspace` follow the same exec/storage pattern.

#### Acceptance Criteria

- [ ] 3 tools ported as wasm with parity tests.
- [ ] Exec host fn enforces the policy allowlist host-side; test: wasm module requesting a denied command is rejected regardless of module behavior.
- [ ] Audit events recorded for every exec call with module name attribution.
- [ ] Run the health check command successfully.

### S83-005 — Port domain modules to WASM

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-005                   |
| **Title**            | domain-retrieval/graph/search (7 tools) as wasm modules |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | XL                        |
| **Source Finding**   | Migration inventory row 7 — heaviest logic, biggest hash win |
| **Status**            | ✅ Complete                 |

#### Context

Retrieval ranking, graph algorithms, and hybrid search are the bulkiest
logic in the host. Porting them removes the majority of host binary mass and
lets ranking tweaks ship as module updates. These tools may need raised
memory limits (documented per module). Embedding models remain host-side
drivers — the wasm tools receive precomputed vectors via `host_storage_query`.

#### Acceptance Criteria

- [ ] 7 tools ported as wasm with parity tests; ranking determinism verified (same inputs → same outputs across runs).
- [ ] Per-module memory limits recorded in manifests; load test on the largest fixture passes under 30s.
- [ ] Prompt packs (S82-003) still resolve after port.
- [ ] Run the health check command successfully.

### S83-006 — Port utility and agent modules to WASM

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-006                   |
| **Title**            | All util-* and agent-* module tools as wasm |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | XL                        |
| **Source Finding**   | Migration inventory rows 8–9 |
| **Status**            | ✅ Complete                 |

#### Context

The remaining 18 tools (ast, memory, git, techstack, conversations, audit,
mcp, tool-schema, app-service, agent setup/create/run) follow the established
porting pattern. `util-telemetry` keeps its double-consent gate and only
needs the wasm boundary for `telemetry.status` (no data ever leaves without
consent). Agent runners stay as `brainiak-agent-*` binaries (process model),
but their setup/create/run *tools* move into `agent-subagents` wasm module.

#### Acceptance Criteria

- [ ] All remaining native-execution tools ported as wasm with parity tests.
- [ ] No module manifest retains `execution: native` (verified by a gate test).
- [ ] `util-telemetry` consent tests still pass with the wasm path.
- [ ] Run the health check command successfully.

### S83-007 — Distribution: module registry + signed artifact install

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-007                   |
| **Title**            | Publish wasm modules as signed artifacts; `brainiak modules install --registry` |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | wasm artifacts must be shippable without the host rebuild |
| **Status**            | ✅ Complete                 |

#### Context

Locally-built modules work, but the release story needs: versioned module
artifacts (GitHub Releases), sha256 pinned in manifests (S81 integrity
gate), optional signing (minisign/sigstore), and `brainiak modules install
--registry <url>` fetching + verifying + installing into
`~/.brainiak/{plugins,views,drivers,prompts,skills}`. Telemetry module and
any net-capable module get an extra install-time consent screen.

#### Acceptance Criteria

- [ ] CI builds all wasm module artifacts on tag push (GitHub Actions), attaches `.wasm` + `manifest.json` + sha256 to the release.
- [ ] `brainiak modules install --registry <url>` installs a module after sha256 verification; tampered artifact fails install (test).
- [ ] Offline path unchanged: `brainiak modules install` still packages builtins.
- [ ] Run the health check command successfully.

### S83-008 — Cutover: delete native execution path, enforce boundary gate

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S83-008                   |
| **Title**            | Remove ExecutionMode::Native, wire BOUNDARY as failing health-check gate, empty-shell proof |
| **Priority**         | P0                        |
| **Type**             | Release                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | Sprint goal — shell becomes provably fixed-hash |
| **Status**            | ✅ Complete                 |

#### Context

With every tool wasm, the native dispatch path, the `provides_from` linkage
surface, and the migrated crate dependencies in host binaries are deleted.
The boundary guard — which currently reports expected violations — becomes
the BOUNDARY health-check gate and must pass. Clean-machine proof: shell
with empty `~/.brainiak/` + `modules install --registry` restores full
functionality with zero host rebuild.

#### Acceptance Criteria

- [ ] `ExecutionMode::Native` removed from code and manifests; loader rejects native-mode manifests with a clear migration error.
- [ ] `scripts/check-host-boundary.ps1` wired as BOUNDARY gate in `scripts/health-check.ps1` and passes (zero violations).
- [ ] Clean-machine test documented: host hash unchanged before/after module install; before/after binary size recorded in sprint notes.
- [ ] `docs/modules.md` updated: all modules wasm, install flow via registry.
- [ ] Full health check passes; sprint marked ✅ Complete only with all S83-001–S83-008 green.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-83): wasm tool port — every module executes in the sandbox, shell goes fixed-hash"

- S83-001: brainiak-pdk guest SDK (wasm32-wasip1, typed host fns)
- S83-002: core-files + core-search as wasm
- S83-003: core-index + core-graph + core-context as wasm
- S83-004: core-system as wasm with hardened exec policy
- S83-005: domain modules as wasm
- S83-006: utility + agent modules as wasm
- S83-007: module registry — signed artifacts + install --registry
- S83-008: cutover — native path deleted, BOUNDARY gate enforced
```

