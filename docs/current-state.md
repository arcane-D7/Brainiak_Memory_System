# Current State

**As of:** October 12, 2026

This is the current implementation status for the Brainiak Memory System. Dated
transition snapshots and historical audits are archived under `docs/deprecated/`
and `audits/deprecated/`.

## Completed Transition Work

- S92–S96: Tailwind v4 + shadcn/ui migration complete. The legacy CSS string
  was removed, Tailwind preflight is enabled, and the inline-style ratchet is
  at 22 documented dynamic/canvas exceptions.
- S89-001: i18n works for English, Portuguese, and Spanish; shell, Settings,
  command palette, error states, and manifest titles are localized.
- B-1/B-2/B-4: triage effort labels, context profiles, and streaming completion
  telemetry are persisted through the relevant event/telemetry paths.
- Dependency audit: the tracked `vscode-byok-bridge` advisories were fixed and
  package audits are clean.
- Impeccable UI remediation: mobile Sheet navigation, responsive TopBar,
  accessible Settings fields, offline retry/dismiss state, and reduced inline
  styles are implemented in `693ada3`.
- S97–S101: product decomposition groundwork — route consolidation, shared
  contracts, build profiles, the standalone Memory product, and the
  independently distributable MCP, Gateway, Sandbox, Harness, Desktop, and
  VS Code products.
- S103: harness runtime completion — persistent working set, lifecycle event
  ordering, reconnect/dedup/replay safety, Autopilot budgets with a kill
  switch, and the dashboard SSE adapter (`474ea7b`, `a4e53f2`, `cc131a5`,
  `38d90bc`).
- S102: stable installer and signed package registry — signed publication over
  the S98 trust contract, single activation authority with staged groups,
  failure classification with persisted recovery points and secret-free audit
  logs, migration/rollback coordination, and locked complete-bundle
  composition (`0e06b82`, `845d394`).
- S104: independent product certification and beta v2 release report —
  product matrix, compatibility certification, release rehearsal evidence,
  and documented limitations (`docs/independent-product-certification.md`).

## Current Validation

The official health check passes all enabled gates: Rust check, 1738 Rust tests,
Clippy, Boundary, Cargo Audit, TypeScript, 108 dashboard tests, Biome,
INLINE-STYLE, and pnpm Audit. BENCH and TAURI are opt-in gates. The
`brainiak-contracts` gates (22 tests, clippy `-D warnings`, fmt) were re-run
green on 2026-10-12; the full PowerShell workspace gate requires `pwsh` and a
workstation with the Tauri toolchain (see
`docs/independent-product-certification.md` for the evidence table).

## Remaining Product Work

The S97–S104 product-independence roadmap is complete. Remaining work is
limited to the external tracks below plus routine release operations
(signed release pipeline runs, SBOM publication, registry hosting).

## Blocked or Deferred

- S75 requires a clean Windows installation environment and real NPU/GPU
  evidence; it blocks the end-to-end install/upgrade/uninstall rehearsal and
  Windows certification variants of the certified products.
- S89-002..005 require the private `brainiak-official-plugins` repository,
  registry, deploy key, and signing infrastructure.
- S90 depends on the S89 repo split and the API boundary refactor.
- B-3/model-tier and additional training heads remain deferred until their
  source decisions and data paths are real.

## Sources of Truth

- `Cargo.toml`: workspace and package membership.
- `apps/cli/src/main.rs`: CLI commands and flags.
- `crates/brainiak-api/src/lib.rs`: REST routes and middleware.
- `apps/dashboard/src/App.tsx`: dashboard route composition.
- `apps/dashboard/src/constants/navigation.ts`: visible navigation.
- `scripts/health-check.ps1`: validation gates.
- `scripts/inline-style-baseline.json`: current inline-style ratchet.
- `sprint-planning/sprint-overview.md`: sprint status and execution order.
