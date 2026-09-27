# Sprint 98 — Product Contracts and Package Manifest

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Product Contracts and Package Manifest |
| **Sprint Goal** | Define stable product, protocol, ABI, storage, and package compatibility contracts. |
| **Duration Estimate** | ~1 week |
| **Priority** | P0 |
| **Sprint Type** | Architecture + Docs + Test |
| **Primary Owner** | Brainiak core |
| **Source** | [Product decomposition plan](../../docs/product-decomposition-plan.md), [technical decisions](../../docs/technical-decisions.md) |
| **Depends On** | S97 |
| **Status** | ✅ Complete |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

Independent releases require explicit compatibility metadata. This sprint
freezes the package manifest shape, protocol capability negotiation, storage
ownership rules, and ANN/embedding identity. It does not publish packages yet.

## Execution Summary

- S98-001 defined and validated the versioned package manifest contract.
- S98-002 froze storage ownership, protocol capability fields, and ANN identity.
- S98-003 defined trust, authorization, provenance, freshness, and replay fields.
- S98-004 added shared protocol envelope fixtures consumed by Rust and TypeScript.
- S98-005 implemented deterministic platform/bundle resolution and lock output.
- All five tickets were delivered in `332b830`; the full health check passed
	before commit. Benchmark and Tauri gates were skipped because they are opt-in.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S98-001 — Define package manifest and compatibility schema

| Field | Value |
|---|---|
| **Ticket ID** | S98-001 |
| **Title** | Package manifest, dependencies, signatures, and rollback metadata |
| **Priority** | P0 |
| **Type** | Architecture |
| **Estimated Effort** | L |
| **Source Finding** | Product decomposition plan compatibility model |
| **Status** | ✅ Complete |

#### Context

The installer needs a stable manifest rather than embedded product versions.
Define package name/version, host ABI, protocol ranges, dependencies, platform
artifacts, hashes, signatures, migrations, rollback policy, and capabilities.

#### Acceptance Criteria

- [ ] Add a versioned manifest schema with validation fixtures.
- [ ] Define separate installer, bundle, package, protocol, ABI, and storage version fields.
- [ ] Define bootstrap format compatibility, minimum supported bootstrap version, and authenticated bootstrap security-update rules.
- [ ] Define dependency ranges and explicit incompatibility errors.
- [ ] Define signed artifact and rollback metadata.
- [ ] Add schema validation tests.
- [ ] Run the health check command successfully.

### S98-002 — Freeze storage and protocol contracts

| Field | Value |
|---|---|
| **Ticket ID** | S98-002 |
| **Title** | Storage ownership, protocol capabilities, and ANN identity contracts |
| **Priority** | P0 |
| **Type** | Architecture + Docs |
| **Estimated Effort** | L |
| **Source Finding** | Product decomposition plan; consultant review |
| **Status** | ✅ Complete |

#### Context

A product cannot upgrade independently if it shares undocumented tables or
assumes compatible events. Define storage owners, migration IDs, protocol
version/capability negotiation, and vector-space identity.

#### Acceptance Criteria

- [ ] Each product has a documented storage owner and migration boundary.
- [ ] Harness, MCP, gateway, driver, and memory protocols define version/capability fields.
- [ ] ANN metadata records model, dimension, generation, and compatibility.
- [ ] Old/new contract fixtures are tested for accepted and rejected combinations.
- [ ] Update `docs/technical-decisions.md` and add compatibility documentation.
- [ ] Run the health check command successfully.

### S98-003 — Trust and distribution contract

| Field | Value |
|---|---|
| **Ticket ID** | S98-003 |
| **Title** | Define bootstrap trust, editor identity, key rotation, and package authorization |
| **Priority** | P0 |
| **Type** | Security + Architecture |
| **Estimated Effort** | L |
| **Source Finding** | Product decomposition plan; consultant review |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Define package publisher identity, trust roots, key rotation, expiry, revocation, and replay protection.
- [ ] Separate artifact signature verification from package authorization and capability consent.
- [ ] Bind provenance verification to approved publisher, signer, and build identities rather than accepting provenance presence alone.
- [ ] Define bootstrap trust and recovery when the registry is unavailable.
- [ ] Define freshness, clock-skew, artifact-retention, offline-expiry, root-rotation, and long-dormant-bootstrap behavior.
- [ ] Add invalid signature, expired key, revoked key, replayed manifest, unknown publisher, stale metadata, and invalid provenance fixtures.
- [ ] Run the health check command successfully.

### S98-004 — Protocol event and error contracts

| Field | Value |
|---|---|
| **Ticket ID** | S98-004 |
| **Title** | Freeze protocol events, errors, cancellation, and capability negotiation |
| **Priority** | P0 |
| **Type** | Architecture + Test |
| **Estimated Effort** | L |
| **Source Finding** | Harness, MCP, gateway, and product-independence contracts |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Define versioned request/response/event envelopes for MCP, gateway, harness, drivers, and package services.
- [ ] Define capability negotiation and explicit unsupported-version errors.
- [ ] Define cancellation, retry, idempotency, ordering, deduplication, and replay semantics.
- [ ] Add cross-language JSON fixtures consumed by at least one Rust and one TypeScript test.
- [ ] Run the health check command successfully.

### S98-005 — Registry resolver foundation

| Field | Value |
|---|---|
| **Ticket ID** | S98-005 |
| **Title** | Implement deterministic package manifest resolver prototype |
| **Priority** | P0 |
| **Type** | Feature + Test |
| **Estimated Effort** | M |
| **Source Finding** | Corrected execution order; S102 resolver foundation |
| **Status** | ✅ Complete |

#### Acceptance Criteria

- [ ] Resolve a complete bundle manifest deterministically from package versions, platform, and compatibility ranges.
- [ ] Detect dependency conflicts before installation.
- [ ] Produce a lockfile containing exact versions and hashes.
- [ ] Support an offline local registry fixture.
- [ ] Resolve the same complete bundle without silently downgrading it to a core-only composition.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-98): define product contracts and resolver foundation"
```
