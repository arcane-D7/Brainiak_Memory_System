# Repository Agent Rules — Brainiak Memory System

## Project Type

This is the **Brainiak Memory System** repository — a Rust-based workspace with distributed memory, MCP tooling, and a desktop dashboard.

## Architecture

```
crates/               → Rust library crates (see Cargo.toml for the authoritative package list)
apps/cli/             → CLI binary
apps/dashboard/       → React 19 SPA (Vite 7, TypeScript)
apps/desktop/         → Tauri v2 desktop app
scripts/              → Health check, release, install
sprint-planning/      → Canonical sprint overview and sprint plans (sprint.md; legacy plan.md retained)
docs/                 → Documentation
audits/               → Audit reports
memories/             → Persistent memory store
```

For the current documentation index and tool architecture, see [docs/README.md](docs/README.md) and [docs/architecture/tool-architecture.md](docs/architecture/tool-architecture.md).

## Commands

### Rust Workspace

```bash
# Check compilation
cargo check --workspace

# Run tests
cargo test --workspace

# Lint
cargo clippy --workspace -- -D warnings

# Build desktop
cargo build -p brainiak-desktop
```

### Dashboard (apps/dashboard/)

```bash
cd apps/dashboard
# TypeScript check
npx tsc --noEmit
# Tests
npx vitest run
# Lint/format
npx biome check
```

The Vite development server uses port `4173` and proxies the REST API at `127.0.0.1:7747`.

### Documentation

Current product documentation lives in `docs/`. Superseded public guides are preserved in `docs/deprecated/`. Audit reports, internal proposals, changelogs, and sprint plans remain historical records and should not be rewritten to describe later code.

## Validation — Health Check

Before finishing implementation tasks, run the project health check:

```bash
pwsh -File scripts/health-check.ps1
```

| Gate      | Command                                   | Purpose              |
| --------- | ----------------------------------------- | -------------------- |
| CHECK     | `cargo check --workspace`                 | Rust compilation     |
| RUST-TEST | `cargo test --workspace`                  | Rust tests           |
| CLIPPY    | `cargo clippy --workspace -- -D warnings` | Rust lint            |
| TSC       | `tsc --noEmit`                            | Dashboard TypeScript |
| DASH-TEST | `vitest run`                              | React tests          |
| BIOME     | `biome check`                             | Lint + format        |
| INLINE-STYLE | `scripts/check-inline-styles.ps1`      | No inline styles (S94-001 ratchet) |
| TAURI     | `cargo build -p brainiak-desktop`         | Desktop binary       |

- Exit code 0 = all passed, can commit.
- Exit code 1 = STOP, diagnose and fix before committing.

## Sprint Execution

When the user explicitly requests sprint execution:

- Sprint = main task, each ticket = subtask.
- Run health check before every commit.
- Commit per ticket with Conventional Commits.
- Only mark complete when ALL tickets pass the health check.
- Max 2 parallel Umans subagents. Use DeepSeek V4 Flash for additional parallel tasks.

## Conventional Commits

```
<type>(<scope>): <subject>
```

Allowed types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.

- Subject ≤ 100 characters.
- Include ticket ID for traceability.
- Example: `feat(ux-2601): add policy editor page with CRUD operations`

## Editing Rules

- Rust crates: follow existing module boundaries, re-exports, and crate-level visibility.
- Dashboard: React 19 Server Components where possible, use existing design system.
- Desktop: Tauri v2 patterns, state managed via Tauri events/commands.
- Do not invent new crate structure without architectural discussion.

## Do Not Apply These Rules Outside This Repository

These rules are specific to the Brainiak repository. Do not copy them to other projects.

## Versioning

The `build-meta.json` file contains the current version. Update build number with each release.
