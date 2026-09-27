# Sprint 97 — Routing Contract and Product Boundary Baseline

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Routing Contract and Product Boundary Baseline |
| **Sprint Goal** | Make route consolidation correct and establish measurable product-boundary contracts before extraction. |
| **Duration Estimate** | ~1 week |
| **Priority** | P0 |
| **Sprint Type** | Fix + Architecture + Test |
| **Primary Owner** | Brainiak core |
| **Source** | [Migration review](../../audits/migration-plan-review-2026-09-25.md), [current state](../../docs/current-state.md) |
| **Depends On** | S96 |
| **Status** | ✅ Complete |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

The current App router declares legacy routes twice, so redirects never execute.
This sprint fixes the P0 regression and creates a route contract test. It also
records direct/transitive dependency baselines for every planned product unit.
Product extraction is out of scope.

## Execution Summary

- S97-001 removed the duplicate legacy route declarations and preserved the
	consolidation redirects (`8008074`).
- S97-002 added executable redirect/uniqueness tests and the direct dependency
	baseline checker (`17780eb`).
- S97-003 added the product independence catalog, ownership map, and S85
	exception register (`17780eb`).
- Full health check passed before each commit; benchmark and Tauri gates were
	skipped because they are opt-in.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S97-001 — Remove duplicate legacy route declarations

| Field | Value |
|---|---|
| **Ticket ID** | S97-001 |
| **Title** | Make consolidation redirects executable |
| **Priority** | P0 |
| **Type** | Fix |
| **Estimated Effort** | S |
| **Source Finding** | Migration review P0 route regression |
| **Status** | ✅ Complete |

#### Context

Nine legacy paths are currently declared once as page routes and again as
`Navigate` redirects. React Router matches the first route, leaving redirects
dead. Remove the duplicate legacy page declarations and preserve successor
routes, dev routes, plugin routes, and the 404 route.

#### Acceptance Criteria

- [ ] `/providers`, `/context-pack`, `/event-memory`, `/knowledge`, `/tech-stack`, `/approval-queue`, `/backup`, `/security`, and `/gateway-metrics` redirect to documented successors.
- [ ] Sidebar exposes only successor surfaces.
- [ ] No route path is declared more than once.
- [ ] Run the health check command successfully.

### S97-002 — Route and dependency contract tests

| Field | Value |
|---|---|
| **Ticket ID** | S97-002 |
| **Title** | Add route invariants and product dependency baseline |
| **Priority** | P0 |
| **Type** | Test |
| **Estimated Effort** | M |
| **Source Finding** | Migration review test coverage gap; product decomposition plan |
| **Status** | ✅ Complete |

#### Context

The route regression existed because no test asserted consolidation. Product
extraction also needs a repeatable dependency baseline before packages move.

#### Acceptance Criteria

- [ ] Test every consolidation redirect with `MemoryRouter` or equivalent.
- [ ] Test unique route paths and valid redirect targets.
- [ ] Add a machine-readable direct dependency snapshot for CLI, API, MCP, memory, harness, sandbox, gateway, and desktop.
- [ ] Document the snapshot as the S97 baseline.
- [ ] Run the health check command successfully.

### S97-003 — Product independence catalog and ownership map

| Field | Value |
|---|---|
| **Ticket ID** | S97-003 |
| **Title** | Catalog product units, owners, allowed dependencies, and independence criteria |
| **Priority** | P0 |
| **Type** | Architecture + Docs |
| **Estimated Effort** | M |
| **Source Finding** | Product decomposition plan; consultant review |
| **Status** | ✅ Complete |

#### Context

The repository has crate boundaries but no authoritative product
boundary catalog. Define library, process, and distribution independence
separately, including owner, data boundary, protocol, allowed dependencies,
and release responsibility.

#### Acceptance Criteria

- [ ] Add a machine-readable product catalog for complete, memory, sandbox, MCP, gateway, harness, desktop, VS Code, and plugins.
- [ ] Record allowed/forbidden dependencies and product owners.
- [ ] Assign an implementation owner, standalone contract, artifact, and release test to drivers and every catalogued subproduct.
- [ ] Define acceptance criteria for library, process, and distribution independence.
- [ ] Publish the required complete-bundle package set for each supported platform and record which variants are optional or unavailable.
- [ ] Define transitive variant closure so a bundle containing an incomplete S75, S89, or S90 variant cannot be labeled complete.
- [ ] Add S85 transitive boundary exceptions with owners and retirement tickets.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "fix(sprint-97): enforce routes and product boundary contracts"

- S97-001: Remove duplicate legacy route declarations (`8008074`)
- S97-002: Add route and dependency contract tests (`17780eb`)
- S97-003: Add product independence catalog and ownership map (`17780eb`)
```
