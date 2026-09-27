# Sprint 104 — Independent Product Certification and Beta v2

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Independent Product Certification and Beta v2 |
| **Sprint Goal** | Certify the complete bundle and every supported standalone product for beta v2 release. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P0 |
| **Sprint Type** | Release + Test + Docs |
| **Primary Owner** | Release engineering + core team |
| **Source** | [Product decomposition plan](../../docs/product-decomposition-plan.md), beta readiness audits |
| **Depends On** | S97–S103; S75/S89/S90 only for the variants they affect |
| **Status** | ⏳ Planned |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

The final sprint proves product independence rather than merely crate
separation. It certifies clean installs, standalone operation, mixed-version
compatibility, upgrades, rollback, uninstall, complete-bundle composition, and
beta v2 documentation.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
pwsh -File scripts/health-check.ps1 -WithUI
```

## Tickets

### S104-001 — Standalone product matrix

| Field | Value |
|---|---|
| **Ticket ID** | S104-001 |
| **Title** | Clean-machine certification for each product |
| **Priority** | P0 |
| **Type** | Test |
| **Estimated Effort** | XL |
| **Source Finding** | Product independence acceptance criteria |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Memory, Sandbox, MCP, Gateway, Harness, Desktop, VS Code, plugins, drivers, and the complete bundle each install and run in a clean fixture.
- [ ] Each product proves it does not require undeclared products.
- [ ] Complete-bundle certification verifies the required package set and transitive variant closure for each supported platform.
- [ ] Offline, missing optional dependency, permission, corrupted-state, conflicting ports/identities, shared-data garbage collection, and per-user/system installation scenarios are tested.
- [ ] Product-owned data and uninstall boundaries are verified.
- [ ] Desktop variants run the UI build/runtime gates in addition to the base health check.
- [ ] Run both health checks successfully.

### S104-002 — Compatibility and release certification

| Field | Value |
|---|---|
| **Ticket ID** | S104-002 |
| **Title** | Mixed versions, protocol windows, migrations, and rollback |
| **Priority** | P0 |
| **Type** | Release |
| **Estimated Effort** | XL |
| **Source Finding** | Package manifest and compatibility contracts |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Supported product version combinations are machine-readable and tested.
- [ ] Protocol negotiation accepts supported versions and rejects incompatible versions clearly.
- [ ] Storage and ANN migrations are tested across upgrade and rollback paths.
- [ ] Package signatures, hashes, SBOM, provenance, and release artifacts are verified.
- [ ] Bootstrap compatibility, freshness, key rotation, rollback retention, and offline expiry are verified.
- [ ] No indirect package regression is found in the complete bundle.
- [ ] Run both health checks successfully.

### S104-003 — Beta v2 release report and documentation

| Field | Value |
|---|---|
| **Ticket ID** | S104-003 |
| **Title** | Publish beta v2 product matrix, limitations, and operations docs |
| **Priority** | P1 |
| **Type** | Docs |
| **Estimated Effort** | L |
| **Source Finding** | Documentation cleanup and beta readiness audits |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] `docs/current-state.md`, `docs/technical-decisions.md`, package docs, and release notes agree.
- [ ] Standalone and complete-install guides exist.
- [ ] Compatibility matrix and rollback runbook are published.
- [ ] Remaining limitations and external blockers are explicit.
- [ ] Beta v2 readiness report records test environments and evidence.
- [ ] Run both health checks successfully.

### S104-004 — Independent release rehearsal

| Field | Value |
|---|---|
| **Ticket ID** | S104-004 |
| **Title** | Update and revert one product without republishing unrelated products |
| **Priority** | P0 |
| **Type** | Release + Test |
| **Estimated Effort** | L |
| **Source Finding** | User requirement for independently versioned products; consultant review |
| **Status** | ⏳ Planned |

#### Context

Independent products must have release lifecycles that do not force unrelated
artifacts to be rebuilt or republished. Rehearse a mixed-version installation,
one-product update, one-product revert, and complete-bundle consumption of the
resulting package set.

#### Acceptance Criteria

- [ ] Update one standalone product while supported consumers remain on their existing versions.
- [ ] Revert that product without republishing or changing unrelated product artifacts.
- [ ] Verify manifest, protocol, ABI, storage, and ANN compatibility throughout the rehearsal.
- [ ] Verify the stable installer remains unchanged while package versions advance.
- [ ] Rehearse the same bootstrap artifact across successive bundle releases and verify unchanged products retain byte-identical artifacts and digests.
- [ ] Record signed artifacts, evidence, and recovery results in the release report.
- [ ] Run both health checks successfully.

## Sprint Commit

```bash
git add -A
git commit -m "release(sprint-104): certify independent products and release rehearsal"
```
