# Sprint 85 — Host Bridges: Storage, Egress Policy, and Provider Driver ABI

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | Host bridges — real storage access, policy egress, driver ABI |
| **Sprint Goal**       | Replace the S83 deny-by-default stubs with real bridges: WASM tools read/write the host SQLite via an injected handle, egress goes through the policy engine, and provider adapters ship as loadable drivers behind the frozen `ModelClient` ABI. |
| **Duration Estimate** | ~4 weeks                                            |
| **Priority**          | P1                                                  |
| **Sprint Type**       | Architecture                                        |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | Sprint 83/84 caveats — storage_query pending, http_fetch deny-by-default, ModelClient linkage |
| **Depends On**        | Sprint 84 (CLI decoupling, dispatch shapes) |
| **Status**            | ✅ Complete                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Sprint 83's host functions enforce the sandbox but return structured
denials: `host_storage_query` says "storage bridge pending" and
`host_http_fetch` denies all egress. That means WASM search/memory/graph
tools can't touch real data yet, and `brainiak_models`/`brainiak_gateway`
still link into the host for provider dispatch. Sprint 85 wires the real
bridges: (1) an injected `StorageHandle` (Arc'd pool, never a path) into
`call_tool` so parameterized queries hit auth.db/index tables; (2) egress
filtered by the workspace policy engine (allowlist per module + per
workspace); (3) provider drivers as external modules loaded through the
driver manifest (S82-007), removing `brainiak_models`/`brainiak_gateway`
from the host. Out of scope: BitNet/local-models GPU work (separate ABI
ticket if demand arises), view-host changes.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S85-001 — StorageHandle: injected SQLite access for WASM tools

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S85-001                   |
| **Title**            | Inject a read-pool handle into call_tool; real storage_query |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | S83 storage_query returns "pending (S84: injected handle)" |
| **Status**            | ✅ Complete                 |

#### Context

Tools like `core-search`, `core-graph`, `core-context`, `util-memory` query
index/episode/task tables. The runtime must never receive a file path
(escape vector); instead the host passes an `Arc<StoragePool>`-like handle
into `call_tool`, and `host_storage_query` executes **parameterized,
read-only SELECTs** against an allowlist of tables/columns derived from the
module manifest (`storage.tables: [...]`).

#### Acceptance Criteria

- [ ] `call_tool` signature extended with an optional `StorageHandle`; `host_storage_query` executes real queries against allowlisted tables only.
- [ ] Table allowlist enforced: a query touching a non-allowlisted table fails closed (test).
- [ ] Write statements (INSERT/UPDATE/DELETE/DDL) rejected at the host fn (read-only contract, test).
- [ ] `core-search`/`util-memory` wasm tools return real episode/file rows on the fixture DB (integration test).
- [ ] Injection test: `"; DROP TABLE episodes; --"` and other payloads fail as parse/table violations, no data mutation.
- [ ] Run the health check command successfully.

### S85-002 — Egress policy: host_http_fetch through the policy engine

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S85-002                   |
| **Title**            | Policy-filtered egress: per-module + per-workspace host allowlist |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | S83 http_fetch denies everything by default |
| **Status**            | ✅ Complete                 |

#### Context

Modules that legitimately need network (future: model drivers via HTTP,
sync remotes) must egress through the policy engine. The request envelope
carries the module id; the policy engine evaluates
`plugin/<module>/net:<host>` against the workspace policy (levels 0–5 +
allowlist). The host fn performs the fetch only after policy approval, with
redirects re-validated.

#### Acceptance Criteria

- [ ] `host_http_fetch` consults the policy engine; allowed hosts configurable per workspace + per module manifest (`net.hosts: []`).
- [ ] Deny-by-default preserved: a module with no net allowance gets the structured denial (existing test still passes).
- [ ] Redirect validation: a redirect to a non-allowlisted host is blocked (test).
- [ ] Audit events recorded per egress decision (module, host, allow/deny).
- [ ] Run the health check command successfully.

### S85-003 — Provider driver ABI: models/gateway out of the host

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S85-003                   |
| **Title**            | ModelClient drivers as external modules; gateway driver plug-in |
| **Priority**         | P1                        |
| **Type**             | Architecture              |
| **Estimated Effort** | XL                        |
| **Source Finding**   | `brainiak_models`/`brainiak_gateway` still linked (provider churn = host rebuild) |
| **Status**            | ✅ Complete                 |

#### Context

Provider adapters churn with every upstream API change — the last big
host-linkage surface. The frozen `ModelClient` trait becomes the driver ABI:
the host loads driver modules from `~/.brainiak/drivers/` (S82-007
manifests), dispatching `chat`, `stream_chat`, `list_models` through a
stable in-process ABI (dylib) or a localhost driver protocol (process) —
decided during the ticket with a documented trade-off. The Anthropic and
OpenAI-compatible drivers ship first; `brainiak-local-models`/`bitnet`
follow as optional driver modules.

#### Acceptance Criteria

- [ ] Driver loading implemented (dylib or process protocol — decision + rationale in `docs/plugin-abi.md` §3.4 update).
- [ ] Anthropic + OpenAI-compatible drivers load from `~/.brainiak/drivers/` with parity tests vs the in-process adapters.
- [ ] `cargo tree -p brainiak-cli` shows no `brainiak_models|brainiak_gateway` (or they are reduced to the ABI surface only).
- [ ] Thinking-matrix routing (S78) works across loaded drivers (test).
- [ ] Run the health check command successfully.

### S85-004 — Streaming through the sandbox: tool events to the harness loop

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S85-004                   |
| **Title**            | WASM tool streaming: progress events from guests into the loop event stream |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Long-running tools (index rebuild, big searches) are black boxes to the UI |
| **Status**            | ✅ Complete                 |

#### Context

The S81 `call_tool` is request→response; long tools give no feedback. Add a
`host_emit_progress(json)` host fn (permission: none — sandbox-safe, one-way)
that guests call for progress; the runtime forwards into the harness event
stream (`brainiak run --json` events) and the dashboard. Timeout budget can
be renewed by the guest's progress heartbeat (bounded: max 5 renewals).

#### Acceptance Criteria

- [ ] `host_emit_progress` available to all modules; events surface in `brainiak run --json` and the harness event stream.
- [ ] Heartbeat-renewal bounded (max renewals enforced, test).
- [ ] One long tool (index rebuild or graph build) demonstrates progress end-to-end.
- [ ] Run the health check command successfully.

### S85-005 — Sandbox hardening review + red-team pass

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S85-005                   |
| **Title**            | Security review: escape attempts on every host fn, before the module marketplace opens |
| **Priority**         | P1                        |
| **Type**             | Security                  |
| **Estimated Effort** | L                         |
| **Source Finding**   | Modules become installable from a registry (S83-007) — the sandbox must hold |
| **Status**            | ✅ Complete                 |

#### Context

Before third-party modules are realistic, the boundary must survive an
adversarial pass: path traversal via symlinks inside the sandbox root,
TOCTOU on fs ops, oversized payloads (memory exhaustion via huge fs_read
replies), SQL length bombs, redirect loops, argv smuggling (NUL bytes,
argument injection), and consent-bypass attempts. Findings become fixes +
regression tests; anything unfixable becomes a documented ABI constraint.

#### Acceptance Criteria

- [ ] Adversarial test suite exists (`tests/sandbox_adversarial.rs`): symlink traversal, TOCTOU, payload bombs, SQL bombs, argv smuggling — all fail closed.
- [ ] Every finding fixed or documented as an ABI constraint in `docs/plugin-abi.md` §5 (security notes).
- [ ] `host_fs_*` size caps enforced (configurable, default 16 MiB per reply).
- [ ] Security audit report appended to `audits/`.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-85): host bridges — real storage access, policy egress, provider driver ABI, tool streaming, sandbox hardening"

- S85-001: StorageHandle injection, read-only allowlisted storage_query
- S85-002: policy-filtered egress with audit
- S85-003: ModelClient driver ABI, models/gateway out of host
- S85-004: tool progress streaming into the harness event stream
- S85-005: sandbox red-team pass + fixes
```

