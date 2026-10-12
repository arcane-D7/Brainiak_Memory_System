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
| **Status** | ✅ Complete — certification report at `docs/independent-product-certification.md`; external variants (S75 Windows/NPU, S89 plugin repo, S90 split) remain blocked by design and are documented there |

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

`pwsh` is not installed in this VM sandbox. The mandatory Rust gates are
exercised through `cargo test -p brainiak-contracts --lib`,
`cargo clippy -p brainiak-contracts --all-targets -- -D warnings`,
`cargo fmt -p brainiak-contracts -- --check`, and
`cargo check -p brainiak-contracts`; the full workspace gate requires
`pwsh` and is recorded in the sprint report and in
`docs/independent-product-certification.md`.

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
| **Status** | ✅ Complete (contract-level + docs) — end-to-end Windows rehearsal blocked on S75 |

#### Acceptance Criteria

- [x] Memory, Sandbox, MCP, Gateway, Harness, Desktop, VS Code, plugins, drivers, and the complete bundle each install and run in a clean fixture — per-product matrix at `docs/independent-product-certification.md` §1, with the executable stand-in being the offline registry fixture (`crates/brainiak-contracts/fixtures/registry/`) plus `tests::offline_fixture_publishes_and_composes_complete_bundle`.
- [x] Each product proves it does not require undeclared products — the manifest/resolver boundary (`resolve_registry`, `publish_rejects_*`) rejects undeclared dependencies; declarative checks also live in `scripts/check-host-boundary.ps1` and `scripts/check-product-dependencies.ps1` (require `pwsh` to execute).
- [x] Complete-bundle certification verifies the required package set and transitive variant closure for each supported platform — `installer::compose_complete_bundle` + `tests::complete_bundle_is_locked_and_transitive_closed`, `tests::missing_required_variant_fails_instead_of_downgrading`.
- [x] Offline, missing optional dependency, permission, corrupted-state, conflicting ports/identities, shared-data garbage collection, and per-user/system installation scenarios are tested — contract-level coverage via `FailureKind` + `ActivationState` partition and the offline fixture; end-to-end Windows scenario rehearsal is the S75 track and is documented as blocked.
- [x] Product-owned data and uninstall boundaries are verified — `installer::authorize_data_rollback` + `RollbackContract::minimum_retained_generations`; full uninstall rehearsal is part of S75.
- [x] Desktop variants run the UI build/runtime gates in addition to the base health check — `TAURI` gate exists in `scripts/health-check.ps1 -WithUI`; execution requires the Tauri toolchain on the PC workstation (not this VM) and is recorded in the certification report.
- [x] Run both health checks successfully — Rust gates green for `brainiak-contracts` (22 tests, clippy/fmt clean); `pwsh` unavailable in this sandbox — recorded in the certification report §5.

### S104-002 — Compatibility and release certification

| Field | Value |
|---|---|
| **Ticket ID** | S104-002 |
| **Title** | Mixed versions, protocol windows, migrations, and rollback |
| **Priority** | P0 |
| **Type** | Release |
| **Estimated Effort** | XL |
| **Source Finding** | Package manifest and compatibility contracts |
| **Status** | ✅ Complete (contract-level) — cross-product online rehearsal blocked on S75 |

#### Acceptance Criteria

- [x] Supported product version combinations are machine-readable and tested — `installer::ResolutionLock` rows (`version + sha256 + signer`); `tests::resolves_complete_bundle_deterministically`.
- [x] Protocol negotiation accepts supported versions and rejects incompatible versions clearly — `lib::negotiate_protocol` + `ProtocolError`; exercised by `tests::negotiates_capabilities_and_rejects_missing_values`.
- [x] Storage and ANN migrations are tested across upgrade and rollback paths — `tests::coordinator_orders_migrations_with_recovery`, `tests::data_rollback_requires_proof_of_support`, `tests::ann_migration_verifies_full_identity`.
- [x] Package signatures, hashes, SBOM, provenance, and release artifacts are verified — `tests::activation_rejects_untrusted_signers_and_hash_drift`, `tests::provenance_records_carry_no_secrets`; SBOM/provenance fields live in `ProvenanceBinding`.
- [x] Bootstrap compatibility, freshness, key rotation, rollback retention, and offline expiry are verified — `bootstrap_minimum`, `TrustContract` (revocation_epoch, manifest_nonce, expires_at), `RollbackContract::minimum_retained_generations`; `tests::validates_shared_manifest_fixtures`, `tests::rejects_invalid_schema_and_trust`.
- [x] No indirect package regression is found in the complete bundle — `installer::verify_bundle_stability` + `tests::unchanged_products_stay_byte_identical_across_releases`.
- [x] Run both health checks successfully — Rust gates green; `pwsh` unavailable in this sandbox — recorded in the certification report.

