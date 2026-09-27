# Sprint 100 — CLI Build Profiles and Composition Validation

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | CLI Build Profiles and Composition Validation |
| **Sprint Goal** | Make complete, memory-only, MCP-only, gateway-only, and core compositions first-class. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P0 |
| **Sprint Type** | Architecture + Test |
| **Primary Owner** | Brainiak core |
| **Source** | [Product decomposition plan](../../docs/product-decomposition-plan.md), CLI dependency audit |
| **Depends On** | S98 |
| **Status** | ✅ Complete |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

The current CLI directly compiles almost the entire workspace. This sprint
introduces explicit additive product compositions and proves that each
composition can be built and tested without undeclared optional surfaces.

## Execution Summary

- S100-001 added additive `full`, `core`, `memory`, `mcp`, and `gateway`
	compositions while preserving `full` as the default.
- S100-002 added profile smoke fixtures and a local build matrix; all five
	profiles compiled and passed their availability/unavailability checks.
- S100-003 added independent CI artifact publication plus checksum, SBOM,
	provenance, and test-evidence collection scripts.
- Implementation was delivered in `ed9a014`; the full health check passed with
	1745 Rust tests and 123 dashboard tests. Benchmark and Tauri gates were
	skipped because they are opt-in.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S100-001 — Executable product compositions

| Field | Value |
|---|---|
| **Ticket ID** | S100-001 |
| **Title** | Add explicit full, memory, MCP, gateway, and core product compositions |
| **Priority** | P0 |
| **Type** | Refactor |
| **Estimated Effort** | XL |
| **Source Finding** | Product independence audit; consultant review |
| **Status** | ✅ Complete |

#### Context

The default CLI should install the complete product, while optional product
profiles must avoid compiling undeclared systems. Feature boundaries must be
explicit in code and dependencies.

#### Acceptance Criteria

- [ ] `full` remains the default profile and includes the complete system.
- [ ] Explicit additive product compositions build without undeclared dependencies; no negative `no-harness` feature is used as the boundary.
- [ ] Memory-only, MCP-only, gateway-only, and core compositions have explicit dependency sets.
- [ ] Feature-gated command help explains unavailable commands.
- [ ] No feature cycle exists between product profiles.
- [ ] Run the health check command successfully.

### S100-002 — Build matrix and independence tests

| Field | Value |
|---|---|
| **Ticket ID** | S100-002 |
| **Title** | Certify profile builds and clean execution fixtures |
| **Priority** | P0 |
| **Type** | Test |
| **Estimated Effort** | L |
| **Source Finding** | Product decomposition acceptance criteria |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] CI/local matrix builds full, memory-only, MCP-only, gateway-only, and core compositions.
- [ ] Each profile has a smoke test that proves it starts without undeclared products.
- [ ] Dependency snapshots are compared against S97 baseline.
- [ ] Failure messages identify missing optional packages clearly.
- [ ] Run the health check command successfully.

### S100-003 — Independent pipelines and artifacts

| Field | Value |
|---|---|
| **Ticket ID** | S100-003 |
| **Title** | Add per-product CI, immutable artifacts, SBOM, and provenance |
| **Priority** | P0 |
| **Type** | DevOps + Security |
| **Estimated Effort** | L |
| **Source Finding** | Product decomposition plan; consultant review |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Each product profile builds an immutable artifact independently.
- [ ] CI emits SBOM, provenance, checksums, and test evidence per artifact.
- [ ] Product releases can be promoted without rebuilding unrelated products.
- [ ] A failed optional product build does not block the core/memory artifact.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "refactor(sprint-100): add product compositions and release pipelines"
```
