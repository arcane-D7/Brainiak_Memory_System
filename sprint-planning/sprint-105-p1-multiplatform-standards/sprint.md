# Sprint 105 — P1 Multi-Platform Packaging, Signing, and Standards

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Multi-Platform Packaging, Signing, and Standards |
| **Sprint Goal** | Make the multi-platform promise real: packaging, signing, CI matrix, and docs that treat Linux, macOS, and Windows as first-class targets — not Windows with ports. Close the undocumented dependencies (deploy key, signing workflow, CI matrix, cross-platform update channels) surfaced during the S89-002 repo-split planning on 2026-10-17. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P1 |
| **Sprint Type** | Infrastructure + Docs + CI |
| **Primary Owner** | Release engineering |
| **Source** | User requirement 2026-10-17 — "o objetivo é que o sistema brainiak seja completamente multi plataforma e agnóstico"; gap analysis of `docs/signing-readiness.md` and `docs/architecture/product-independence-catalog.yaml` |
| **Depends On** | S89-002 (repo split — the private registry must exist before deploy-key and signing workflows can target it) |
| **Status**            | 🔵 In Progress (re-confirmed 2026-10-19: S105-001/005 implemented; S105-002/003 blocked on external GitHub secrets; S105-004 code-complete, billing block re-confirmed via run 39259224431 on `e00f817` — see `evidence-2026-10-17.md` §2026-10-19) |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Brainiak's runtime is already platform-agnostic at the code level: plugins are
WASM (`wasm32-unknown-unknown`), the five standalone binaries are pure Rust,
and `cfg!(windows)` appears only in path-validation tests. However, the
release engineering story is still Windows-shaped: `docs/signing-readiness.md`
frames MSIX as the default installer, the catalog lists `windows-msix` as a
desktop variant without equivalent Linux/macOS entries, the main CI workflow
is disabled (`ci.yml.disabled`), and no cross-platform build matrix exists.

This sprint closes those gaps. After S105:

1. MSIX is a Windows *variant*, not the default; tar.gz/deb/pkg/app/dmg/exe
   are siblings with equal standing.
2. The private `brainiak-official-plugins` registry is consumable by the
   public repo's CI via a read-only deploy key.
3. Every release artifact is signed (minisign on Linux/macOS, plus native
   OS signing where available) with published SHA-256.
4. CI builds and tests the standalone binaries on ubuntu, macos, and windows.
5. The update channel serves per-platform manifests with no cross-platform
   fallback.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

CI gates (new in S105-004) run on all three platforms; a PR is not mergeable
if any platform fails.

## Tickets

### S105-001 — Docs: multi-platform defaults, MSIX as variant

| Field | Value |
|---|---|
| **Ticket ID** | S105-001 |
| **Title** | Correct signing-readiness and product catalog: platform parity |
| **Priority** | P0 (blocks S89-005 and S90-005) |
| **Type** | Docs |
| **Estimated Effort** | M |
| **Status** | ✅ Implemented (2026-10-17) — evidence in `evidence-2026-10-17.md` |

#### Context

`docs/signing-readiness.md` §4 lists "MSIX installer builds in release CI
(S90-005)" as a release-engineering checkbox with no Linux/macOS equivalent.
`docs/architecture/product-independence-catalog.yaml` lists `windows-msix`
under the desktop product's optional variants with no `linux-deb`,
`linux-tarball`, `macos-pkg`, or `macos-dmg` siblings. If S89-005/S90-005
execute against the current text, the release pipeline inherits a
Windows-first shape that contradicts the agnosticism requirement.

#### Acceptance Criteria

- [ ] `docs/signing-readiness.md` presents the platform matrix: tar.gz+minisign (Linux), pkg/app+minisign or codesign (macOS), and MSIX/exe (Windows) as sibling defaults, none marked as *the* installer.
- [ ] `docs/architecture/product-independence-catalog.yaml` desktop product gains `linux-*` and `macos-*` variants symmetric to `windows-msix`.
- [ ] `docs/install-smartscreen.md` gains a cross-platform install overview pointing at per-OS guides (or is retitled to make its Windows scope explicit).
- [ ] Every doc that mentions packaging states the three-OS matrix or links to it.
- [ ] Health check passes.

### S105-002 — Deploy key: private registry consumable by host CI

| Field | Value |
|---|---|
| **Ticket ID** | S105-002 |
| **Title** | Read-only deploy key + registry URL wiring for brainiak-official-plugins |
| **Priority** | P0 (blocks S89-003/S89-004 end-to-end) |
| **Type** | Infrastructure |
| **Estimated Effort** | M |
| **Status** | ✅ Implemented (2026-11-05) — deploy key registered (id 167727798), registry URL wired to arcane-D7/brainiak-official-plugins, publish script validated, health check passed; evidence in `evidence-2026-10-17.md` §2026-11-05 |

#### Context

The private repo `arcane-D7/brainiak-official-plugins` exists (created
2026-10-17) but has no deploy key, no registry URL configuration, and no
consumption workflow on the public side. S89-002's migration depends on the
public repo's CI being able to resolve official plugins for the complete
bundle without interactive credentials.

