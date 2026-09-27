# Sprint 102 — Stable Installer and Signed Package Registry

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Stable Installer and Signed Package Registry |
| **Sprint Goal** | Turn the installer into a stable bootstrapper driven by a signed package manifest. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P0 |
| **Sprint Type** | Feature + Security |
| **Primary Owner** | Release engineering |
| **Source** | [Product decomposition plan](../../docs/product-decomposition-plan.md), S86 package distribution |
| **Depends On** | S98, S99, S100, S101 |
| **Status** | ⏳ Planned |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

The installer must remain stable while products evolve independently. This
sprint adds signed registry lifecycle, package activation, migrations, upgrade,
rollback, and dependency conflict handling without embedding domain logic in the
installer. The deterministic resolver foundation is defined in S98-005; this
sprint consumes and operationalizes that contract.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S102-001 — Signed package registry and manifest publication

| Field | Value |
|---|---|
| **Ticket ID** | S102-001 |
| **Title** | Publish immutable artifacts and signed product manifests |
| **Priority** | P0 |
| **Type** | Feature + Security |
| **Estimated Effort** | XL |
| **Source Finding** | Product decomposition compatibility model |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Registry publishes immutable package artifacts and signed manifests using the S98 trust contract.
- [ ] Published manifests contain hashes, platform targets, dependency ranges, migrations, rollback metadata, and provenance.
- [ ] Registry metadata is immutable, addressable, and available through the offline fixture used by S98-005.
- [ ] Unsupported combinations are rejected before activation.
- [ ] Audit logs record package provenance without secrets.
- [ ] Run the health check command successfully.

### S102-002 — Package activation and recovery

| Field | Value |
|---|---|
| **Ticket ID** | S102-002 |
| **Title** | Activate verified packages and recover from installation failures |
| **Priority** | P0 |
| **Type** | Reliability |
| **Estimated Effort** | XL |
| **Source Finding** | Installer product objective; signed package lifecycle |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Activation verifies signatures, hashes, compatibility, permissions, and package ownership before making a package live.
- [ ] CLI, Desktop, and integrations use one named activation authority with serialized operations and dependency-group staging.
- [ ] Activation fences or drains active writers, runs readiness checks, records commit/recovery points, and retains rollback artifacts for the supported window.
- [ ] Activation is atomic per package and preserves the previous valid generation.
- [ ] Failed download, verification, extraction, readiness, and activation states recover truthfully and are resumable or explicitly terminal.
- [ ] Offline, partial-registry, interrupted-install, disk-full, corrupted-cache, simultaneous update/uninstall, and Windows in-use/reboot-recovery scenarios are tested.
- [ ] Installer logs contain actionable recovery identifiers without secrets.
- [ ] Run the health check command successfully.

### S102-003 — Migration and rollback coordinator

| Field | Value |
|---|---|
| **Ticket ID** | S102-003 |
| **Title** | Coordinate storage migration, rollback, and recovery semantics |
| **Priority** | P0 |
| **Type** | Reliability + Security |
| **Estimated Effort** | XL |
| **Source Finding** | Consultant review: schema rollback and ANN recovery edge cases |
| **Status** | ⏳ Planned |

#### Context

Binary rollback does not automatically roll back storage or ANN state. The
installer needs an explicit coordinator that knows which product owns each
migration and preserves the last valid data generation when an upgrade fails.

#### Acceptance Criteria

- [ ] Storage migrations have explicit owner, ID, preconditions, backup/snapshot, forward-compatibility, and recovery metadata.
- [ ] Product-owned migration executables perform domain migrations while the installer only coordinates ordering, fencing, commit, and recovery.
- [ ] Binary rollback does not claim to roll back data unless the migration coordinator proves that operation is supported.
- [ ] Failed migrations preserve the last valid generation and provide deterministic recovery steps.
- [ ] A failure after migration but before activation is recoverable without exposing mixed generations.
- [ ] Unsafe single-product rollback is rejected when supported consumers would become incompatible.
- [ ] Memory/ANN migrations verify model, checksum, dimension, normalization, metric, generation, and index format before activation.
- [ ] Upgrade, rollback, crash, power-loss, and restore tests pass on supported storage versions.
- [ ] Run the health check command successfully.

### S102-004 — Complete bundle composition

| Field | Value |
|---|---|
| **Ticket ID** | S102-004 |
| **Title** | Compose the default complete install from locked standalone artifacts |
| **Priority** | P0 |
| **Type** | Feature + Release |
| **Estimated Effort** | L |
| **Source Finding** | User requirement: complete default install with independently versioned products |
| **Status** | ⏳ Planned |

#### Context

The default Brainiak install must remain complete for ordinary users while the
underlying products keep independent versions and release lifecycles. Model the
bundle as a locked composition of artifacts, not as a monolithic installer
rebuild.

#### Acceptance Criteria

- [ ] The default install is a locked composition of standalone Memory, Sandbox, MCP, Gateway, Harness, Desktop, driver, and plugin artifacts as applicable.
- [ ] The complete bundle package set is platform-specific, transitive-variant-closed, and fails rather than silently downgrading when a required variant is unavailable.
- [ ] The installer does not rebuild or embed domain logic for the complete bundle.
- [ ] Bundle composition records exact versions, hashes, signatures, compatibility ranges, and optional variant selections.
- [ ] The same bootstrap artifact installs successive bundle releases, while unchanged products retain byte-identical artifacts, versions, and digests.
- [ ] Missing required components fail before activation; missing optional components produce explicit capability state.
- [ ] Releasing one product does not republish unrelated artifacts in the complete bundle registry.
- [ ] Run the health check command successfully.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-102): operationalize stable package registry and installer"
```
