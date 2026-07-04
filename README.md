# Brainiak Memory System

*Last updated: 2026-06-19*

> **Public Alpha — v0.3.0**  
> Local-first. Experimental. Not yet stable.

Brainiak is a local-first MCP context gateway that indexes codebases, builds workspace-scoped memory, enforces security policies, and prepares compact context packs for coding agents.

It sits between your IDE agents, local repositories, local memory, remote models, backup providers, and command execution — making coding agents cheaper, safer, and more context-aware.

---

## What is Brainiak?

```
Expensive models should not blindly explore your machine.

Brainiak locally understands:
  - where files are
  - what symbols exist
  - what decisions were made before
  - what commands are safe
  - which workspace is active
  - what context is sufficient

Then it provides compact, policy-safe context to external or local agents.
```

Core positioning: **Local context. Safer tools. Cheaper agents.**

---

## Current Status

| Area | Status |
|------|--------|
| Release | **Public Alpha (v0.3.0)** |
| Storage | Local SQLite only (stable) |
| MCP server | stdio JSON-RPC 2.0 (stable) — **36 tools** ([docs](docs/mcp-tools.md), [tool architecture](docs/architecture/tool-architecture.md)) |
| REST API | Axum, Bearer auth, ~35 endpoints (stable) |
| Dashboard | React SPA, 15 pages (alpha quality) |
| Desktop | Tauri v2, single-instance, system tray (alpha) |
| Managed agents | 6 profiles, tool-loop (experimental) |
| Backup | Local AES-GCM encrypted (stable) |
| Sync | 5 sync providers implemented |
| Local AI Gateway | OpenAI-compatible proxy, 5 adapters, secret firewall (alpha) |
| BitNet local model | Heuristic stub, flag-controlled |

---

## Features

- **Local SQLite memory** — workspace-scoped episodes, facts, themes, and knowledge graph
- **MCP stdio server** — 36 tools, JSON-RPC 2.0 (LSP Content-Length framing)
- **Workspace indexing** — incremental scanner, `.brainiakignore`, git awareness, file hash cache
- **Context pack generation** — hybrid BM25 + cosine + RRF retrieval, token budget, sensitivity filter
- **Workspace memory search** — lexical + semantic search across recorded decisions
- **Knowledge graph** — themes, episodes, relationships stored in SQLite
- **Model provider registry** — SQLite-backed; supports Ollama, OpenAI-compatible, NVIDIA NIM, OpenRouter, TGI, vLLM, custom HTTP
- **Local AI Gateway** — OpenAI-compatible local proxy (`brainiak-gateway`) with 5 provider adapters, model aliases, secret firewall, and policy audit logging
- **REST API** — ~35 endpoints covering workspaces, memory, context, providers, backup, graph, audit, conversations, skills, settings
- **Dashboard** — React management UI with workspace, memory, graph, providers, backup, conversations, skills, settings pages
- **Encrypted local backups** — manifest-based, AES-256-GCM encrypted with Argon2id key derivation
- **Multi-device sync** — 5 sync providers (S3, GCS, Azure, R2, Supabase)
- **Tauri desktop app** — native Windows/macOS/Linux desktop with system tray
- **`brainiak doctor`** — installation health check
- **`brainiak smoke-test`** — end-to-end functional test
- **`brainiak release-check`** — pre-release validation

---

## Architecture Overview

```
┌─────────────────────────────────────────────────────┐
│  IDE agents (Copilot, Claude Code, Cursor, Cline)   │
└────────────────────┬────────────────────────────────┘
                     │ MCP stdio (JSON-RPC 2.0)
                     ▼
┌─────────────────────────────────────────────────────┐
│  brainiak mcp start   (36 tools)                     │
├─────────────────────────────────────────────────────┤
│  brainiak api         (REST :7747, Bearer token)    │
│  brainiak dashboard   (React UI, proxy via API)     │
└──────────────┬──────────────────────────────────────┘
               │
    ┌──────────▼───────────┐
    │  SQLite (~/.brainiak/ │
    │    auth.db)           │
    │  Workspace index      │
    │  Memory episodes      │
    │  Knowledge graph      │
    │  Model providers      │
    │  Subagent profiles    │
    │  Audit log            │
    └──────────────────────┘
```

Key components:

| Component | Description |
|-----------|-------------|
| CLI (`brainiak`) | All operations: init, workspaces, index, context, MCP, API, backup, agents, subagents, sync, skills, audit |
| MCP server | stdio JSON-RPC, 36 tools exposed to IDE agents ([docs](docs/mcp-tools.md)) |
| REST API | Axum, Bearer token, per-IP rate limiting, CORS |
| Dashboard | Single-file React app (~5000 lines), connects to REST API via proxy |
| Desktop (Tauri) | Embeds API server + WebView, tray icon, single-instance guard |
| SQLite storage | WAL mode, all data in `~/.brainiak/auth.db` |
| Model providers | Pluggable HTTP adapters (Ollama, OpenAI-compatible, etc.) |
| Backup | AES-GCM encrypted manifests, local backup dir |
| Memory retrieval | BM25 + cosine + RRF hybrid search with optional embeddings |
| Graph | Nodes/edges stored in SQLite, queried by workspace; 2D Canvas visualisation |

