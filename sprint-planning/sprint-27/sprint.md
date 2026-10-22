# Sprint 27 — Critical Blockers: Agent Safety & Data Persistence

> **Sprint:** 27 · **Type:** P0 blocker fix
> **Status:** ✅ Complete (commit `e00f817`, pushed to `origin/main` on
> 2026-10-19 — both tickets implemented, tested, and committed)
> **Commit:** `feat(s27): agent cancellation + HITL approval queue persistence`
> **Source plan:** [plan.md](plan.md) (2026-06-19 restructure: 2 blocker tickets only)

## What was delivered

### UX-2703 — HITL approval queue SQLite persistence (BLOCKER)

**Problem.** The approval queue lived in a process-local
`Mutex<Vec<ApprovalRequest>>` (`lazy_static! APPROVAL_QUEUE`). A server restart,
crash, or upgrade silently dropped every pending approval — the user would
never know an agent was waiting.

**Implementation.**

- New migration `approval_requests` table (+`idx_approval_requests_status`,
  `idx_approval_requests_agent`) in `crates/brainiak-storage/src/lib.rs`.
- New `StoredApprovalRequest` row type and module
  `crates/brainiak-storage/src/approvals.rs` with insert / list-by-status /
  resolve (approve|deny) / get, and `expire_stale_approvals()` that lazily
  flips past-expiry pending rows to `expired` before every pending query.
- `brainiak_agents::set_approval_db_path()` wires the queue to the shared
  `auth.db` at API-server startup (`AppState::new`); when unset the queue
  falls back to the legacy in-memory behaviour (unit tests, runner binary).
- `request_approval` / `get_pending_approvals` / `resolve_approval` read and
  write through SQLite when the path is set — the dashboard endpoints
  automatically serve persisted data.

**Acceptance evidence (tests — 8 in `approvals.rs`, 2 in agents).**

- [x] Mutex replaced with SQLite-backed storage (`approval_storage()` path).
- [x] `approvals_survive_reopen` — pending approvals survive storage reopen
      (simulated restart) with the same id/agent/status.
- [x] `expired_approvals_auto_filtered` + `resolve_expired_fails` — expiry is
      auto-flattened on read and blocks approval of stale rows.
- [x] `migration_is_idempotent` — opening the same DB twice is safe.
- [x] `resolve_approve_and_deny`, `resolve_twice_fails`, `resolve_missing_fails`
      — state machine behaves (approved/denied/expired, no double-resolve).
- [x] Approval queue Dashboard page works unchanged (same handler surface).

### UX-2702 — Agent cancellation (BLOCKER)

