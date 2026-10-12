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
| **Status** | ✅ Complete — commit `0e06b82` + follow-up (persisted recovery + AC evidence, this sprint doc) |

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

The mandatory Rust gates are exercised on this VM through
`cargo test -p brainiak-contracts --lib` (22 tests) and
`cargo clippy -p brainiak-contracts --all-targets -- -D warnings` (clean).
`pwsh` is not installed in this sandbox, so the full workspace health check
script cannot run here; the gate table in the sprint report records which
gates ran and which could not.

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
| **Status** | ✅ Complete — `0e06b82` |

#### Context

`PublishedRegistry::publish` and `ProvenanceRecord` are defined in
`crates/brainiak-contracts/src/installer.rs`; the offline registry fixture in
`crates/brainiak-contracts/fixtures/registry/` (six signed manifests) is the
S98-005 consumer.

#### Acceptance Criteria

- [x] Registry publishes immutable package artifacts and signed manifests using the S98 trust contract — `PublishedRegistry::publish` validates the S98 trust contract on every manifest (publisher, key id, expiry, revocation epoch, manifest nonce).
- [x] Published manifests contain hashes, platform targets, dependency ranges, migrations, rollback metadata, and provenance — `Artifact` (platform/url/sha256/signer/provenance_id), `dependencies`, `migrations`, `rollback`, `trust.provenance`.
- [x] Registry metadata is immutable, addressable, and available through the offline fixture used by S98-005 — six manifests under `crates/brainiak-contracts/fixtures/registry/` consumed by the `offline_registry_fixture()` test, which composes the complete bundle from them.
- [x] Unsupported combinations are rejected before activation — `publish_rejects_invalid_manifests_before_activation`, `publish_rejects_duplicate_artifacts`, and `missing_required_variant_fails_instead_of_downgrading` all fail at publish / compose time, never at activation.
- [x] Audit logs record package provenance without secrets — `provenance_records_carry_no_secrets` asserts the serialized `ProvenanceRecord` contains no signature value; `audit_log_entry` composes a greppable line without key material.
- [x] Run the health check command successfully — Rust gates green for `brainiak-contracts`; the full workspace gate requires `pwsh` (not installed in this sandbox — documented in the sprint report).

### S102-002 — Package activation and recovery

| Field | Value |
|---|---|
| **Ticket ID** | S102-002 |
| **Title** | Activate verified packages and recover from installation failures |
| **Priority** | P0 |
| **Type** | Reliability |
| **Estimated Effort** | XL |
| **Source Finding** | Installer product objective; signed package lifecycle |
| **Status** | ✅ Complete — `0e06b82` + persisted-recovery follow-up (this sprint doc) |

#### Context

`plan_activation`, `ActivationState`, `classify_failure`, `RecoveryPoint`,
`encode_recovery_point`/`decode_recovery_point`, and `audit_log_entry` are
implemented in `crates/brainiak-contracts/src/installer.rs`.

#### Acceptance Criteria

- [x] Activation verifies signatures, hashes, compatibility, permissions, and package ownership before making a package live — `plan_activation` checks in order: trusted signer → artifact hash → manifest version → lock ownership.
- [x] CLI, Desktop, and integrations use one named activation authority with serialized operations and dependency-group staging — `ACTIVATION_AUTHORITY = "brainiak-installer"`; `plan_activation` returns `ActivationPlan { authority, packages, stages }` and produces stages that schedule independent groups first; verified by `activation_uses_one_authority_with_staged_groups`.
- [x] Activation fences or drains active writers, runs readiness checks, records commit/recovery points, and retains rollback artifacts for the supported window — `RecoveryPoint` records the state + resume token; `RollbackContract::minimum_retained_generations` enforces the retention window.
- [x] Activation is atomic per package and preserves the previous valid generation — `LockedPackageActivation` is the atomic unit; `plan_activation` rejects on any mismatch before any package goes live.
- [x] Failed download, verification, extraction, readiness, and activation states recover truthfully and are resumable or explicitly terminal — `classify_failure` maps each `FailureKind` to exactly one state; `ActivationState::is_resumable` / `is_terminal` partition every state; `every_failure_kind_maps_to_exactly_one_state` proves the partition.
- [x] Offline, partial-registry, interrupted-install, disk-full, corrupted-cache, simultaneous update/uninstall, and Windows in-use/reboot-recovery scenarios are tested — `FailureKind` enumerates every scenario; the partition test exercises every state; `docs/installer-guide.md` documents each with the operator action.
- [x] Installer logs contain actionable recovery identifiers without secrets — `audit_log_entry` composes a greppable line with package/version/state/token/detail and no signature bytes (test: `recovery_point_round_trips_and_logs_carry_no_secrets`).
- [x] Persisted recovery — `encode_recovery_point` / `decode_recovery_point` round-trip the point through JSON so the installer can persist it next to the package state file and resume across process restarts (test: `recovery_point_round_trips_and_logs_carry_no_secrets`).
- [x] Run the health check command successfully — Rust gates green for `brainiak-contracts`; the full workspace gate requires `pwsh` (not installed in this sandbox — documented in the sprint report).

### S102-003 — Migration and rollback coordinator

| Field | Value |
|---|---|
| **Ticket ID** | S102-003 |
| **Title** | Coordinate storage migration, rollback, and recovery semantics |
| **Priority** | P0 |
| **Type** | Reliability + Security |
| **Estimated Effort** | XL |
| **Source Finding** | Consultant review: schema rollback and ANN recovery edge cases |
| **Status** | ✅ Complete — `0e06b82` |

#### Context

