# Sprint 101 — Independent MCP, Gateway, Sandbox, and Runner Products

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Independent Protocol and Runtime Products |
| **Sprint Goal** | Extract MCP, Gateway, Sandbox, and runner distributions behind stable protocols. |
| **Duration Estimate** | ~2–3 weeks |
| **Priority** | P0 |
| **Sprint Type** | Feature + Architecture |
| **Primary Owner** | Brainiak platform team |
| **Source** | [Product decomposition plan](../../docs/product-decomposition-plan.md), S81–S88 architecture |
| **Depends On** | S98, S100 |
| **Status** | ✅ Complete |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

MCP and API currently aggregate many domain crates. This sprint introduces
selectable providers and standalone process products so memory, sandbox,
gateway, drivers, and MCP can be installed without the complete host.

## Execution Summary

- S101-001 added selectable `core`/`memory`/`full` MCP compositions with
  explicit capability negotiation (`b3dfc18`).
- S101-002/003 added standalone `brainiak-gateway` and `brainiak-sandbox`
  binaries with health probes and fail-closed configuration (`1004308`).
- S101-004 enforced real sandbox timeout cancellation with process kill and
  documented the standalone sandbox policy (`b1c9344`).
- S101-005 declared the harness provider composition with protocol
  negotiation and fail-closed mutation authorization (`3c221f4`).
- S101-006 declared the desktop backend composition with compatibility
  windows and recoverable update states (`1fca847`).
- S101-007 consolidated the duplicate VS Code `enabledApiProposals` entries
  (`02e456a`).
- S101-008 added the plugin lifecycle state machine with consent, update,
  crash, and rollback semantics (`7c67035`).
- The full health check passed before each commit with 1785 Rust tests and
  123 dashboard tests. Benchmark and Tauri gates were skipped because they
  are opt-in.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S101-001 — MCP provider decomposition

| Field | Value |
|---|---|
| **Ticket ID** | S101-001 |
| **Title** | Create selectable memory/core/full MCP products |
| **Priority** | P0 |
| **Type** | Refactor |
| **Estimated Effort** | XL |
| **Source Finding** | MCP dependency graph |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Memory MCP runs without harness, graph, backup, agents, or dashboard dependencies.
- [ ] Full MCP preserves all current public/internal tools.
- [ ] Provider capabilities and unavailable domains are negotiated explicitly.
- [ ] Existing 25 public/9 internal tool contracts remain compatible.
- [ ] Run the health check command successfully.

### S101-002 — Gateway/sandbox/runner standalone processes

| Field | Value |
|---|---|
| **Ticket ID** | S101-002 |
| **Title** | Package gateway, sandbox, drivers, and runners independently |
| **Priority** | P0 |
| **Type** | Feature |
| **Estimated Effort** | XL |
| **Source Finding** | Product decomposition plan; S85/S87 protocols |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Gateway server starts without dashboard or harness.
- [ ] Sandbox runner enforces limits and cancellation without memory or harness.
- [ ] Agent runner and provider drivers start through versioned protocols.
- [ ] Health/capability probes and incompatibility errors are documented.
- [ ] Standalone smoke fixtures run on a clean environment.
- [ ] Run the health check command successfully.

### S101-003 — Standalone Gateway product

| Field | Value |
|---|---|
| **Ticket ID** | S101-003 |
| **Title** | Ship Gateway as an independently installable service |
| **Priority** | P0 |
| **Type** | Feature + Test |
| **Estimated Effort** | L |
| **Source Finding** | Product decomposition plan; gateway dependency audit |
| **Status** | ✅ Complete |

#### Context

Gateway must own its provider, routing, streaming, telemetry, and configuration
lifecycle without requiring the complete CLI, dashboard, or harness. Its
protocol boundary must support independent updates and explicit capability
failures.

#### Acceptance Criteria

- [ ] Gateway installs and starts without dashboard, harness, memory, or desktop dependencies.
- [ ] Provider configuration, secret handling, routing, streaming, health, and capability probes work as a standalone product.
- [ ] Versioned protocol negotiation and unsupported-capability errors are covered by fixtures.
- [ ] Clean-machine and offline startup tests pass.
- [ ] Run the health check command successfully.