**Problem.** Managed agents ran to completion with no user override — a
stuck or misbehaving agent could not be stopped (RAI audit #9).

**Implementation.**

- `brainiak-agents`: `register_agent_run()` creates a per-agent
  `tokio::sync::oneshot` cancellation channel plus run metadata inside a
  global `CANCELLATIONS` registry; an RAII `AgentRunRegistration` deregisters
  on drop so the dashboard never shows stale runs. `cancel_agent()` fires the
  signal (idempotent: unknown/finished agents report `false`, never error)
  and appends an `agent_cancelled` audit event (best-effort write).
- `run_managed_agent_with_cancel()`: the agent step loop races each model
  call against the receiver with `tokio::select! { biased; .. }`; on cancel
  the run stops immediately, records `status = "cancelled"`,
  `error = "agent cancelled by user"`, and a terminal step. All other exits
  now record `status` (`completed`) on `AgentRunResult` — absent/None is
  treated as completed by older readers.
- API: `GET /api/v1/agents/running` and `POST /api/v1/agents/{id}/cancel`
  (`brainiak-api/src/handlers/approvals.rs`); cancel returns
  `{"status":"cancelled"}` for a live run and `{"status":"noop"}` (200) for
  an unknown/finished one.
- Dashboard: `ApprovalQueue.tsx` gained a "Running Agents (n)" panel polled
  alongside approvals, one row per live agent with a "Cancel Agent" button;
  `api.ts` exposes `approvals.running()` / `approvals.cancel()`.

**Acceptance evidence (tests — 5 in agents, 3 in api).**

- [x] Cancel button visible for running agents (Running Agents panel).
- [x] Cancel sets terminal status `cancelled` on the run result.
- [x] Signal fires immediately — `cancel_agent_signals_running_run` asserts
      the receiver resolves within 1s (select! parks on the same channel the
      loop races, so the model call aborts without waiting for the provider).
- [x] `cancel_agent_is_idempotent_for_finished_agent` — finished/unknown
      agents are a 200 no-op, never an error (UI double-clicks harmless);
      `cancel_agent_endpoint_is_idempotent` covers the HTTP surface.
- [x] `cancel_agent` writes an `agent_cancelled` audit event.
- [x] `duplicate_run_of_same_agent_rejected` — a concurrent second run of the
      same agent_id is refused while the first is live.

## Verification (health checks) — re-run 2026-10-19 after `async-trait` 0.1.89→0.1.92 bump (clippy 1.99 `double_must_use` in dependency-injected `#[must_use]`)

Commands and real exit codes (this VM, `CARGO_BUILD_JOBS=1`, Linux aarch64, no `pwsh`):

| Gate | Command | Result |
|---|---|---|
| CHECK (touched crates) | `cargo check -p brainiak-storage -p brainiak-agents -p brainiak-api` | exit 0 |
| RUST-TEST (storage) | `cargo test -p brainiak-storage --lib` | **109 passed, 0 failed** (incl. `approvals` 8, `pii_overrides` 3), exit 0 |
| RUST-TEST (agents) | `cargo test -p brainiak-agents --lib` | **11 passed, 0 failed** (incl. 5 cancellation tests), exit 0 |
| RUST-TEST (api) | `cargo test -p brainiak-api --lib -- --test-threads=1` | **17 passed, 0 failed**, exit 0 |
| RUST-TEST (mcp) | `cargo test -p brainiak-mcp --lib` | **286 passed, 0 failed**, exit 0 |
| CLIPPY (4 crates) | `cargo clippy -p brainiak-storage -p brainiak-agents -p brainiak-api -p brainiak-mcp -- -D warnings` | exit 0 (after dep bump) |
| CLIPPY (workspace, excl. desktop) | `cargo clippy --workspace --exclude brainiak-desktop` | exit 0 (0 errors — after `async-trait` 0.1.92 + `brainiak-terminal` collapsible-if fix) |
| TEST (brainiak-terminal) | `cargo test -p brainiak-terminal` | **26 passed, 0 failed**, exit 0 |
| TSC | `node node_modules/typescript/bin/tsc --noEmit` (apps/dashboard) | exit 0 |
| VITEST | `node node_modules/vitest/vitest.mjs run` (apps/dashboard) | **122 passed (21 files), 0 failed**, exit 0 |
| CHECK (workspace) | `cargo check --workspace` | ❌ VM-only: `glib-sys` build needs system `libglib2.0-dev`; no `sudo` on this VM. Runs in CI (`standalone-build-matrix.yml` workspace-check job) where Linux deps are installed. Not a sprint gap. |
| TAURI gate | `cargo build -p brainiak-desktop` | not run on VM (same glib limitation; covered by CI on all 3 OS) |

**Environment note (documented, not a sprint gap).** The VM's 3 GB cgroup limit OOM-kills GNU `ld` when linking the brainiak-mcp test binary (wasmtime + extism + tree-sitter object set). Fixed by pointing the Linux target at `rust-lld` via a `cc -fuse-ld=lld` wrapper (`.cargo/config.toml` + `~/.local/ldtools/gcc-lld`); linking then completes in ~500 MB. No source changes were required.

**Dependency note.** `cargo update -p async-trait --precise 0.1.92` — async-trait 0.1.89 injected `#[must_use]` on async methods whose `Future` return is already `#[must_use]`, which clippy 1.99 rejects as `double_must_use` under `-D warnings`. 0.1.92 (upstream fix) removes the injection; no other lockfile entries moved.

## Blockers

None — both tickets are complete. Deferred tickets remain in `BACKLOG.md`
(UX-2701/04/05/06, deferred 2026-06-19 by design).