---

## Requirements

| Requirement | Version |
|-------------|---------|
| Rust | stable (1.83+, edition 2024) |
| Node.js | 22+ |
| pnpm | 10+ |
| Git | Any recent version |

**Supported operating systems:** Linux, macOS, Windows (x86_64)

---

## Installation

```bash
# From source (current only option — no binary releases yet for alpha)
git clone https://github.com/Freitas-MA/Brainiak_Memory_System.git
cd Brainiak_Memory_System
cargo install --path apps/cli
```

Verify:

```bash
brainiak -v           # Release version (e.g., brainiak 0.1.0)
brainiak -v --dev     # Dev version (e.g., brainiak 0.1.0+dev.5  (built 2026-06-01))
```

---

## First Setup

```bash
brainiak init --password "your-secure-password"
```

This creates `~/.brainiak/` with the database, secrets directory, and config.

---

## Create a Workspace

```bash
brainiak workspace create my-app --path /absolute/path/to/project
```

List workspaces:

```bash
brainiak workspace list
```

---

## Index a Workspace

```bash
brainiak index rebuild --workspace my-app
```

Check status:

```bash
brainiak index status --workspace my-app
```

---

## Run Health Checks

```bash
# Installation and connectivity check
brainiak doctor

# End-to-end functional test (storage, memory, MCP tools)
brainiak smoke-test

# Pre-release validation
brainiak release-check
```

---

## Use with MCP-Compatible IDEs

Brainiak generates a `.vscode/mcp.json` during `brainiak init` for VS Code + GitHub Copilot.

**Start the MCP server:**

```bash
brainiak mcp start
```

The server communicates over stdio using JSON-RPC 2.0 with LSP Content-Length framing.

**Tools exposed (36):**

See [`docs/mcp-tools.md`](docs/mcp-tools.md) for full input and output schemas, and [`docs/architecture/tool-architecture.md`](docs/architecture/tool-architecture.md) for the dual-registry architecture.

Example `.vscode/mcp.json`:

```json
{
  "servers": {
    "brainiak": {
      "type": "stdio",
      "command": "brainiak",
      "args": ["mcp", "start"]
    }
  }
}
```

---

## Run the REST API

```bash
brainiak api --addr 127.0.0.1:7747
```

Get the Bearer token for the dashboard or curl:

```bash
brainiak api-key
```

Example request:

```bash
curl -H "Authorization: Bearer <key>" http://127.0.0.1:7747/api/v1/workspaces
```

**Key endpoints:**

| Method | Endpoint | Description |
|--------|----------|-------------|
| `GET` | `/api/v1/health` | Health check |
| `GET` | `/api/v1/version` | Build and release info |
| `GET` | `/api/v1/local-key` | Bootstrap API key |
| `GET/POST` | `/api/v1/workspaces` | List / create workspaces |
| `GET/DELETE` | `/api/v1/workspaces/:id` | Get / delete a workspace |
| `GET/POST` | `/api/v1/providers` | List / add model providers |
| `GET` | `/api/v1/providers/:id` | Get a provider |
| `GET` | `/api/v1/providers/:id/test` | Test provider connectivity |
| `GET` | `/api/v1/providers/:id/models` | List models from provider |
| `POST` | `/api/v1/context/prepare` | Prepare context pack |
| `GET` | `/api/v1/context/orientation/:id` | Workspace orientation |
| `GET` | `/api/v1/graph/:id` | Knowledge graph |
| `GET` | `/api/v1/audit` | Audit events |
| `POST` | `/api/v1/backup/run` | Create backup |
| `GET` | `/api/v1/backup/:id/list` | List backups |
| `POST` | `/api/v1/backup/:id/restore` | Restore backup |

## Learn More

- [`docs/cli-reference.md`](docs/cli-reference.md) — Full CLI and REST API reference
- [`docs/rest-api-reference.md`](docs/rest-api-reference.md) — Complete REST API endpoint reference
- [`docs/dashboard-guide.md`](docs/dashboard-guide.md) — Dashboard user guide
- [`docs/desktop-guide.md`](docs/desktop-guide.md) — Desktop app user guide
- [`docs/sync-guide.md`](docs/sync-guide.md) — Multi-device sync setup
- [`docs/troubleshooting.md`](docs/troubleshooting.md) — Common issue diagnosis
- [`docs/configuration-reference.md`](docs/configuration-reference.md) — Config file and env var reference
- [`docs/architecture.md`](docs/architecture.md) — System architecture documentation
- [`docs/architecture/tool-architecture.md`](docs/architecture/tool-architecture.md) — Dual-registry tool architecture
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — Development and contribution guide

---

## Run the Dashboard

```bash
# Start API + dashboard server
brainiak dashboard
```

The dashboard connects to the API automatically via a proxy.

Enter your API key (from `brainiak api-key`) if prompted.

**Production build:**

```bash
pnpm --dir apps/dashboard run build
```

---

## Configure a Model Provider

Providers are stored in SQLite. Add them with the CLI or through the dashboard.

