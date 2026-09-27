# Product Decomposition & Independent Distribution Plan

**Date:** September 27, 2026  
**Status:** Planned  
**Roadmap:** S97–S104

## Objective

Ship Brainiak as a complete default installation while making Memory, Sandbox,
MCP, Gateway, Harness, Desktop, VS Code integration, and plugins independently
usable and independently releasable when the user needs only one product.

The installer remains a stable bootstrapper. Product versions, protocols,
package manifests, migrations, hashes, signatures, and rollback metadata evolve
independently behind compatibility contracts.

## Non-negotiable rules

- The complete bundle is the default user experience.
- A product is independent only when it installs, runs, tests, upgrades, and
  recovers without undeclared products.
- Crate separation alone is not product independence.
- Processes and protocols are used where independent upgrade/release is needed;
  libraries remain libraries where static composition is appropriate.
- Every storage schema has one owner and an explicit migration/rollback policy.
- Every protocol has capability negotiation and a supported compatibility window.
- Every release is signed, hashed, reproducible, and represented in the package
  manifest.
- The health check remains the mandatory gate for every implementation sprint.

## Independence definition

Each product must satisfy all three levels before it is advertised as
standalone:

| Level | Required proof |
|---|---|
| Library independence | Public APIs expose no undeclared host or aggregator types; dependencies are declared and testable outside the workspace. |
| Process independence | The product owns its lifecycle, configuration, state boundary, protocol, health checks, failure behavior, and recovery path. |
| Distribution independence | The product has its own artifact, version, manifest entry, signature, SBOM/provenance, install/update/rollback path, and release evidence. |

The complete installation is a composition of these products. It is the
default experience, but it is not the definition of independence and must not
force unrelated products to share a release version.

## Target product units

| Product | Owns | Optional dependencies |
|---|---|---|
| `brainiak-complete` | Default composition, CLI, core runtime, memory, policy, sandbox, MCP, gateway, harness | Desktop, providers, plugins |
| `brainiak-memory` | Events, episodes, facts, themes, search, embeddings, ANN, memory storage | Harness, MCP, dashboard |
| `brainiak-sandbox` | Process isolation, permissions, limits, cancellation | Memory, harness |
| `brainiak-mcp` | MCP protocol adapter and selectable tool providers | Memory, gateway, plugins |
| `brainiak-gateway` | Providers, aliases, streaming, routing, telemetry | Harness, dashboard |
| `brainiak-harness` | Agent loop, thinking, tools, sessions, hooks, Autopilot | Memory, sandbox, gateway |
| `brainiak-desktop` | Tauri shell and dashboard presentation | API, complete runtime |
| `brainiak-vscode` | LM Tools, chat participant, session provider | Running API/gateway |
| `brainiak-plugin-*` | Extension capabilities behind ABI/protocol contracts | Host capabilities declared by manifest |

## Compatibility model

- SemVer per product package.
- Separate installer, bundle, package, protocol, ABI, and storage schema versions.
- Signed package manifest with artifact hashes, platform targets, dependencies,
  migration IDs, rollback metadata, and compatibility ranges.
- Protocols reject unsupported versions explicitly and expose capabilities.
- Storage migrations are forward-tested, backup-aware, and never assumed to be
  reversible by binary downgrade alone.
- ANN indexes record embedding model, dimension, generation, and compatibility.
- Product authorization is evaluated separately from signature verification;
  publisher identity, trust roots, key rotation, expiry, revocation, replay
  protection, and user consent are all explicit contract fields.
- Bootstrap compatibility, minimum supported bootstrap version, authenticated
  bootstrap security updates, freshness, clock skew, offline expiry, artifact
  retention, and long-dormant root rotation are explicit contract fields.
- The stable installer owns bootstrap, verification, activation, and recovery;
  it does not contain domain logic or rebuild product artifacts.
- CLI, Desktop, and integrations use one named activation authority. Activation
  serializes operations, stages dependency groups, fences active writers,
  performs readiness checks, records commit/recovery points, and retains
  rollback artifacts for the supported window.
- The complete bundle has a required package set and transitive variant closure
  per supported platform. A missing required variant fails installation rather
  than silently degrading the user to a core-only composition.
- The same bootstrap artifact must install successive bundle releases; unchanged
  products retain byte-identical artifacts, versions, and digests.

## Operational edge cases

The roadmap must include executable tests and recovery documentation for:

- schema mismatch, partial migration, interrupted migration, crash, power loss,
  backup restore, and binary rollback where data rollback is unsupported;
- ANN identity mismatch, stale generation, corrupted index, interrupted
  rebuild, and recovery to the last valid index;
- invalid signature, unknown publisher, expired or revoked key, key rotation,
  replayed manifest, unavailable registry, corrupted cache, disk-full, and
  interrupted extraction;
- missing optional dependency, missing policy, unavailable sandbox backend, and
  incompatible protocol or ABI; unsafe operations must fail closed;
- reconnect, event reordering, duplicate delivery, replay, cancellation, and
  fallback between Harness and Gateway without duplicating mutations;
- Desktop or VS Code backend disappearance, plugin crash, plugin revocation,
  and update/revert of one product while supported consumers remain unchanged.
- simultaneous update/uninstall, shared-data garbage collection, Windows
  in-use binaries and reboot recovery, conflicting service ports or identities,
  and per-user versus system installation scope.

## Execution order

The corrected execution order is:

```text
S97 → S98 → S100-base → S99 → S101 → S103 → S102-final → S104
```

S100 starts after S98 because build profiles are infrastructure for the
memory-only product. S99 follows the S100 base because its standalone build
must be certified against the composition infrastructure. S102 begins with a
resolver/manifest foundation in S98, then completes registry lifecycle work
after standalone products exist.

S75, S89, and S90 remain separate release tracks. They must block only the
product variants they affect: S75 blocks Windows/NPU/GPU certification, S89
blocks official-plugin distribution, and S90 blocks the zero-linkage host
variant. They must not block a certified memory-only or core-only release.