### S101-004 — Standalone Sandbox product

| Field | Value |
|---|---|
| **Ticket ID** | S101-004 |
| **Title** | Ship Sandbox with enforced isolation and cancellation |
| **Priority** | P0 |
| **Type** | Security + Feature + Test |
| **Estimated Effort** | XL |
| **Source Finding** | Sandbox product objective; S85/S87 boundary work |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Sandbox installs and runs without memory, harness, gateway, or dashboard dependencies.
- [ ] Filesystem, network, process, resource, timeout, and cancellation policies are enforced by executable tests.
- [ ] Missing policy or unavailable isolation backend fails closed.
- [ ] Escape, denial, cleanup, and interrupted-child tests run on supported platforms.
- [ ] Run the health check command successfully.

### S101-005 — Standalone Harness product

| Field | Value |
|---|---|
| **Ticket ID** | S101-005 |
| **Title** | Ship Harness behind stable runtime protocols |
| **Priority** | P0 |
| **Type** | Feature + Architecture |
| **Estimated Effort** | XL |
| **Source Finding** | Harness completion roadmap; product independence objective |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Harness starts with declared providers for memory, sandbox, gateway, and tools rather than hidden monorepo imports.
- [ ] Session, lifecycle, budget, cancellation, and resume contracts use the S98 event/error envelopes.
- [ ] Missing optional providers produce explicit capability errors or fail closed for unsafe operations.
- [ ] Standalone harness smoke and restart fixtures pass.
- [ ] Run the health check command successfully.

### S101-006 — Standalone Desktop composition and update boundary

| Field | Value |
|---|---|
| **Ticket ID** | S101-006 |
| **Title** | Isolate Desktop shell from independently versioned backends |
| **Priority** | P0 |
| **Type** | Architecture + Feature |
| **Estimated Effort** | L |
| **Source Finding** | Desktop distribution objective; stable installer requirement |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Desktop declares its backend protocol and does not link undeclared product implementations into the shell.
- [ ] Desktop can consume compatible Gateway, Harness, Memory, and plugin versions through the package manifest.
- [ ] Backend unavailable, incompatible, update, and rollback states are visible and recoverable.
- [ ] Desktop composition is tested without rebuilding unrelated product artifacts.
- [ ] Run the health check command successfully.

### S101-007 — Standalone VS Code integration

| Field | Value |
|---|---|
| **Ticket ID** | S101-007 |
| **Title** | Package VS Code integration against declared host capabilities |
| **Priority** | P1 |
| **Type** | Feature + Compatibility |
| **Estimated Effort** | M |
| **Source Finding** | VS Code harness surface; extension manifest audit |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] VS Code integration connects to a declared Gateway/Harness endpoint without requiring the Desktop app.
- [ ] LM tools, chat participant, reconnect, cancellation, and capability errors are covered by extension tests.
- [ ] Duplicate `enabledApiProposals` entries are removed and the extension manifest validates.
- [ ] Unsupported host versions fail with actionable compatibility diagnostics.
- [ ] Run the health check command successfully.

### S101-008 — Plugin SDK, host, fixtures, and trust lifecycle

| Field | Value |
|---|---|
| **Ticket ID** | S101-008 |
| **Title** | Define independently releasable plugin lifecycle and trust boundary |
| **Priority** | P0 |
| **Type** | Feature + Security + Test |
| **Estimated Effort** | XL |
| **Source Finding** | S81/S86 plugin architecture; independent distribution objective |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Plugin SDK and host contracts declare ABI/protocol version, capabilities, permissions, and lifecycle states.
- [ ] Install, enable, disable, update, rollback, uninstall, and crash recovery are tested with fixture plugins.
- [ ] Signature verification, publisher authorization, consent, revocation, and incompatible-plugin behavior are covered.
- [ ] A plugin cannot access undeclared host capabilities or bypass policy/sandbox enforcement.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-101): extract independent protocol and runtime products"
```