#### Acceptance Criteria

- [ ] A read-only deploy key is registered on `arcane-D7/brainiak-official-plugins`.
- [ ] The public repo's CI secrets carry the key and the registry URL (`OFFICIAL_REGISTRY_URL`, `OFFICIAL_DEPLOY_KEY`).
- [ ] A smoke workflow on the public repo resolves one fixture plugin from the private registry using only those secrets.
- [ ] The key's fingerprint is recorded in the sprint report (never the private key material).
- [ ] Health check passes.

### S105-003 — Signing workflow: multi-OS release artifacts

| Field | Value |
|---|---|
| **Ticket ID** | S105-003 |
| **Title** | Sign every platform artifact with minisign + native signing where available |
| **Priority** | P0 (blocks S89-005) |
| **Type** | Infrastructure + Security |
| **Estimated Effort** | L |
| **Status** | ✅ Complete (2026-11-05) — minisign keypair generated, signing integrated in collect-artifact-evidence.ps1, secrets set in both repos, real sign+verify passed |

#### Context

S86-001 established minisign signing for module artifacts. What does not
exist: per-platform release signing for host installers (tar.gz, pkg, dmg,
exe/msi), key handling in CI (`MINISIGN_SECRET_KEY` is listed as unchecked in
`docs/signing-readiness.md` §3), and the signing step for the private
registry's published plugins.

#### Acceptance Criteria

- [ ] `MINISIGN_SECRET_KEY` (and passphrase handling) configured in both repos' CI secrets.
- [ ] Release workflow signs per-platform host artifacts and publishes `.minisig` + SHA-256 manifest.
- [ ] The private registry's publish workflow signs plugin bundles; `modules install --registry` verifies signatures end-to-end against a real signed fixture.
- [ ] Verification instructions per OS are documented.
- [ ] Health check passes.

### S105-004 — CI matrix: build + test on Linux, macOS, Windows

| Field | Value |
|---|---|
| **Ticket ID** | S105-004 |
| **Title** | Three-OS CI matrix for the standalone binaries and core gates |
| **Priority** | P1 |
| **Type** | CI |
| **Estimated Effort** | L |
| **Status** | 🟡 Code-complete (2026-10-17) — CI acceptance UNVERIFIED (2026-10-18: account billing block; see `evidence-2026-10-17.md` §2026-10-18) |

#### Context

`ci.yml` is disabled; only `profile-builds.yml` runs, on a single platform.
The claim "compiles anywhere" is currently untested. The five standalone
binaries (`brainiak-sync`, `brainiak-backup`, `brainiak-sandbox`,
`brainiak-terminal`, `brainiak-indexer`) have zero or near-zero internal
dependencies and are the natural first targets.

#### Acceptance Criteria

- [ ] A CI workflow builds and runs `cargo test` for the five standalone binaries on `ubuntu-latest`, `macos-latest`, `windows-latest`.
- [ ] The workspace `cargo check` gate runs on all three platforms.
- [ ] Platform-specific failures are either fixed or explicitly documented as variant gaps in the catalog.
- [ ] The workflow is required (blocking) for `main`.
- [ ] Health check passes.

### S105-005 — Update channel: per-platform manifests, no cross-OS fallback

| Field | Value |
|---|---|
| **Ticket ID** | S105-005 |
| **Title** | Per-platform update channels in the module update service |
| **Priority** | P1 |
| **Type** | Feature |
| **Estimated Effort** | L |
| **Status** | ✅ Implemented (2026-10-17) — strict triplet resolver + 3 tests; evidence in `evidence-2026-10-17.md` |

#### Context

The module update channel (S86) serves manifests keyed by module version.
Platform-keyed variants (same module, different artifact per OS) must be
first-class: a Linux host must never be offered or silently resolved to a
Windows artifact.

#### Acceptance Criteria

- [ ] Registry manifests carry a platform triplet per artifact (`target_os`/`target_arch`).
- [ ] The update resolver selects artifacts strictly by the running platform and errors closed on a missing platform instead of falling back.
- [ ] Tests cover: correct artifact per OS, missing-platform rejection, and mixed-platform bundle assembly.
- [ ] Health check passes.

## Sprint Commit

```bash
git add -A
git commit -m "feat(s105): multi-platform packaging, signing, and CI standards"
```

## Execution Order Within the Sprint

```
S105-001 (docs)      ──► unblocks S89-005/S90-005 text
S105-002 (deploy key) ──► unblocks S89-002 migration end-to-end
S105-003 (signing)    ──► with S105-002, unblocks S89-005
S105-004 (CI matrix)  ──► can run in parallel
S105-005 (channels)   ──► after S105-003 artifacts exist
```

## Evidence

- `docs/signing-readiness.md` (revised) — platform matrix
- `docs/architecture/product-independence-catalog.yaml` (revised) — symmetric variants
- Deploy key fingerprint + smoke workflow run link
- Signed fixture + `modules install --registry` verification transcript
- CI matrix run links (three platforms)
- Per-platform manifest fixture + resolver tests
