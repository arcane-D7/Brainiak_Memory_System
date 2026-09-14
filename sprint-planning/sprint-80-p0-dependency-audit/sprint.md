# Sprint 80 — P0 Dependency Vulnerability Cleanup

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                                                                                       |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Dependency Vulnerability Cleanup — Dependabot zero                                                                                                                                                                                                                          |
| **Sprint Goal**       | Zero the Dependabot alert count (currently 7: 2 high, 5 moderate) and establish a permanent gate so regressions cannot merge: `pnpm audit --prod --audit-level high` and `cargo audit` pass in the health check, with an allowlist only for accepted unmaintained-warnings. |
| **Duration Estimate** | ~3 days                                                                                                                                                                                                                                                                     |
| **Priority**          | P0                                                                                                                                                                                                                                                                          |
| **Sprint Type**       | Security / Chore                                                                                                                                                                                                                                                            |
| **Primary Owner**     | Brainiak core team                                                                                                                                                                                                                                                          |
| **Source**            | GitHub Dependabot alerts (2026-09-13) + local `cargo audit` / `pnpm audit` runs                                                                                                                                                                                             |
| **Depends On**        | None (can run in parallel with sprint 76)                                                                                                                                                                                                                                   |
| **Status**            | ✅ Complete (branch `feat/sprint-80-execution`, health check ALL PASS 2026-09-13)                                                                                                                                                                                           |

## Execution Summary (2026-09-13)

All 5 tickets implemented and committed on `feat/sprint-80-execution`:

- `7f4042a` fix(s80-001,s80-002): js-yaml >= 4.3.2 override (pnpm-workspace.yaml — pnpm 11 ignores package.json overrides) + vitest 4.1.11 bump. `pnpm audit`: 0 vulnerabilities. Dashboard tests: 55 passed.
- `df7f065` chore(s80-003): `audit.toml` explicit RustSec allowlist (11 advisories with justifications and exit conditions).
- `24752a6` build(s80-004): AUDIT gate in health check (cargo audit + pnpm audit --audit-level high --prod; fails if cargo-audit missing).
- `30556f4` docs(s80-005): triage note `audits/dependency-triage-2026-09-13.md`.

Final health check: CHECK ✅ RUST-TEST ✅ (1607) CLIPPY ✅ AUDIT ✅ TSC ✅ DASH-TEST ✅ (67) BIOME ✅ AUDIT(JS) ✅ — 474s.

Note: a stray `RUSTFLAGS` env var (macOS cross-compile flags) was found leaking into Windows builds and breaking `cargo check`; it must be cleared in the shell before running the health check.

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Triage and fix the 7 Dependabot alerts. Verified via local reproduction on
2026-09-13:

**JS (dashboard/workspace):**

| Alert                                                                            | Severity | Found in                                                         | Fix                                                |
| -------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------- | -------------------------------------------------- |
| `js-yaml` DoS (GHSA js-yaml)                                                     | high     | `commitlint/cli → commitlint/load → cosmiconfig → js-yaml 4.3.1` | Overwrite to `js-yaml@>=4.3.2` via pnpm overrides  |
| `vitest` path traversal / arbitrary file read via `@vitest/mocker` redirect mock | moderate | `vitest 4.1.8` (devDependency)                                   | Bump to `vitest@>=4.1.11` (patched; 5.x is latest) |
| `@vitest/mocker` (same advisory)                                                 | moderate | transitive of `vitest 4.1.8`                                     | Fixed by the vitest bump                           |

**Rust (workspace, 797 crates):** `cargo audit` reports **0 vulnerabilities**
and 11 warnings (unmaintained/unsound) already suppressed as allowed by
policy. The remaining Dependabot entries map to the JS alerts plus noise from
transitive npm ecosystems; this sprint records the mapping and adds the gate.

**Decisions locked:**

- `js-yaml` is fixed via pnpm `overrides` (transitive of commitlint — no direct
  dependency to bump).
- `vitest` is a devDependency: bump to latest 4.x (>= 4.1.11), not 5.x, to
  avoid a major-version migration in a security sprint.
