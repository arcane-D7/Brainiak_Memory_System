# Transition Status — September 24, 2026

## Completed

- **UI system:** S92–S96 complete. Tailwind v4 + shadcn/ui is the single
  styling system; the legacy CSS string is deleted, preflight is enabled, and
  the remaining dynamic/canvas inline-style exceptions sit under the ratchet
  allowlist (current count is whatever `scripts/inline-style-baseline.json`
  reports; it was lowered to 22 in `693ada3`).
- **Internationalization:** S89-001 complete. English is bundled, pt/es load
  through the HTTP backend, shell and manifest `title_i18n` are localized.
- **Training labels:** B-1 and B-2 complete. Triage emits the four
  `EffortClass` labels; `context_profile` is persisted through gateway
  telemetry. B-4 streaming completion telemetry is wired in both SSE routes.
- **Dependency security:** the `vscode-byok-bridge` `js-yaml` high severity and
  `qs` moderate severity advisories were fixed in `704a57f`; npm/pnpm audits are
  clean.

## Remaining Product Work

These are real implementation gaps, not transition blockers:

1. **Persistent session working set:** gateway sessions are JSON-persisted
   best-effort, but the active working set is still in-memory on restart.
2. **Harness adapter:** the dashboard chat transport still needs the complete
   harness SSE/tool-event adapter rather than the current stub path.
3. **Turn lifecycle events:** checkpoints, branch, queue/steer, and resume need
   backend `tool_call_started`, `tool_call_finished`, and
   `checkpoint_created` events from the provider/tool loop.
4. **Autopilot runtime budgets:** policy gates exist, but cost/time/token
   accounting must be enforced by runtime execution, not only policy rules.

## Deferred Architecture

- **B-3/model tier:** `routing_decision` is currently logged but not applied;
  `WorkspacePolicy::default()` is still used instead of loading persisted
  workspace policy. Building a trustworthy `model_tier` label requires an
  explicit routing-tier contract first.
- **Additional training heads:** `needs_memory`, `needs_repo_search`, and
  `needs_vision` require real conditional retrieval/vision paths before labels
  can be emitted. They are intentionally deferred, not forgotten.
- **S90 zero-linkage finale:** blocked on S89's private official-plugin repo
  split and the multi-week API boundary refactor.

## External Validation Required

- **S75:** clean Windows install/upgrade/uninstall validation and real NPU/GPU
  device evidence require a dedicated machine.
- **S89-002..005:** require the private `brainiak-official-plugins` repository,
  registry URL, deploy key, and signing infrastructure.

## Validation

The S96 commit `76bd311` passed the complete workspace health check on
September 24, 2026: 1738 Rust tests, 108 dashboard tests, TSC, Biome, Boundary,
Cargo Audit, pnpm Audit, and the inline-style ratchet (25 baseline). Browser
smoke checks covered the shell, Policy, and Settings in dark and light mode;
API 502 responses were expected because the local gateway was not running.

Historical beta audit documents retain their original snapshot. This file is
now the current transition status source of truth.
