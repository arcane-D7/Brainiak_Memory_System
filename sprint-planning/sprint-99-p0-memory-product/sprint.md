# Sprint 99 — Standalone Memory Product

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Standalone Memory Product |
| **Sprint Goal** | Ship Memory as an independently installable library, CLI, and local service. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P0 |
| **Sprint Type** | Feature |
| **Primary Owner** | Brainiak memory team |
| **Source** | [Product decomposition plan](../../docs/product-decomposition-plan.md), `crates/brainiak-memory` |
| **Depends On** | S98, S100 |
| **Status** | ✅ Complete |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

`brainiak-memory` is already reusable but has no standalone product surface.
This sprint creates a small memory-only distribution without harness, desktop,
gateway, or full MCP dependencies.

## Execution Summary

- S99-001 stabilized the Memory boundary around public entities, SQLite-owned
	schema, vector indexes, and ANN generations without exposing aggregator types.
- S99-002 added the standalone `brainiak-memory` CLI and authenticated local
	service with init, event/fact/episode, search, list, stats, and export flows.
- S99-003 added schema-version rejection, stable local tokens, ANN generation
	staging/activation/reopen coverage, and a clean temporary-database smoke flow.
- Delivered in `b45498b`; the full health check passed with 1749 Rust tests and
	123 dashboard tests. Benchmark and Tauri gates were skipped because they are
	opt-in.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S99-001 — Memory-only library boundary

| Field | Value |
|---|---|
| **Ticket ID** | S99-001 |
| **Title** | Stabilize public Memory API and isolate storage ownership |
| **Priority** | P0 |
| **Type** | Refactor |
| **Estimated Effort** | L |
| **Source Finding** | Product independence audit |
| **Status** | ✅ Complete |

#### Context

The memory crate currently depends on search, models, SQLite, and ANN helpers,
which are acceptable internal implementation dependencies but must not leak into
the public contract. Define the public API and isolate migrations/index metadata.

#### Acceptance Criteria

- [ ] Public API covers events, episodes, facts, themes, search, embeddings, and stats.
- [ ] Storage schema ownership and migration entry point are explicit.
- [ ] Memory API does not expose harness, API, MCP, dashboard, or gateway types.
- [ ] Public API documentation and serialization fixtures exist.
- [ ] Run the health check command successfully.

### S99-002 — Standalone memory CLI and local server

| Field | Value |
|---|---|
| **Ticket ID** | S99-002 |
| **Title** | Create `brainiak-memory` CLI/service distribution |
| **Priority** | P0 |
| **Type** | Feature |
| **Estimated Effort** | XL |
| **Source Finding** | User product-independence objective |
| **Status** | ✅ Complete |

#### Context

Users must be able to install and use memory without the complete Brainiak
bundle. Provide a focused CLI and optional local REST/MCP adapter with only the
memory product dependencies.

#### Acceptance Criteria

- [ ] `brainiak-memory init`, `add-event`, `add-fact`, `search`, `list`, `stats`, and `export` work without harness/API/dashboard.
- [ ] Local server exposes documented memory endpoints with authentication policy.
- [ ] A memory-only build/test profile excludes harness, desktop, gateway, and full MCP.
- [ ] Clean-machine fixture installs and runs the memory-only product.
- [ ] Run the health check command successfully.

### S99-003 — Memory migration and ANN recovery

| Field | Value |
|---|---|
| **Ticket ID** | S99-003 |
| **Title** | Certify memory migrations, backup/restore, version concurrency, and ANN rebuild |
| **Priority** | P0 |
| **Type** | Reliability + Test |
| **Estimated Effort** | L |
| **Source Finding** | Consultant review: storage and ANN edge cases |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Memory schema migration has backup, lock, forward-compatibility, and recovery behavior.
- [ ] Concurrent old/new readers and writers are tested within the supported window.
- [ ] ANN metadata validates model, checksum, dimension, normalization, metric, and generation.
- [ ] Interrupted ANN rebuild recovers without losing the last valid index.
- [ ] User data remains after uninstall and can be restored independently.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-99): ship and certify standalone memory product"
```
