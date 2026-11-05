# Signing Readiness Checklist (S89-005)

The final phase (code signing) can start once every item below is checked.
Owner: Brainiak core team. Target signers: SignPath.io (free for OSS) or
Azure Trusted Signing.

## 1. Repository hygiene

- [x] Host repo is public (`Brainiak_Memory_System`): shell, host crates, pdk, ABI docs only
- [x] Official plugins live in the private `brainiak-official-plugins` repo (S89-002 — deploy key registered S105-002, registry URL wired)
- [ ] License headers present (Apache-2.0, `Cargo.toml` license field on every crate)
- [ ] No secrets in git history (`.env` files, API keys) — run `gitleaks` on both repos before signing
- [ ] SBOM generated for the host release (`cargo cyclonedx` or equivalent)

## 2. Fixed-hash shell evidence

- [ ] `check-host-boundary.ps1` reports zero direct violations (S84-006, enforced gate)
- [ ] Zero transitive violations (S90-004 — closes the remaining 42 via api handlers)
- [ ] Empty-shell proof recorded: host SHA-256 byte-identical across a full module upgrade cycle (S90-004)
- [ ] Binary size report: pre-sprint-82 vs post-sprint-90 (S90-004)

## 3. Module distribution

- [x] S86-001 publish pipeline builds + signs release artifacts (minisign)
- [x] `modules install --registry` verifies sha256 before touching disk
- [x] Trust tiers implemented (official/verified/unverified) with typed confirmation
- [x] Official registry URL + signing key in CI secrets (`MINISIGN_SECRET_KEY`) — set in both repos (S105-003, e078492)

## 4. Release engineering — platform matrix (S105-001)

Linux, macOS, and Windows are **sibling release platforms**; no installer is
the default for the product as a whole. The matrix below is normative for
release CI (S90-005): every artifact class has a counterpart on every OS,
and no platform is offered or resolved to another platform's artifact
(S105-005 update channel is platform-strict, no cross-OS fallback).

| Platform | Installer / distribution formats | Signing |
|---|---|---|
| **Linux** | `tar.gz` (portable), `.deb` (Debian/Ubuntu), native launcher | minisign (`.minisig`) + published SHA-256 |
| **macOS** | `.pkg` (installer), `.app` (drag-in bundle) | minisign **or** Apple `codesign` (Developer ID) + published SHA-256 |
| **Windows** | MSIX (packaged), classic `exe`/MSI (NSIS) | minisign + Authenticode/Azure Trusted Signing where available + published SHA-256 |

MSIX is a **Windows variant** of the installer, not the default installer:
it carries the same standing as `tar.gz`, `.deb`, `.pkg`, `.app`, and
`exe`/MSI. Desktop (Tauri) and CLI releases are built and signed per
platform in release CI, and every format publishes a verifiable signature
(S86-001 minisign baseline; native OS signing where available).

- [ ] Per-platform installer builds in release CI (S90-005): tar.gz/deb (Linux), pkg/app (macOS), MSIX/exe (Windows) — three-OS matrix, no Windows-only shape
- [ ] First-run flow downloads + verifies the official pack for the running platform
- [ ] Installer upgrade preserves `~/.brainiak/`

## 5. Signing step (final phase, NOT this sprint)

- [ ] SignPath.io project registered (OSS) or Azure Trusted Signing subscription
- [ ] Sign the per-platform installers (MSIX + CLI host binaries on Windows; native signing on Linux/macOS where available) with the project certificate
- [ ] Publish signed release; verify Defender ASR prevalence rule no longer blocks
