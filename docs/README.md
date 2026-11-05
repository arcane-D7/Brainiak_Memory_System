# Brainiak Documentation

This directory contains the current documentation for the Brainiak Memory System.

## Start here

- [Getting started](getting-started.md) — build, initialize, create a workspace, and connect an MCP client.
- [CLI reference](cli-reference.md) — current commands and important options.
- [REST API reference](rest-api-reference.md) — the Axum management API at `127.0.0.1:7747`.
- [MCP tools](mcp-tools.md) — public tools, transport, authentication, and patch safety.
- [Installing on new PCs](install-smartscreen.md) — SmartScreen/ASR workarounds and code-signing path.
- [Repo split guide](repo-split-guide.md) — how the public host and private official-plugins repos relate, local registry builds, host consumption.
- [External plugin developer guide](external-plugin-dev-guide.md) — PDK workflow, trust tiers, community registry publishing, verification path.
- [Signing readiness checklist](signing-readiness.md) — OSS code-signing prerequisites and current status.
- [Agent self-install prompt](self-install-prompt.md) — copy-paste prompt that makes a coding agent install and configure Brainiak end-to-end.
- [Harness expansion plan](harness-expansion-plan.md) — research + phased plan to evolve Brainiak into a complete agent harness (Context-as-a-Variable, self-improvement, adaptive thinking, Copilot integration).
- [Harness guide](harness.md) — the implemented harness: `brainiak run`, sessions, failure learning, skill library, thinking router, hooks, and the VS Code extension.
- [Current state](current-state.md) — current implementation status, remaining product gaps, and external blockers.
- [Technical decisions](technical-decisions.md) — active architecture and product decisions.
- [Product decomposition plan](product-decomposition-plan.md) — S97–S104 roadmap for independent products, package compatibility, installer, and beta v2 certification.

## Product surfaces

- [Dashboard guide](dashboard-guide.md)
- [Desktop guide](desktop-guide.md)
- [Gateway configuration](configuration-reference.md)
- [Provider templates](provider-templates.md)
- [Backup and restore](backup-and-restore.md)
- [Multi-device sync](sync-guide.md)
- [Subagents](subagent-setup.md)
- [Security model](security-model.md)

## Concepts and architecture

- [Architecture](architecture.md)
- [MCP tool architecture](architecture/tool-architecture.md)
- [Memory engine](memory-engine.md)
- [Retrieval engine](retrieval-engine.md)
- [Standalone services](standalone-services.md)
- [Workspace isolation](workspace-isolation.md)

## Operations

- [Troubleshooting](troubleshooting.md)
- [Documentation status](documentation-status.md)

## Historical material

The [deprecated](deprecated/README.md) directory preserves superseded public
guides, dated audits, and internal proposals. The active `audits/` directory
contains only recent transition audits. Older audit reports and raw test
artifacts live in `audits/deprecated/`. Sprint history remains in
`sprint-planning/` because it is the canonical execution record, not product
documentation.

## Source of truth

Documentation is checked against the implementation in the current checkout. When a contract changes, update the relevant guide and its source code together. The most authoritative implementation surfaces are:

- `Cargo.toml` for workspace members and versions.
- `apps/cli/src/main.rs` for CLI commands and flags.
- `crates/brainiak-api/src/lib.rs` for REST routes and middleware.
- `crates/brainiak-mcp/src/lib.rs` and `crates/brainiak-mcp/src/registry.rs` for MCP registration and schemas.
- `apps/dashboard/src/constants/navigation.ts` and `apps/dashboard/vite.config.ts` for dashboard pages and ports.
- `scripts/health-check.ps1` for repository validation gates.
- `scripts/inline-style-baseline.json` for the current dashboard style ratchet.