- Rust warnings (unmaintained crates: bincode, fxhash, paste,
  proc-macro-error, unic-\*, plus unsound anyhow/event-listener) stay
  allowlisted in a checked-in `audit.toml` with per-entry justification —
  they are not Dependabot alerts, but the allowlist must be explicit and
  reviewed.
- New gate: `scripts/health-check.ps1` gains an AUDIT gate (JS + Rust), so any
  future vulnerable dependency fails the health check.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S80-001 — Fix js-yaml high severity via pnpm overrides

| Field                | Value                                                     |
| -------------------- | --------------------------------------------------------- |
| **Ticket ID**        | S80-001                                                   |
| **Title**            | js-yaml >= 4.3.2 override (commitlint transitive)         |
| **Priority**         | P0                                                        |
| **Type**             | Fix                                                       |
| **Estimated Effort** | S                                                         |
| **Source Finding**   | Dependabot high alert (js-yaml maxTotalMergeKeys CPU DoS) |
| **Status**           | ⏳ Planned                                                |

#### Context

`js-yaml 4.3.1` reaches the workspace only through
`commitlint/cli → commitlint/load → cosmiconfig → js-yaml`. There is no direct
dependency to bump; pnpm `overrides` in the root `package.json` forces the
patched version everywhere.

#### Acceptance Criteria

- [ ] Root `package.json` gains `"pnpm": { "overrides": { "js-yaml": "^4.3.2" } }`
- [ ] `pnpm install` regenerates the lockfile; `pnpm why js-yaml` (or lockfile inspection) shows only `>= 4.3.2` instances
- [ ] `pnpm audit` in `apps/dashboard` no longer reports the js-yaml high alert
- [ ] commitlint still works: a Conventional Commit validates via husky or `npx commitlint` on a sample message
- [ ] Run the health check command successfully.

### S80-002 — Bump vitest to >= 4.1.11 (path traversal fix)

| Field                | Value                                                                                       |
| -------------------- | ------------------------------------------------------------------------------------------- |
| **Ticket ID**        | S80-002                                                                                     |
| **Title**            | vitest 4.1.8 → >= 4.1.11                                                                    |
| **Priority**         | P0                                                                                          |
| **Type**             | Fix                                                                                         |
| **Estimated Effort** | S                                                                                           |
| **Source Finding**   | Dependabot moderate alerts (vitest + @vitest/mocker: arbitrary file read via redirect mock) |
| **Status**           | ⏳ Planned                                                                                  |

#### Context

`vitest@^4.1.8` (devDependency of the dashboard) resolves `@vitest/mocker
4.1.8`, which is vulnerable to path traversal / arbitrary file read through
redirect mocks. Patched in `4.1.11`; stay on 4.x to avoid a major migration.

#### Acceptance Criteria

- [ ] `apps/dashboard/package.json`: `vitest` bumped to `^4.1.11` (or latest 4.x)
- [ ] `pnpm install` updates `@vitest/mocker` to >= 4.1.11 transitively
- [ ] `pnpm audit` in `apps/dashboard` reports 0 high/moderate for vitest advisories
- [ ] `npx vitest run` passes — all dashboard tests green
- [ ] Run the health check command successfully.

### S80-003 — Checked-in cargo audit allowlist (`audit.toml`)

| Field                | Value                                                                                      |
| -------------------- | ------------------------------------------------------------------------------------------ |
| **Ticket ID**        | S80-003                                                                                    |
| **Title**            | Explicit RustSec allowlist with justifications                                             |
| **Priority**         | P1                                                                                         |
| **Type**             | Chore                                                                                      |
| **Estimated Effort** | S                                                                                          |
| **Source Finding**   | `cargo audit` — 0 vulnerabilities, 11 unmaintained/unsound warnings currently auto-allowed |
| **Status**           | ⏳ Planned                                                                                 |

#### Context

The workspace has zero RustSec vulnerabilities, but 11 warnings are silently
treated as "allowed" without a checked-in policy. An explicit allowlist makes
each acceptance a reviewed decision with an expiry.

