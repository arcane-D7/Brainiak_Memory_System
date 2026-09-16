# Signing Readiness Checklist (S89-005)

The final phase (code signing) can start once every item below is checked.
Owner: Brainiak core team. Target signers: SignPath.io (free for OSS) or
Azure Trusted Signing.

## 1. Repository hygiene

- [x] Host repo is public (`Brainiak_Memory_System`): shell, host crates, pdk, ABI docs only
- [ ] Official plugins live in the private `brainiak-official-plugins` repo (S89-002 — CI + registry configured)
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
- [ ] Official registry URL + signing key in CI secrets (`MINISIGN_SECRET_KEY`)

## 4. Release engineering

- [ ] MSIX installer builds in release CI (S90-005)
- [ ] First-run flow downloads + verifies the official pack
- [ ] Installer upgrade preserves `~/.brainiak/`

## 5. Signing step (final phase, NOT this sprint)

- [ ] SignPath.io project registered (OSS) or Azure Trusted Signing subscription
- [ ] Sign the MSIX + CLI host binaries with the project certificate
- [ ] Publish signed release; verify Defender ASR prevalence rule no longer blocks
