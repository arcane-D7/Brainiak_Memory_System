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

### Dashboard component system

The dashboard uses **Tailwind CSS v4 + shadcn/ui** (copy-in primitives, no
third-party component library):

- Primitives: `apps/dashboard/src/components/ui/**` — edit in place, never fork.
- `src/atoms/**`: `BrainakMark` + drop-in delegates (`Button`, `Bdg`,
  `PageHead`, `Pagination`, `EmptyState`, `Icon`) kept for existing pages.
- `src/molecules/**`, `src/organisms/**`: composites and app surfaces.
- **No inline `style={{}}`** for layout/color — use utilities, `cn(...)`, and
  semantic tokens. Enforced by the `INLINE-STYLE` gate
  (`scripts/check-inline-styles.ps1`, allowlist in `scripts/inline-style-baseline.json`).
- Full rules: [docs/dashboard-guide.md](docs/dashboard-guide.md) and
  [docs/tailwind-migration.md](docs/tailwind-migration.md).

### Documentation

Current product documentation lives in `docs/`. Superseded public guides,
dated audits, and internal proposals are preserved under `docs/deprecated/`.
Recent transition audits live in `audits/`; older audit reports and raw test
artifacts live in `audits/deprecated/`. Sprint plans remain historical
execution records and should not be rewritten to describe later code.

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
- Dashboard: React 19, Tailwind v4 + shadcn/ui primitives (`components/ui`), no inline styles (see the component-system section above).
- Desktop: Tauri v2 patterns, state managed via Tauri events/commands.
- Do not invent new crate structure without architectural discussion.

## Do Not Apply These Rules Outside This Repository

These rules are specific to the Brainiak repository. Do not copy them to other projects.

## Versioning

The `build-meta.json` file contains the current version. Update build number with each release.


## Higiene de disco

- Artefactos de build não entram no git. Se aparecerem, é bug de `.gitignore`.
- Script de limpeza deste repo: `pnpm run clean   # ou: node scripts/clean.mjs --dry-run`.
- Nunca apagar `node_modules` de outros projetos, `~/.cargo`, `~/.gradle`, o store do
  pnpm nem `%LOCALAPPDATA%\hermes`.
- A máquina tem limpeza automática diária (`Hermes\DiskHygiene`) e de 4 em 4 horas
  (`Hermes\DiskHygienePostBuild`); não é preciso apagar à mão o `target`/`.next`.