#### Acceptance Criteria

- [ ] `audit.toml` at the workspace root with `[advisories] ignore = [...]` listing: RUSTSEC-2025-0141 (bincode), RUSTSEC-2025-0057 (fxhash), RUSTSEC-2024-0436 (paste), RUSTSEC-2024-0370 (proc-macro-error), RUSTSEC-2025-0080/0081/0075/0100/0098 (unic-\*), RUSTSEC-2026-0190 (anyhow), RUSTSEC-2026-0221 (event-listener)
- [ ] Each entry has a comment: why accepted (unmaintained upstream / unsound API unused by Brainiak) and what the exit condition is (upstream fix, or replacement dependency)
- [ ] `cargo audit --file audit.toml` (or default config path) runs clean with the documented allowlist
- [ ] Run the health check command successfully.

### S80-004 — AUDIT gate in health check

| Field                | Value                                                                |
| -------------------- | -------------------------------------------------------------------- |
| **Ticket ID**        | S80-004                                                              |
| **Title**            | cargo audit + pnpm audit in scripts/health-check.ps1                 |
| **Priority**         | P0                                                                   |
| **Type**             | Build                                                                |
| **Estimated Effort** | M                                                                    |
| **Source Finding**   | Regression prevention — alerts returned after release without a gate |
| **Status**           | ⏳ Planned                                                           |

#### Context

The 7 Dependabot alerts accumulated silently because no gate runs audits.
Health check gains an AUDIT gate that fails on JS vulnerabilities of high+
severity (moderate allowed for dev-only deps? No — fail on high+, warn on
moderate) and on any RustSec vulnerability not in the allowlist.

#### Acceptance Criteria

- [ ] `scripts/health-check.ps1` gains gate `AUDIT`: `pnpm audit --prod --audit-level high` at the workspace root (or dashboard scope) AND `cargo audit`
- [ ] `cargo audit` failure criteria: any `vulnerabilities.count > 0` fails; warnings in the allowlist pass
- [ ] `pnpm audit` failure criteria: any high/critical fails; moderate warnings are printed but do not fail (dev tooling noise); the two fixed advisories (js-yaml, vitest) disappear entirely
- [ ] AUDIT gate included in the gate summary table of the script output and in `AGENTS.md` health check table
- [ ] Missing tool (`cargo-audit` not installed) → gate prints install instructions and fails (no silent skip)
- [ ] Run the health check command successfully.

### S80-005 — Dependabot zero verification + security log

| Field                | Value                                                 |
| -------------------- | ----------------------------------------------------- |
| **Ticket ID**        | S80-005                                               |
| **Title**            | Verify Dependabot alert count = 0 and document triage |
| **Priority**         | P1                                                    |
| **Type**             | Test                                                  |
| **Estimated Effort** | S                                                     |
| **Source Finding**   | Sprint goal: Dependabot zero                          |
| **Status**           | ⏳ Planned                                            |

#### Context

After the fixes, verify on GitHub that the alert count is 0 (Dependabot
re-scans after the lockfile commit) and record the triage in the security
audit trail so the next audit has a baseline.

#### Acceptance Criteria

- [ ] Push the fix commits; confirm the Dependabot banner on GitHub shows 0 vulnerabilities (or only alerts outside the two fixed advisories, each with a documented justification)
- [ ] `audits/` gains a short dependency-triage note (2026-09-13): the 7 alerts mapped to 2 real fixes + Rust warnings allowlisted, with the local audit evidence (`cargo audit` output summary, `pnpm audit` summary)
- [ ] `SECURITY.md` or `docs/` mentions the AUDIT gate as the standard prevention mechanism
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "fix(sprint-80): dependency vulnerability cleanup + audit gate"

- S80-001: js-yaml >= 4.3.2 via pnpm overrides
- S80-002: vitest bump to >= 4.1.11
- S80-003: explicit RustSec allowlist (audit.toml)
- S80-004: AUDIT gate in health check
- S80-005: Dependabot zero verification + triage note
```
