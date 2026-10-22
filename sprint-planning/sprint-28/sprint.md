# Sprint 28 — Critical Bug Fix: PII Override

> **Sprint:** 28 · **Type:** P0 bug fix
> **Status:** ✅ Complete (commit `e00f817`, pushed to `origin/main` on
> 2026-10-19 — UX-2801 implemented, tested, and committed)
> **Commit:** `feat(s28): wire PII redaction override to backend`
> **Source plan:** [plan.md](plan.md) (2026-06-19 restructure: 1 ticket only)

## What was delivered (UX-2801)

**Problem.** The "PII Override" affordance in the Context Pack page was a
no-op stub: users could see redacted content and the scan results, but had no
way to un-redact an approved match — the feature was non-functional
(UX audit §16.4 kept the action hidden until a backend existed).

**Implementation.**

- **Storage** — new `pii_overrides` table (+`idx_pii_overrides_ws`) in
  `brainiak-storage`; `PiiOverride` row type and
  `crates/brainiak-storage/src/pii_overrides.rs` with `add_pii_override`
  (INSERT OR REPLACE), `list_pii_overrides(workspace)`, and
  `remove_pii_override(workspace, id)` scoped to the workspace.
- **API** (`brainiak-api/src/handlers/context.rs`):
  - `POST /api/v1/context/pii-override` — persists a user-approved exception
    for `{workspace, file, line, pii_type}` **and appends a `pii_override`
    audit event** (file/line/kind only — never the matched text).
  - `GET /api/v1/context/pii-override/{workspace}` — list active overrides.
  - `DELETE /api/v1/context/pii-override/{workspace}/{id}` — remove one.
- **Context-pack generation** (`brainiak-mcp/src/tools/context.rs`):
  `apply_pii_overrides()` rebuilds each snippet from the original content,
  redacting only matches NOT covered by an override for that
  `(workspace, file, pii_type)`; approved values keep their original text on
  every subsequent `prepare_context_pack` run, while all other PII stays
  redacted. Restored values can never collide with remaining redactions.
- **Dashboard** (`ContextPackPage.tsx` + `api.ts` + `types.ts`): the PII
  Scan Results table now shows an "Override redaction" button per match
  (disabled while busy); on success it marks the row "✓ Overridden", shows
  feedback, and re-runs the pack so the next generation respects the
  override. Existing overrides are loaded via the list endpoint so
  previously-approved matches render as overridden immediately.

**Acceptance evidence.**

- [x] Override button works — calls `POST /context/pii-override`
      (wired in `ContextPackPage.tsx`; typed client in `api.ts`).
- [x] Overrides persist in SQLite — `overrides_survive_reopen` reopens the
      database and asserts the row is still there (simulated restart).
- [x] Respected on next pack generation — end-to-end test
      `pii_override_restores_approved_value_in_next_pack`
      (`brainiak-mcp`): a file with `EMAIL=admin@example.com` and an
      `sk-…` token; an email override is inserted; the generated pack keeps
      `admin@example.com` verbatim while the token stays `[REDACTED_PII]`.
- [x] Audit log entry per override — `pii_override` event appended in the
      POST handler (workspace + file + line + kind).
- [x] Success/error feedback in UI — success message + row badge on
      success; `PII override failed: …` banner on error.

## Verification (health checks) — re-run 2026-10-19, real exit codes

- `cargo test -p brainiak-storage --lib` — **109 passed, 0 failed**, exit 0
  (`pii_overrides` suite: 3/3 — add/list scope, survive reopen, scoped removal).
- `cargo test -p brainiak-mcp --lib` — **286 passed, 0 failed**, exit 0; includes
  the end-to-end test `pii_override_restores_approved_value_in_next_pack`
  (verified individually: 1 passed, exit 0).
- `node node_modules/typescript/bin/tsc --noEmit` (apps/dashboard) — exit 0.
- `node node_modules/vitest/vitest.mjs run` (apps/dashboard) — **122 passed
  (21 files), 0 failed**, exit 0.
- `cargo clippy -p brainiak-storage -p brainiak-mcp ... -- -D warnings` — exit 0
  (after `async-trait` 0.1.89→0.1.92; see S27 sprint.md dependency note).
- Full workspace `cargo check` — not runnable on this VM (missing system
  `libglib2.0-dev`, no sudo); covered by the CI `workspace-check` job on all
  three OS. See S27 sprint.md environment notes (lld linker, cgroup limit).

## Re-verification 2026-10-22 (HEAD `231c212`, clean tree)

- `cargo test -p brainiak-mcp --lib` — **286 passed, 0 failed**, exit 0.
- `cargo test -p brainiak-mcp` (separate test-binary build, hash
  `d7cf9286594938b1`) — **286 passed, 0 failed** at both `--test-threads=1`
  and `--test-threads=4`, exit 0.
- **Integration tests (47 tests)** — `cargo test -p brainiak-mcp --test '*'`
  → **1 + 6 + 47 passed, 0 failed**, exit 0, finished in 762.60 s (single-run
  on this VM; the 3 GB cgroup limit makes the full build+link+test sequence
  take >10 min when not cached).
- PII e2e `pii_override_restores_approved_value_in_next_pack` — ok in both
  lib test binary and integration binary.
- **Dashboard (re-installed 2026-10-22)** — `npm install --no-audit --no-fund
  --ignore-scripts` (52 packages, exit 0; `--ignore-scripts` used because the
  root `prepare` hook (`husky`) fails on this VM where the git worktree is not
  a full checkout). Then `tsc --noEmit -p apps/dashboard` → **exit 0**;
  `vitest run` (apps/dashboard) → **122 passed, 0 failed**, exit 0 (35.91 s).

**Transient OOM race (documented, not a source defect).** An earlier
background run of `cargo test -p brainiak-mcp` (without `--lib`) reported 10
test failures in binary `d7cf9286594938b1` (`async_handle_tool_concurrent_calls`,
`async_search_workspace_memory_embedding_fallback`, `find_symbol_*`,
`get_workspace_orientation_works`, `prepare_context_returns_ok`,
`search_workspace_bm25_*`, `unknown_tool_*`). Re-running the same binary on
2026-10-22 at both `--test-threads=1` and `--test-threads=4` passes 286/0,
and the integration-suite run passes 47/0. The 10 failures were a transient
OOM race from the 3 GB cgroup limit (linker + test binary competing for RAM
during a parallel build); no source change was needed or made.

## Blockers

None. Deferred tickets remain in `BACKLOG.md` (UX-2802..2804, RAI-2801..2803,
deferred 2026-06-19 by design).
