# Contributing to Brainiak Memory System

**Welcome!** Thank you for your interest in contributing to Brainiak. This guide covers everything you need to know to set up a development environment, write code, run tests, and submit changes.

- [Code of Conduct](#code-of-conduct)
- [Getting Started](#getting-started)
- [Development Environment](#development-environment)
- [Workspace Structure](#workspace-structure)
- [Running Tests](#running-tests)
- [Health Check](#health-check)
- [Code Style](#code-style)
- [Commit Convention](#commit-convention)
- [Pull Request Process](#pull-request-process)
- [Debugging Tips](#debugging-tips)
- [Adding New Tools](#adding-new-tools)

---

## Code of Conduct

Contributions should be respectful, constructive, and made in good faith.

If you encounter unacceptable behavior, please open a [GitHub Issue](https://github.com/Freitas-MA/Brainiak_Memory_System/issues) with the label `conduct`.

---

## Getting Started

### Prerequisites

| Requirement | Minimum Version       | Notes                                      |
| ----------- | --------------------- | ------------------------------------------ |
| Rust        | stable / edition 2024 | Install via [rustup.rs](https://rustup.rs) |
| Node.js     | 22+                   | Required for the Dashboard                 |
| pnpm        | 10+                   | Or npm — see `apps/dashboard/package.json` |
| PowerShell  | 7+                    | Required for the health check script       |
| Git         | any                   | For cloning and version control            |

Verify your toolchain:

```bash
rustc --version    # stable toolchain with edition 2024 support
node --version     # v22.x.x or higher
git --version
pwsh --version    # 7.x or higher
```

### Clone & Build

```bash
git clone https://github.com/Freitas-MA/Brainiak_Memory_System.git
cd Brainiak_Memory_System

# Build the full workspace
cargo build --workspace

# Quick compilation check (faster than full build)
cargo check --workspace
```

> The workspace package list is maintained in `Cargo.toml`; use `cargo metadata --no-deps` for the current count.

---

## Development Environment

### Environment Variables

Copy the example environment file and customise it:

```bash
cp .env.example .env
```

Key variables in `.env`:

| Variable                 | Purpose                                                   |
| ------------------------ | --------------------------------------------------------- |
| `RUST_LOG`               | Logging level (`trace`, `debug`, `info`, `warn`, `error`) |
| `BRAINIAK_MCP_TOKEN`     | Token for MCP server authentication                       |
| `BRAINIAK_GATEWAY_TOKEN` | Token for Gateway API authentication                      |
| `BRAINIAK_MODE`          | Auth mode — `local` (default) or `online`                 |

See `.env.example` for the full list with documentation.

### IDE Recommendations

**VS Code** is the primary development environment. Install these extensions:

- **rust-analyzer** — Rust language support (type hints, goto-definition, inlay hints)
- **Tauri** — Tauri v2 extension for desktop app development
- **Biome** — Lint + format for the dashboard (JS/TS/CSS)
- **Even Better TOML** — TOML syntax highlighting for `Cargo.toml`
- **GitLens** — Git blame, history, and code lens
- **CodeLLDB** — Debugger for Rust code

Other supported IDEs:

- **Cursor** — works with the MCP stdio configuration
- **Claude Code** — CLI-based agent with MCP support
- **Cline** — VS Code extension with MCP integration
- **IntelliJ / CLion** — with the Rust plugin

---

## Workspace Structure

```
brainiak/
├── apps/
│   ├── cli/                # CLI binary (entry point)
│   ├── dashboard/          # React 19 SPA (Vite 7, TypeScript)
│   └── desktop/            # Tauri v2 desktop application
├── crates/                 # Rust library crates
│   ├── brainiak-core/      # Core types, traits, and primitives
│   ├── brainiak-api/       # REST API (Axum)
│   ├── brainiak-mcp/       # MCP server (tools, prompts, resources)
│   ├── brainiak-gateway/   # Gateway service with tool registry
│   ├── brainiak-auth/      # Authentication & token management
│   ├── brainiak-policy/    # Policy engine
│   ├── brainiak-sandbox/   # Sandboxed code execution
│   ├── brainiak-indexer/   # Code indexer (BM25 + embeddings)
│   ├── brainiak-memory/    # Memory store (events, decisions)
│   ├── brainiak-retrieval/ # Retrieval & re-ranking
│   ├── brainiak-storage/   # Database and storage layer
│   ├── brainiak-search/    # Full-text and semantic search
│   ├── brainiak-conversations/ # Chat and conversation history
│   ├── brainiak-git/       # Git repository integration
│   ├── brainiak-telemetry/ # Metrics, tracing, and observability
│   ├── brainiak-bitnet/    # Binary neural network support
│   ├── brainiak-models/    # LLM provider abstraction
│   ├── brainiak-backup/    # Backup & restore
│   ├── brainiak-sync/      # Cross-device synchronisation
│   ├── brainiak-audit/     # Audit trail & logging
│   ├── brainiak-subagents/ # Multi-agent orchestration
│   ├── brainiak-graph/     # Knowledge graph
│   ├── brainiak-agents/    # Agent definitions & lifecycle
│   ├── brainiak-techstack/ # Tech-stack detection
│   ├── brainiak-ast/       # Abstract Syntax Tree parsing
│   ├── brainiak-bench/     # Benchmarking harness
│   ├── brainiak-terminal/  # Terminal interaction
│   └── ...                 # See Cargo.toml for the complete list
├── scripts/                # Health check, release, and build scripts
├── docs/                   # Documentation and architecture guides
├── sprint-planning/        # Sprint plans (sprint-N/plan.md)
├── audits/                 # Security and architecture audit reports
├── memories/               # Persistent memory store data
├── .github/                # CI workflows, issue templates, instructions
├── Cargo.toml              # Workspace manifest
└── CONTRIBUTING.md         # This file
```

> The crate count grows with each sprint. Check `Cargo.toml` members for the current list.

### Key Architectural Files

| File                                     | Purpose                                         |
| ---------------------------------------- | ----------------------------------------------- |
| `AGENTS.md`                              | Repository agent rules for AI coding assistants |
| `.github/copilot-instructions.md`        | GitHub Copilot configuration                    |
| `commitlint.config.mjs`                  | Commit linting rules (Conventional Commits)     |
| `.env.example`                           | Environment variable reference                  |
| `docs/README.md`                         | Current documentation index                     |
| `docs/architecture/tool-architecture.md` | MCP and gateway tool architecture               |

---

## Running Tests

### Full Workspace

```bash
# Run ALL Rust tests across every crate
cargo test --workspace
```

### Single Crate

```bash
# Run tests for a specific crate
cargo test -p brainiak-storage
cargo test -p brainiak-mcp
cargo test -p brainiak-gateway
```

### Dashboard Tests

```bash
cd apps/dashboard
npx vitest run          # Run all tests
npx vitest --watch      # Watch mode for development
```

### TypeScript Type Check

```bash
cd apps/dashboard
npx tsc --noEmit
```

### Quick Verification (Single Gate)

```bash
cargo check --workspace          # Compilation only (fast)
cargo clippy --workspace -- -D warnings   # Lint only
```

### Health Check (Recommended)

Always use the unified health check script before committing:

```bash
pwsh -File scripts/health-check.ps1

# Include desktop UI build (requires Tauri SDK)
pwsh -File scripts/health-check.ps1 -WithUI

# Include benchmarks
pwsh -File scripts/health-check.ps1 -WithBench
```

---

## Health Check

The `scripts/health-check.ps1` script is the **gatekeeper** for all commits. It runs 7 validation gates and exits with code `0` **only** when every gate passes.

### The 7 Gates

| #   | Gate        | Command                                   | What It Checks                         |
| --- | ----------- | ----------------------------------------- | -------------------------------------- |
| 1   | `CHECK`     | `cargo check --workspace`                 | Rust compilation (all crates)          |
| 2   | `RUST-TEST` | `cargo test --workspace`                  | Rust unit + integration tests          |
| 3   | `CLIPPY`    | `cargo clippy --workspace -- -D warnings` | Rust lint (deny all warnings)          |
| 4   | `TSC`       | `tsc --noEmit`                            | Dashboard TypeScript type safety       |
| 5   | `DASH-TEST` | `vitest run`                              | Dashboard React component tests        |
| 6   | `BIOME`     | `biome check`                             | Dashboard lint + format (JS/TS/CSS)    |
| 7   | `TAURI`     | `cargo build -p brainiak-desktop`         | Desktop UI build (only with `-WithUI`) |

### Rules

- **Always** run `pwsh -File scripts/health-check.ps1` before every commit.
- **Do not** run the individual commands separately — the script handles ordering and reporting.
- **Do not commit** if the health check fails (exit code ≠ 0).
- If a gate fails, diagnose the issue, fix it, and re-run the health check.

### What Happens on Failure

The script prints which gate(s) failed with error output. Common causes:

- `CHECK` → type errors, missing imports, feature flag mismatches
- `CLIPPY` → style violations, unused variables, unnecessary casts
- `TSC` → TypeScript type errors in dashboard components
- `BIOME` → lint or formatting violations in dashboard code
- `DASH-TEST` → failing React component tests

---

## Code Style

### Rust

- **Formatting:** `cargo fmt` — always run before committing
- **Linting:** `cargo clippy --workspace -- -D warnings` — no warnings allowed
- **Edition:** 2024 (set in workspace `Cargo.toml`)
- **Naming:**
  - `snake_case` for functions, methods, modules, variables
  - `PascalCase` for types, traits, enums
  - `SCREAMING_SNAKE_CASE` for constants
  - `m_` prefix for module-level statics where appropriate
- **Error handling:** Use `anyhow::Result` for application code; `thiserror` for library crates
- **Async:** `tokio` runtime; prefer `async fn` over manual future combinators
- **Unsafe:** Minimise `unsafe` blocks; document safety invariants when required

```rust
// Example — follow this pattern
use anyhow::Result;

/// Returns the number of active memory events for a given workspace.
pub async fn count_active_events(workspace_id: &str) -> Result<u64> {
    // ...
}
```

### Dashboard (TypeScript / React)

- **Formatting & linting:** `npx biome check` — enforces consistent style
- **Framework:** React 19 with Server Components where possible
- **Build tool:** Vite 7
- **Testing:** Vitest with React Testing Library
- **Naming:**
  - `camelCase` for variables, functions, hooks
  - `PascalCase` for components and types
  - `kebab-case` for file names

```tsx
// Example — follow this pattern
export function MemoryEventList({ events }: { events: MemoryEvent[] }) {
  return (
    <ul>
      {events.map((event) => (
        <li key={event.id}>{event.title}</li>
      ))}
    </ul>
  );
}
```

### Design System

The dashboard uses a custom design system defined in `apps/dashboard/src/design-system/`. When adding new UI components:

- Reuse existing tokens (colours, spacing, typography) from the theme
- Follow established component patterns (see existing `Card`, `Button`, `Table` implementations)
- Prefer composition over inheritance

---

## Commit Convention

This repository enforces **Conventional Commits** via `commitlint.config.mjs`.

### Format

```
<type>(<scope>): <subject>
```

### Allowed Types

| Type       | Usage                                                             |
| ---------- | ----------------------------------------------------------------- |
| `feat`     | A new feature                                                     |
| `fix`      | A bug fix                                                         |
| `docs`     | Documentation-only changes                                        |
| `style`    | Code style changes (formatting, whitespace) — no behaviour change |
| `refactor` | Code restructuring — no behaviour change                          |
| `perf`     | Performance improvements                                          |
| `test`     | Adding or updating tests                                          |
| `build`    | Build system or dependency changes                                |
| `ci`       | CI/CD configuration changes                                       |
| `chore`    | Maintenance tasks, tooling                                        |
| `revert`   | Reverting a previous commit                                       |

### Scope

The scope should be a crate name, app name, or area:

- `core`, `mcp`, `gateway`, `storage`, `api`, `auth`, `cli`
- `dashboard`, `desktop`
- `ci`, `docs`, `scripts`

### Subject

- ≤ 100 characters
- Imperative mood ("add", "fix", "remove", not "added", "fixed", "removed")
- Include ticket ID for traceability

### Examples

```
feat(storage): add WAL mode support for concurrent reads (ux-3201)
fix(mcp): handle null tool result in prepare_context_pack (ux-4012)
docs(api): document workspace CRUD endpoints (ux-5501)
refactor(core): extract embedding logic into separate module
test(gateway): add integration tests for tool registry
ci: parallelise health check gates in GitHub Actions
```

> For documentation-only changes, use `docs:` without a ticket ID if none exists.

---

## Pull Request Process

### 1. Branch Naming

```
feat/ux-XXXX-description
fix/ux-XXXX-description
docs/ux-XXXX-description
refactor/ux-XXXX-description
```

Examples: `feat/ux-5505-contributing-guide`, `fix/ux-4012-null-tool-result`

### 2. Before You Open

- [ ] Run the health check: `pwsh -File scripts/health-check.ps1`
- [ ] All 7 gates pass (exit code 0)
- [ ] Code is formatted: `cargo fmt` (Rust) + `npx biome check` (dashboard)
- [ ] Commit messages follow Conventional Commits format
- [ ] Tests cover the new behaviour (or existing tests still pass)
- [ ] Documentation is updated if the public API changed

### 3. Open the PR

- Title follows the same Conventional Commits format as commit messages
- Description should explain:
  - **What** the change does
  - **Why** it's needed (reference ticket: `Closes UX-XXXX`)
  - **How** it's implemented (high-level approach)
  - **Testing** performed (manual or automated)
- Add labels: `feat`, `fix`, `docs`, etc.
- Request at least one reviewer from the maintainers list

### 4. Review Process

1. Reviewer(s) provide feedback or approve
2. Address all review comments
3. Re-run the health check after each revision
4. Maintainer performs **squash merge** into `main`
5. Squash commit message is the PR title

### 5. After Merge

- Delete the feature branch
- The ticket is automatically closed if the PR description included `Closes UX-XXXX`

---

## Debugging Tips

### Rust Logging

Set the `RUST_LOG` environment variable to control verbosity:

```bash
# Debug level across all crates
RUST_LOG=debug cargo run -- <args>

# Per-crate filtering
RUST_LOG=brainiak_mcp=debug,brainiak_gateway=info cargo run -- <args>

# Trace level for deep debugging
RUST_LOG=trace cargo run -- <args>
```

### MCP Inspector

Test MCP server tools without an IDE:

```bash
# Install the inspector
npx @modelcontextprotocol/inspector

# Run against the Brainiak MCP server
brainiak mcp start | npx @modelcontextprotocol/inspector
```

### Dashboard Dev Server

```bash
cd apps/dashboard
npm run dev
```

Opens at `http://localhost:4173` with hot-reload and proxies the API to `127.0.0.1:7747`.

### Desktop App

```bash
# Windows — full build + run
.\scripts\BuildAndRun.ps1

# Linux / macOS
./scripts/build-and-run.sh
```

### Common Issues

| Symptom                                | Likely Cause                                   | Quick Fix                                            |
| -------------------------------------- | ---------------------------------------------- | ---------------------------------------------------- |
| `cargo check` fails on unrelated crate | Feature flags or workspace dependency mismatch | `cargo clean && cargo check --workspace`             |
| `biome check` fails                    | Dashboard formatting violation                 | `npx biome format --write apps/dashboard/src`        |
| MCP server won't start                 | Binary, configuration, or stale process issue  | Run `brainiak mcp start` directly and inspect stderr |
| Dashboard build fails                  | Node.js version < 22                           | `nvm use 22` or upgrade Node.js                      |
| Health check TAURI gate fails          | Tauri SDK not installed                        | Run without `-WithUI`, or install Tauri CLI          |

---

## Adding New Tools

The Brainiak system has two tool registries — one in the MCP crate (used by AI agents via the MCP protocol) and one in the Gateway crate (used by REST API consumers). Both follow the same registration pattern.

### MCP Tools (`crates/brainiak-mcp/src/tools/`)

Each MCP tool is a Rust module in this directory. The current public/internal inventory is documented in [docs/mcp-tools.md](docs/mcp-tools.md) and generated from `build_registry()`.

```
audit.rs          # Audit event queries
backup.rs         # Backup and restore operations
context.rs        # Context pack preparation
conversations.rs  # Conversation history management
files.rs          # File system operations
git.rs            # Git repository integration
memory.rs         # Memory events (add, search, list)
search.rs         # Full-text and semantic search
skeletonize.rs    # Codebase skeleton generation
tasks.rs          # Task management (create, update, complete)
terminal.rs       # Terminal command execution
```

To add a new MCP tool:

1. Create a new file in `crates/brainiak-mcp/src/tools/` (e.g., `my_tool.rs`)
2. Define the input struct with `#[derive(Deserialize, Serialize)]` and `#[schemars::JsonSchema]`
3. Implement the handler function with signature `async fn handle_my_tool(args: MyToolArgs) -> Result<Value, McpError>`
4. Register the tool in `mod.rs` (add `pub mod my_tool;` and invoke `register_tool` in the init function)

```rust
// Example — crates/brainiak-mcp/src/tools/my_tool.rs
use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct MyToolArgs {
    /// Human-readable description of this argument
    pub query: String,

    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize { 10 }

pub async fn handle_my_tool(args: MyToolArgs) -> Result<serde_json::Value, anyhow::Error> {
    // ... implementation ...
    Ok(serde_json::json!({ "result": "success" }))
}
```

### Gateway Tools (`crates/brainiak-gateway/src/tools/`)

The Gateway registry mirrors the MCP registry for REST access. Current files:

```
mod.rs                # Tool module root & registry
registry.rs           # Tool registration dispatch
production_registry.rs # Production-ready tool bindings
profiles.rs           # User profile tools
executor.rs           # Tool execution engine
diff_parser.rs        # Diff parsing utilities
validation.rs         # Input validation helpers
```

To add a new Gateway tool:

1. Add a handler function in the appropriate file (or create a new file)
2. Register it in `registry.rs` by calling `register_tool()` with the tool's name, description, input schema, and handler function
3. Add integration tests in `tests/` for the Gateway crate

### Tool Schema Format

All tools share a common JSON Schema format:

```json
{
  "name": "my_tool",
  "description": "What this tool does — be concise but complete.",
  "inputSchema": {
    "type": "object",
    "properties": {
      "query": {
        "type": "string",
        "description": "The search query to execute"
      },
      "limit": {
        "type": "integer",
        "description": "Maximum number of results to return",
        "default": 10
      }
    },
    "required": ["query"]
  }
}
```

Both registries follow the same schema — you register tool metadata once, and it becomes callable via MCP stdio or Gateway REST endpoints.

---

## Need Help?

- **Issues:** [github.com/Freitas-MA/Brainiak_Memory_System/issues](https://github.com/Freitas-MA/Brainiak_Memory_System/issues)
- **Discussions:** [github.com/Freitas-MA/Brainiak_Memory_System/discussions](https://github.com/Freitas-MA/Brainiak_Memory_System/discussions)
- **Sprint Board:** See `sprint-planning/` for the current sprint's plan and backlog

Happy coding! 🧠