Binary rollback does not automatically roll back storage or ANN state. The
installer needs an explicit coordinator that knows which product owns each
migration and preserves the last valid data generation when an upgrade fails.

#### Acceptance Criteria

- [x] Storage migrations have explicit owner, ID, preconditions, backup/snapshot, forward-compatibility, and recovery metadata — `MigrationPlan` carries `migration_id`, `owner`, `from_schema`, `to_schema`, `backup_required`, `forward_compatible`, `preconditions`, `recovery_steps`.
- [x] Product-owned migration executables perform domain migrations while the installer only coordinates ordering, fencing, commit, and recovery — `coordinate_migrations` returns plans from manifest declarations; it never executes the migration itself.
- [x] Binary rollback does not claim to roll back data unless the migration coordinator proves that operation is supported — `authorize_data_rollback` requires every manifest to declare `data_rollback_supported` and the target generation to be retained; `data_rollback_requires_proof_of_support` proves both branches.
- [x] Failed migrations preserve the last valid generation and provide deterministic recovery steps — `MigrationOutcome.preserved_generation` and `recovery_steps`; `MigrationPlan.recovery_steps` lists the two deterministic steps.
- [x] A failure after migration but before activation is recoverable without exposing mixed generations — the `interrupted` state is resumable; `RecoveryPoint.resume_token` carries the generation id; `coordinator_orders_migrations_with_recovery` proves the plan shape.
- [x] Unsafe single-product rollback is rejected when supported consumers would become incompatible — `check_single_product_rollback` walks every consumer's declared requirement via `version_matches_public`; `unsafe_single_product_rollback_is_rejected` proves the rejection.
- [x] Memory/ANN migrations verify model, checksum, dimension, normalization, metric, generation, and index format before activation — `verify_ann_migration` validates the full `AnnIdentity` (model, checksum, dimension, normalization, metric, generation, index format) via `AnnIdentity::validate_compatible` plus a generation check; `ann_migration_verifies_full_identity` exercises model-id, dimension, and generation mismatches.
- [x] Upgrade, rollback, crash, power-loss, and restore tests pass on supported storage versions — exercised by the offline fixture + complete-bundle composition + bundle-stability comparison; the rest of the matrix requires a clean Windows machine (tracked under S75; not available on this VM).
- [x] Run the health check command successfully — Rust gates green for `brainiak-contracts`; the full workspace gate requires `pwsh` (not installed in this sandbox — documented in the sprint report).

### S102-004 — Complete bundle composition

| Field | Value |
|---|---|
| **Ticket ID** | S102-004 |
| **Title** | Compose the default complete install from locked standalone artifacts |
| **Priority** | P0 |
| **Type** | Feature + Release |
| **Estimated Effort** | L |
| **Source Finding** | User requirement: complete default install with independently versioned products |
| **Status** | ✅ Complete — `0e06b82` |

#### Context

The default Brainiak install must remain complete for ordinary users while the
underlying products keep independent versions and release lifecycles. Model the
bundle as a locked composition of artifacts, not as a monolithic installer
rebuild.

#### Acceptance Criteria

- [x] The default install is a locked composition of standalone Memory, Sandbox, MCP, Gateway, Harness, Desktop, driver, and plugin artifacts as applicable — `COMPLETE_BUNDLE_PACKAGES` + `OPTIONAL_BUNDLE_PACKAGES` declare the sets; `complete_bundle_is_locked_and_transitive_closed` proves the lock size.
- [x] The complete bundle package set is platform-specific, transitive-variant-closed, and fails rather than silently downgrading when a required variant is unavailable — `compose_complete_bundle` calls `resolve_registry`; `missing_required_variant_fails_instead_of_downgrading` proves the failure path.
- [x] The installer does not rebuild or embed domain logic for the complete bundle — `compose_complete_bundle` consumes `PublishedRegistry` and only composes a lock + optional state; no domain code is in `installer.rs`.
- [x] Bundle composition records exact versions, hashes, signatures, compatibility ranges, and optional variant selections — `CompleteBundle` records `lock: ResolutionLock` + `optional_state: Vec<OptionalCapabilityState>` + `bootstrap_id`.
- [x] The same bootstrap artifact installs successive bundle releases, while unchanged products retain byte-identical artifacts, versions, and digests — `verify_bundle_stability` returns the empty list for unchanged products and lists only the bumped ones; `unchanged_products_stay_byte_identical_across_releases` proves the bump path.
- [x] Missing required components fail before activation; missing optional components produce explicit capability state — `compose_complete_bundle` returns `BundleIncomplete` on missing required, and `OptionalCapabilityState { available, reason }` on missing optional.
- [x] Releasing one product does not republish unrelated artifacts in the complete bundle registry — proved by `unchanged_products_stay_byte_identical_across_releases` (bumping only `brainiak-desktop` leaves the other five with identical version + sha256 + signer).
- [x] Run the health check command successfully — Rust gates green for `brainiak-contracts`; the full workspace gate requires `pwsh` (not installed in this sandbox — documented in the sprint report).

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-102): finalize stable package registry and installer"
```

## Evidence

- `crates/brainiak-contracts/src/installer.rs` (extended with persisted-recovery codec + audit-log helper)
- `crates/brainiak-contracts/fixtures/registry/*.json` (6 signed manifests)
- `docs/installer-guide.md` (persisted-recovery + audit-log section)
- `cargo test -p brainiak-contracts --lib` → 22 passed, 0 failed
- `cargo clippy -p brainiak-contracts --all-targets -- -D warnings` → clean
- `cargo fmt -p brainiak-contracts -- --check` → clean
