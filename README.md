# Brainiak Memory System

Distributed memory system with local AI gateway, MCP tooling, and a
plugin-based desktop dashboard.

This is the **public host repository**: shell, host crates, PDK, ABI docs,
and the community registry config. The official plugin sources live in the
private [`arcane-D7/brainiak-official-plugins`](https://github.com/arcane-D7/brainiak-official-plugins)
repository (S89-002 split) and are consumed via a read-only deploy key.

## Research

Technical reports and papers live in [`docs/papers`](docs/papers). The first paper,
[Opening the S1 Operator](docs/papers/2026-12-02-s1-operator-training-pipeline.md),
documents the training pipeline behind the S1 decision model and the recommendation
to make that pipeline a first-class part of this public repository.

## Repository Layout

```
crates/               → Rust library crates (host + PDK)
apps/                 → cli, dashboard (React 19 + Vite), desktop (Tauri v2),
                        gateway, memory, sandbox
scripts/              → Health check, local CI gate, release, install
docs/                 → Documentation
sprint-planning/      → Sprint overview and plans
tests/                → Workspace-level tests (ci-gates)
```

## Local CI (no GitHub Actions)

All pipelines are local. Every commit passes the full health check before
landing, and each commit is signed with a CI-PASS log:

- `scripts/health-check.ps1` — full gate suite (cargo check/test/clippy,
  boundary, audit, tsc, vitest, oxlint, inline-style).
- `scripts/brainiak-ci-log.sh` — pre-commit gate + post-commit CI-PASS log
  under `.ci-logs/<sha>.json`.
- `tests/ci-gates/` — tests for the local CI gate system itself.

## Official Plugins

The official modules (core-_, domain-_, util-\*, ui-base, settings-core)
moved to the private registry repo. To consume them:

```bash
git clone git@github.com:arcane-D7/brainiak-official-plugins.git
bash scripts/publish-registry.sh   # builds wasm + assembles registry layout
```

## Development

```bash
pwsh -File scripts/health-check.ps1   # full workspace health check
```

See [AGENTS.md](AGENTS.md) for repository rules and
[docs/README.md](docs/README.md) for the documentation index.