**Ollama (local):**

```bash
brainiak model add \
  --id ollama \
  --kind ollama_http \
  --base-url http://localhost:11434/v1 \
  --default-model qwen2.5-coder:7b
```

**OpenAI-compatible:**

```bash
brainiak model add \
  --id openai \
  --kind open_ai_compatible \
  --base-url https://api.openai.com/v1 \
  --api-key-env OPENAI_API_KEY \
  --default-model gpt-4o-mini
```

**NVIDIA NIM:**

```bash
brainiak model add \
  --id nim \
  --kind nvidia_nim \
  --base-url https://integrate.api.nvidia.com/v1 \
  --api-key-env NVIDIA_API_KEY \
  --default-model meta/llama-3.1-8b-instruct
```

**OpenRouter:**

```bash
brainiak model add \
  --id openrouter \
  --kind open_router \
  --base-url https://openrouter.ai/api/v1 \
  --api-key-env OPENROUTER_API_KEY \
  --default-model anthropic/claude-3.5-sonnet
```

List providers:

```bash
brainiak model list
```

Test connectivity:

```bash
brainiak model test --id ollama
```

List available models:

```bash
brainiak model models --id ollama
```

**Supported kind values:** `open_ai_compatible`, `nvidia_nim`, `open_router`, `ollama_http`, `tgi`, `vllm`, `custom_http`

---

## Memory and Embeddings

Brainiak records task episodes and decisions in workspace-scoped memory.

Search recorded memory:

```bash
brainiak context search-memory --workspace my-app --query "authentication flow"
```

**Embeddings:** Optional. Configure an embedding-capable provider and Brainiak will use cosine similarity for semantic search. Without embeddings, BM25 lexical search is used as fallback — the system works either way.

---

## Backup and Restore

```bash
# Run a backup for a workspace
brainiak backup run --workspace my-app

# List available backups
brainiak backup list --workspace my-app

# Restore (interactive)
brainiak backup restore --workspace my-app
```

Backups are AES-GCM encrypted using a device key stored at `~/.brainiak/secrets/backup.key`. Keep this key safe — it is required for restore.

---

## Security Model

- **Local-first:** all data stored in `~/.brainiak/` on your machine
- **API Bearer token:** single token generated on first start, required for all non-health API endpoints
- **Sensitive path filtering:** `.env`, `.ssh`, private key files excluded from context packs by default
- **Backup encryption:** AES-GCM with a local device key; plaintext never leaves your machine
- **Per-IP rate limiting:** 100 requests/minute on the REST API
- **Audit log:** all tool calls and policy decisions are recorded in SQLite
- **Online provider risks:** when using remote model providers, your task descriptions and retrieved code snippets are sent to external APIs — configure with care

**See [SECURITY.md](SECURITY.md) for the full security model.**

---

## Current Limitations

- **Alpha quality** — APIs and storage schema may change between releases
- **Managed agents are experimental** — do not use for production tasks
- **Dashboard is minimal** — basic functionality only; not a polished UI
- **No binary releases yet** — install from source only
- **No automatic installer** — manual `cargo install` required
- **BitNet local micro-agent** — scaffold only, not functional in this release
- **Cloud/online backup** — available in v0.3.0 via 5 sync providers (Supabase, Turso, Neon, PlanetScale, Mongo Atlas); local AES-GCM backup remains available
- **No team/multi-user mode** — single-user local only
- **Embeddings require a provider** — no built-in embedding model

---

## Troubleshooting

**API returns 401 Unauthorized**

```bash
# Get or regenerate your API key
brainiak api-key
```

**Dashboard cannot connect to API**

1. Ensure `brainiak api` is running: `brainiak api --addr 127.0.0.1:7747`
2. Open the dashboard and enter the key from `brainiak api-key`
3. Check CORS: dashboard must be on port 4173 or 5173

**MCP not detected by IDE**

1. Check `.vscode/mcp.json` exists (regenerate with `brainiak init`)
2. Ensure `brainiak` is in PATH: `brainiak --version`
3. Restart the IDE / reload the window

**Provider not found**

```bash
brainiak model list                          # list registered providers
brainiak model add --id <id> --kind <kind> --base-url <url> ...
```

**Index missing**

```bash
brainiak index rebuild --workspace <id>
```

**Permission errors on Linux/macOS**

```bash
chmod 700 ~/.brainiak/secrets/
```

**Run full health check**

```bash
brainiak doctor
brainiak smoke-test
brainiak release-check
```

---

## Development

```bash
# Run all checks (must pass before any commit)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release

# Dashboard
pnpm install --frozen-lockfile
pnpm --dir apps/dashboard exec tsc --noEmit
pnpm --dir apps/dashboard run build
```

CI runs automatically on every push to `main` and on pull requests.

---

## CI Status

[![CI](https://github.com/Freitas-MA/Brainiak_Memory_System/actions/workflows/ci.yml/badge.svg)](https://github.com/Freitas-MA/Brainiak_Memory_System/actions/workflows/ci.yml)

---

## License

Apache-2.0 — see [LICENSE](LICENSE)
