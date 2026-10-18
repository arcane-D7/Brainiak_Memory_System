# Brainiak Installer Guide

The installer is a **stable bootstrapper**: it owns bootstrap, verification,
activation, and recovery — never domain logic, never product rebuilds.
Products (Memory, Sandbox, MCP, Gateway, Harness, Desktop, drivers, plugins)
evolve independently behind compatibility contracts; the installer consumes
those contracts. Implementation: `crates/brainiak-contracts/src/installer.rs`;
contract shapes: `crates/brainiak-contracts/src/lib.rs`.

> Offline registry fixture (S98-005 consumer):
> `crates/brainiak-contracts/fixtures/registry/` — one signed manifest per
> complete-bundle product. Every fixture validates through the S98 trust
> contract before use.

## 1. Signed registry publication (S102-001)

`PublishedRegistry::publish(version, manifests)` validates every manifest
(schema, identity, compatibility versions, rollback document, trust identity
+ replay fields, provenance binding, artifact hashes/signers) and rejects
duplicates. Unsupported combinations are rejected **before activation**,
never at install time.

Provenance audit records (`ProvenanceRecord`) carry identity + hashes only —
publisher, key id, revocation epoch, nonce, artifact digests, source
revision, builder id. **Never secrets.**

## 2. Activation authority (S102-002)

One named authority — `brainiak-installer` — serializes all operations, so
CLI, Desktop, and integrations cannot interleave simultaneous
update/uninstall. `plan_activation()` verifies in order — signatures →
hashes → compatibility → permissions → ownership — stages dependency groups
(independent packages first), and preserves the previous valid generation.
Activation is atomic per package.

### Recovery states

Every failure maps to exactly one resumable or explicitly terminal state.
Installer logs record the `RecoveryPoint` (package, version, state, resume
token, detail) — actionable, secret-free. `encode_recovery_point` /
`decode_recovery_point` round-trip the point through JSON so the installer
can persist it (next to the package state file) and resume across process
restarts. `audit_log_entry(point)` composes a single greppable line that
carries no signature or key material.

| Failure | State | Resumable? | Operator action |
|---|---|---|---|
| Offline / partial registry / interrupted download | `download_failed` | Yes | Retry (resumes from byte offset) |
| Hash mismatch / bad signature / unknown publisher | `verification_failed` | No (terminal) | Quarantine cache, re-fetch from trusted registry |
| Extraction error | `extraction_failed` | Yes | Repair cache, retry |
| Readiness check failed | `readiness_failed` | No (terminal) | Satisfy preconditions, retry |
| Crash / power loss | `interrupted` | Yes | Resume from commit point |
| Disk full | `disk_full` | No (terminal) | Reclaim space, retry |
| Corrupted cache | `corrupted_cache` | No (terminal) | Purge cache, re-fetch |
| Windows in-use binary | `reboot_required` | Yes | Reboot, resume automatically |

## 3. Migration and rollback coordinator (S102-003)

Binary rollback does **not** roll back storage or ANN state. The installer
coordinates; product-owned executables migrate:

- `coordinate_migrations()` emits one plan per declared migration with
  owner, preconditions (backup snapshot, writer fencing), backup/snapshot
  requirement, forward-compatibility flag, and deterministic recovery steps.
- `authorize_data_rollback()` proves data rollback is supported: every
  manifest in the set must declare `rollback.supported &&
  data_rollback_supported`, and the target generation must be retained.
  Otherwise rollback is binary-only and says so.
- `check_single_product_rollback()` rejects rolling back one product when a
  retained consumer's version requirement would break.
- `verify_ann_migration()` checks the full vector-space identity (model,
  checksum, dimension, normalization, metric, generation, index format)
  before activation — any mismatch fails closed.
- A failure after migration but before activation restores the last valid
  generation; mixed generations are never exposed.

## 4. Complete bundle composition (S102-004)

The default install is a **locked composition** of standalone artifacts,
not a monolithic rebuild:

- Required set: Memory, Sandbox, MCP, Gateway, Harness, Desktop
  (`COMPLETE_BUNDLE_PACKAGES`). Resolution is platform-specific and
  transitive-variant-closed — a missing required variant **fails** instead
  of silently downgrading.
- Optional set: drivers, plugins (`OPTIONAL_BUNDLE_PACKAGES`). Absence
  produces explicit capability state (`available: false` + reason), never a
  silent downgrade.
- The bundle records exact versions, hashes, signatures, and compatibility
  ranges. The same bootstrap artifact (`bootstrap_id`) installs successive
  releases; `verify_bundle_stability()` proves unchanged products stay
  byte-identical (version + digest + signer), so releasing one product never
  republishes unrelated artifacts.

### Platform matrix (S105-001)

Every artifact in a complete bundle is per-platform: a Linux install never
resolves to a Windows artifact, and vice versa. The three-OS release
platforms and their sibling installer formats (MSIX is a Windows variant,
not the default) are normative in
[`docs/signing-readiness.md` §4](signing-readiness.md#4-release-engineering--platform-matrix-s105-001);
per-product variant lists live in
[`docs/architecture/product-independence-catalog.yaml`](architecture/product-independence-catalog.yaml).

## 5. Offline / interrupted installs

The offline fixture plus the resumable states (`download_failed`,
`extraction_failed`, `interrupted`, `reboot_required`) cover offline,
partial-registry, interrupted-install, and Windows reboot-recovery scenarios.
Corrupted caches and disk-full conditions are explicitly terminal with
recovery steps — they never masquerade as success.
