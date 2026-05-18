# Release Checklist

Use this checklist before tagging any public release.

---

## Code Quality

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo build --workspace --release`
- [ ] `pnpm --dir apps/dashboard exec tsc --noEmit`
- [ ] `pnpm --dir apps/dashboard run build`

## Functional Smoke Test

Run locally on a clean setup:

- [ ] `brainiak init --password "test"`
- [ ] `brainiak doctor` — all checks pass (or warnings documented)
- [ ] `brainiak workspace create test-ws --path .`
- [ ] `brainiak index rebuild --workspace test-ws`
- [ ] `brainiak smoke-test` — all checks pass
- [ ] `brainiak release-check` — no errors
- [ ] `brainiak mcp start` — responds to `initialize` and `tools/list` JSON-RPC requests
- [ ] `brainiak api --addr 127.0.0.1:7747` — starts without error
- [ ] `brainiak api-key` — prints a valid key
- [ ] Dashboard connects to API with the Bearer key

## Provider Consistency

- [ ] `brainiak model add --id test --kind ollama_http --base-url http://localhost:11434/v1` persists to SQLite
- [ ] `brainiak model list` shows the provider from SQLite
- [ ] No `~/.brainiak/providers.json` created by any CLI command
- [ ] API provider routes (`GET /api/v1/providers`) return the same providers as `brainiak model list`

## Security

- [ ] No raw secrets or API keys committed to the repository
- [ ] `~/.brainiak/secrets/backup.key` has restrictive permissions (600 or 700)
- [ ] Sensitive paths (`.env`, `.ssh`, private keys) excluded from context packs
- [ ] API endpoints require Bearer token (health endpoint excepted)
- [ ] `cargo audit` passes (or known advisories are documented with justification)
- [ ] `pnpm audit` passes or `continue-on-error: true` — this is acceptable for alpha and is set in `.github/workflows/ci.yml`

## Documentation

- [ ] `README.md` is complete and accurate
- [ ] `README.md` says `Apache-2.0`, not `MIT`
- [ ] `LICENSE` file exists and contains `Apache License`
- [ ] `.github/workflows/ci.yml` exists
- [ ] `SECURITY.md` is present and up to date
- [ ] `CHANGELOG.md` has a complete entry for the release version
- [ ] Known limitations are documented in both README and CHANGELOG
- [ ] Managed agents are labelled **experimental**
- [ ] Release is labelled **alpha** — not stable

## CI

- [ ] Latest commit on `main` has green CI (Rust Ubuntu, Rust Windows, Dashboard)
- [ ] No skipped jobs except `pnpm audit` (`continue-on-error: true` is acceptable for alpha)
- [ ] CI badge in README points to the correct workflow

## Tagging

- [ ] Release tag format: `v0.1.0-alpha.1` (not `v0.1.0` or `stable`)
- [ ] Tag is annotated: `git tag -a v0.1.0-alpha.1 -m "Public alpha release"`
- [ ] Tag is pushed: `git push origin v0.1.0-alpha.1`
- [ ] GitHub Release created with CHANGELOG entry as release notes
- [ ] Release marked as **Pre-release** on GitHub