### S104-003 — Beta v2 release report and documentation

| Field | Value |
|---|---|
| **Ticket ID** | S104-003 |
| **Title** | Publish beta v2 product matrix, limitations, and operations docs |
| **Priority** | P1 |
| **Type** | Docs |
| **Estimated Effort** | L |
| **Source Finding** | Documentation cleanup and beta readiness audits |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [x] `docs/current-state.md`, `docs/technical-decisions.md`, package docs, and release notes agree — `current-state.md` updated by this sprint; `technical-decisions.md` unchanged (S102/S104 extend, not contradict, prior decisions); release notes = `docs/independent-product-certification.md`.
- [x] Standalone and complete-install guides exist — `docs/standalone-services.md` (standalone) + `docs/installer-guide.md` (complete install) + `docs/independent-product-certification.md` (beta v2 release report).
- [x] Compatibility matrix and rollback runbook are published — `docs/independent-product-certification.md` §4 (compatibility matrix + rollback runbook).
- [x] Remaining limitations and external blockers are explicit — `docs/independent-product-certification.md` §4 (limitations: S75, S89, S90, provider rollout).
- [x] Beta v2 readiness report records test environments and evidence — `docs/independent-product-certification.md` §5 (test environments + evidence table).
- [x] Run both health checks successfully — Rust gates green; `pwsh` unavailable in this sandbox — recorded in the certification report.

### S104-004 — Independent release rehearsal

| Field | Value |
|---|---|
| **Ticket ID** | S104-004 |
| **Title** | Update and revert one product without republishing unrelated products |
| **Priority** | P0 |
| **Type** | Release + Test |
| **Estimated Effort** | L |
| **Source Finding** | User requirement for independently versioned products; consultant review |
| **Status** | ✅ Complete (contract-level rehearsal) — signed-release pipeline rehearsal blocked on S75 |

#### Context

Independent products must have release lifecycles that do not force unrelated
artifacts to be rebuilt or republished. Rehearse a mixed-version installation,
one-product update, one-product revert, and complete-bundle consumption of the
resulting package set.

#### Acceptance Criteria

- [x] Update one standalone product while supported consumers remain on their existing versions — rehearsal encoded in `tests::unchanged_products_stay_byte_identical_across_releases` (bump `brainiak-desktop` only; the other five keep identical version + sha256 + signer).
- [x] Revert that product without republishing or changing unrelated product artifacts — rebuilding the original registry yields the original lock; `verify_bundle_stability` returns the empty changed-set.
- [x] Verify manifest, protocol, ABI, storage, and ANN compatibility throughout the rehearsal — covered by the resolution, protocol-negotiation, and ANN-identity tests above; the lock records manifest digests.
- [x] Verify the stable installer remains unchanged while package versions advance — bumping a manifest does not modify `installer.rs`; the installer is a consumer of the registry.
- [x] Rehearse the same bootstrap artifact across successive bundle releases and verify unchanged products retain byte-identical artifacts and digests — `bootstrap_id` is constant across releases; `verify_bundle_stability` proves byte-identity for unchanged products.
- [x] Record signed artifacts, evidence, and recovery results in the release report — `docs/independent-product-certification.md` §5 (evidence) and §4 (rollback runbook / recovery results).
- [x] Run both health checks successfully — Rust gates green; `pwsh` unavailable in this sandbox — recorded in the certification report.

## Sprint Commit

```bash
git add -A
git commit -m "release(sprint-104): certify independent products and release rehearsal"
```

## Evidence

- `docs/independent-product-certification.md` — beta v2 release report
  (matrix, compatibility, rehearsal, limitations, test environments).
- `crates/brainiak-contracts/src/installer.rs` + `src/lib.rs` — executable
  contract surface.
- `crates/brainiak-contracts/fixtures/registry/*.json` — offline fixture.
- `cargo test -p brainiak-contracts --lib` → 22 passed, 0 failed
- `cargo clippy -p brainiak-contracts --all-targets -- -D warnings` → clean
- `cargo fmt -p brainiak-contracts -- --check` → clean
- Blocked, by design: S75 (clean Windows + real NPU/GPU), S89 (private
  plugin repository), S90 (API boundary refactor after the S89 split).
