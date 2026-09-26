# Current State

**As of:** September 26, 2026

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

## Current Validation

The official health check passes all enabled gates: Rust check, 1738 Rust tests,
Clippy, Boundary, Cargo Audit, TypeScript, 108 dashboard tests, Biome,
INLINE-STYLE, and pnpm Audit. BENCH and TAURI are opt-in gates.

## Remaining Product Work

1. Persist the active session working set across gateway restarts.
2. Complete the harness SSE/tool-event adapter used by dashboard chat.
3. Emit real turn lifecycle events for checkpoints, branch, queue/steer, and
   resume.
4. Enforce Autopilot cost, time, and token budgets at runtime.
5. Fix the duplicate legacy route declarations so consolidation redirects are
   actually executed, then add route-contract tests.

## Blocked or Deferred

- S75 requires a clean Windows installation environment and real NPU/GPU
  evidence.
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
