# Brainiak Repository Split Guide (S89-002)

Brainiak ships as two repositories that share a single ABI contract and
release cadence. This document explains how they relate, how to build the
official registry locally, and how the host consumes it.

## Repositories

| Repository | Visibility | Contents |
|---|---|---|
| [`Brainiak_Memory_System`](https://github.com/arcane-D7/Brainiak_Memory_System) | Private (public audit pending) | Host shell (`brainiak`, `brainiak-desktop`), PDK (`crates/brainiak-pdk`), ABI docs, community registry config, standalone service binaries |
| [`brainiak-official-plugins`](https://github.com/arcane-D7/brainiak-official-plugins) | Private | Official module sources (`core-*`, `domain-*`, `util-*`, `ui-base`, `settings-core`), official registry CI, release signing keys (write access) |

The host repo is the **trust anchor**: it contains only the fixed-hash shell,
the policy engine, the consent store, and the ABI contract. Every other
capability ships as an installable module from one of the two registries.

## How the two repos relate

```
┌─────────────────────────────┐       ┌──────────────────────────────────┐
│  Brainiak_Memory_System     │       │  brainiak-official-plugins       │
│  (public)                   │       │  (private)                       │
│                             │       │                                  │
│  • host shell + CLI         │       │  • core-*, domain-*, util-*      │
│  • brainiak-pdk             │◄─────►│  • ui-base, settings-core        │
│  • plugin-abi.md            │  ABI  │  • registry CI + signing         │
│  • community registry cfg   │ v1    │  • publish-registry.sh           │
│  • standalone binaries      │       │                                  │
└─────────────────────────────┘       └──────────────────────────────────┘
          ▲                                       ▲
          │          modules install              │
          └───────────────────────────────────────┘
              (two registry URLs, one CLI)
```

- **ABI version**: both repos track the same `abi_version` (currently `1`).
  A host upgrade that bumps the ABI requires a coordinated release of
  official plugins.
- **Version locking**: official module versions are pinned to host ABI
  releases. The compatibility matrix is maintained in the official-plugins
  repo's `COMPAT.md`.
- **Deploy key**: the public repo's CI uses a read-only deploy key
  (`OFFICIAL_DEPLOY_KEY` secret) to clone the private repo and resolve
  official modules during bundle assembly. The key fingerprint is recorded
  in `sprint-planning/sprint-105-p1-multiplatform-standards/evidence-2026-10-17.md`.

## Building the official registry locally

Prerequisites: access to the private `brainiak-official-plugins` repo,
Rust toolchain with `wasm32-wasip1` target, `minisign` installed.

```bash
# Clone the private repo (requires deploy key or personal access)
git clone git@github.com:arcane-D7/brainiak-official-plugins.git
cd brainiak-official-plugins

# Build all official modules and produce the registry index
bash scripts/publish-registry.sh

# Output lands in registry-out/
ls registry-out/
# index.json  core-files-1.0.0.wasm  core-files-1.0.0.minisig  ...
```

The `publish-registry.sh` script:
1. Builds every module crate with `--target wasm32-wasip1 --release`.
2. Computes SHA-256 for each `.wasm` artifact.
3. Signs each artifact and the `SHA256SUMS` manifest with minisign
   (reads `MINISIGN_SECRET_KEY` from env or `~/.brainiak/ci/signing/brainiak-release.key`).
4. Writes `registry-out/index.json` conforming to the registry schema v1.

To verify the output locally:

```bash
minisign -Vm registry-out/core-files-1.0.0.wasm   -P keys/release/brainiak-release.pub   -x registry-out/core-files-1.0.0.wasm.minisig
```

## How the host consumes the official registry

The host's default registry list is configured at build time and can be
overridden via `~/.brainiak/config.toml`:

```toml
[registries]
official = "https://raw.githubusercontent.com/arcane-D7/brainiak-official-plugins/main/registry-out/index.json"
community = "https://brainiak.dev/registry/community/index.json"
```

The official URL above only resolves once `registry-out/` is served from a
reachable location. The plugins repo keeps `registry-out/` gitignored and the
repository is private, so the default URL returns 404 today and a real install
must pass the registry explicitly:

```bash
# build the registry in the plugins repo, then point the host at the directory
bash scripts/publish-registry.sh          # in brainiak-official-plugins
brainiak modules install --registry <path-to>/brainiak-official-plugins/registry-out
```

Hosting the official registry (public bucket, Pages, or a release pipeline) is
still open.

In CI, the official registry URL is injected via the `OFFICIAL_REGISTRY_URL`
secret so the public repo's bundle job can resolve official modules without
interactive credentials.

Install commands work unchanged regardless of source:

```bash
# Install everything (official + community based on config)
brainiak modules install

# Install from a specific registry
brainiak modules install --registry https://example.com/registry/index.json --module my-plugin

# List installed modules with provenance
brainiak modules list --verbose
```

Each installed module records its source registry, trust tier, and install
timestamp in `~/.brainiak/modules/<kind>/<name>/.provenance.json`.

## Trust tiers

Every module carries a trust tier determined by its signature:

| Tier | Signature | Consent flow |
|---|---|---|
| **official** | Signed by `keys/release/brainiak-release.pub` | Standard install consent |
| **verified** | Signed by a third-party key whose publisher identity is attested in the registry | Publisher info shown; standard consent |
| **unverified** | Unsigned or unknown signer | Full permission review screen + typed confirmation + first-run banner |

The sandbox (S85) enforces permission boundaries at runtime regardless of
tier; the trust tier controls the *human* consent layer.

## Related documentation

- [Module developer guide](module-dev-guide.md) — building modules with the PDK
- [External plugin developer guide](external-plugin-dev-guide.md) — publishing to the community registry
- [Plugin ABI v1](plugin-abi.md) — frozen ABI contract
- [Signing readiness checklist](signing-readiness.md) — OSS code-signing prerequisites
- [Module catalog](modules.md) — all official modules and their tools
