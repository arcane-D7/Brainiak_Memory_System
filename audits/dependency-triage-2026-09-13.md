# Dependency Vulnerability Triage — 2026-09-13 (Sprint 80)

## Summary

GitHub Dependabot reported **7 alerts (2 high, 5 moderate)** on the default branch.
Local reproduction with `cargo audit` (1243 RustSec advisories, 797 crates) and
`pnpm audit` (dashboard) on 2026-09-13 mapped every alert:

## Rust (workspace)

`cargo audit`: **0 vulnerabilities**, 11 warnings (unmaintained/unsound), all
accepted via the explicit allowlist in [`audit.toml`](../audit.toml) with per-entry
justifications (S80-003).

| Advisory                              | Crate                  | Reason accepted                                        |
| ------------------------------------- | ---------------------- | ------------------------------------------------------ |
| RUSTSEC-2025-0141                     | bincode 1.3.3          | unmaintained, transitive, no vuln                      |
| RUSTSEC-2025-0057                     | fxhash 0.2.1           | unmaintained, transitive                               |
| RUSTSEC-2024-0436                     | paste 1.0.15           | unmaintained proc-macro util                           |
| RUSTSEC-2024-0370                     | proc-macro-error 1.0.4 | unmaintained, build-time only                          |
| RUSTSEC-2025-0080/0081/0075/0100/0098 | unic-\* 0.9.0          | unmaintained, static Unicode data via tauri→urlpattern |
| RUSTSEC-2026-0190                     | anyhow 1.0.102         | unsound `downcast_mut()` unused by Brainiak            |
| RUSTSEC-2026-0221                     | event-listener 5.4.1   | unsound `!Send` path not exercised                     |

## JavaScript (dashboard/workspace)

| Alert                                                                          | Severity | Path                                 | Fix (commit `7f4042a`)                                   |
| ------------------------------------------------------------------------------ | -------- | ------------------------------------ | -------------------------------------------------------- |
| GHSA-2883-xcg3-v3hh (js-yaml maxTotalMergeKeys CPU DoS)                        | high     | commitlint→cosmiconfig→js-yaml 4.3.1 | pnpm override `js-yaml: ^4.3.2` in `pnpm-workspace.yaml` |
| Vitest path traversal / arbitrary file read via `@vitest/mocker` redirect mock | moderate | vitest 4.1.8 (devDep)                | bumped `vitest ^4.1.11`                                  |

Note: pnpm ≥ 10 no longer reads `pnpm.overrides` from `package.json`; the override
lives in `pnpm-workspace.yaml`.

## Verification

- `pnpm audit` (dashboard): **No known vulnerabilities found** (2026-09-13)
- `cargo audit`: **0 vulnerabilities**; 11 allowed warnings per allowlist
- Dashboard tests with vitest 4.1.11: 12 files / 55 tests passed

## Prevention

Gate **AUDIT** added to `scripts/health-check.ps1` (S80-004):

- `cargo audit` — fails on any RustSec vulnerability not in `audit.toml`
- `pnpm audit --audit-level high --prod` (dashboard) — fails on high/critical
- Fails with install instructions if `cargo-audit` is missing (no silent skip)
