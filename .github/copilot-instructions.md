# Repository Instructions

## Health Checks

Before every commit, run the workspace health check script:

```
pwsh -File scripts/health-check.ps1
```

This script runs **all** validation gates across the entire workspace and exits 0 only when ALL pass:

| Gate | What it checks |
|------|---------------|
| CHECK | `cargo check --workspace` — Rust compilation |
| RUST-TEST | `cargo test --workspace` — Rust unit tests |
| CLIPPY | `cargo clippy --workspace -- -D warnings` — Rust lint |
| TSC | `tsc --noEmit` — Dashboard TypeScript type check |
| DASH-TEST | `vitest run` — Dashboard React component tests |
| BIOME | `biome check` — Dashboard lint + format |
| TAURI | `cargo build -p brainiak-desktop` — Desktop UI build (only with `-WithUI`) |

Do NOT commit if the health check fails. Do NOT run the individual commands separately — always use the script.

## Commit Messages

When generating commit messages in Source Control or chat, follow the repository's Conventional Commits rules from `commitlint.config.mjs`.

- Use the format `<type>(optional-scope): <subject>`.
- Allowed types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- Keep the scope lowercase when present.
- Keep the subject concise and descriptive.
- For documentation-only changes, prefer `docs:`.
- For structural changes without behavior changes, prefer `refactor:`.
- Do not generate a commit message without a type and subject.