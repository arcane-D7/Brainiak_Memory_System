# Architecture

Brainiak is a local-first Rust workspace with React and Tauri presentation layers.

```mermaid
flowchart TD
    Client["IDE agent or user"] --> CLI["brainiak CLI"]
    Client --> MCP["MCP JSON-RPC"]
    Client --> API["REST API :7747"]
    Client --> UI["Dashboard / Desktop"]
    CLI --> Core["core, policy, auth"]
    MCP --> Index["indexer and retrieval"]
    API --> Storage["storage and memory"]
    UI --> API
    CLI --> Storage
    Index --> Storage
    Gateway["Local AI Gateway :7748"] --> Models["Configured model providers"]
    Gateway --> Policy["secret firewall and policy"]
    Storage --> DB["SQLite auth.db"]
```

## Workspace composition

`cargo metadata --no-deps` currently reports 31 packages:

- `brainiak-cli` and `brainiak-desktop` are the executable application packages.
- The remaining packages provide core types, API, auth, storage, memory, index/retrieval, MCP, gateway, models, policy, sandbox, backup, sync, graph, conversations, agents, subagents, terminal, AST, tech-stack detection, telemetry, search, audit, app service, tool schemas, and benchmarks.

`Cargo.toml` is the authoritative package list. Do not maintain a second hand-written crate count in a release document.

## Runtime surfaces

### CLI

`apps/cli/src/main.rs` owns user-facing commands. It initializes `~/.brainiak`, manages workspace roots, invokes indexing and memory operations, starts the API/MCP/gateway surfaces, and runs diagnostics.

### Index and retrieval

`brainiak-indexer` walks registered roots with Git and `.brainiakignore` support, records file hashes, symbols, imports, tests, and optional embeddings. `brainiak-retrieval` ranks files using lexical, symbol, Git, embedding, and fusion helpers. `brainiak-memory` stores events, episodes, facts, themes, and optional vectors.

### Persistence

`brainiak-storage` owns SQLite access and migrations. The main application database is `~/.brainiak/auth.db`. Workspace indexes and caches are stored beneath `~/.brainiak/workspaces/<id>/`.

### MCP

`brainiak-mcp` exposes JSON-RPC tools over stdio or HTTP. Its registry currently has 34 handlers, of which 25 are public in `tools/list` and 9 are internal. See [MCP tool architecture](architecture/tool-architecture.md).

### REST API

`brainiak-api` exposes the management API at `127.0.0.1:7747` by default. It uses a connection pool, Bearer authentication, CORS, and per-client rate limiting. See [REST API reference](rest-api-reference.md).

### Dashboard and desktop

`apps/dashboard` is a React 19 + Vite SPA with 20 navigation pages. `apps/desktop` packages it with Tauri v2, starts the REST API in-process, enforces a single instance, and keeps the app available through the system tray.

### Gateway

`brainiak-gateway` is an OpenAI-compatible proxy at `127.0.0.1:7748` by default. It supports provider configuration, aliases, request validation, response sanitization, streaming, telemetry, routing, secret redaction, and policy audit data.

## Data flow

1. A workspace is registered with one or more roots.
2. The indexer records metadata and symbols under the workspace state.
3. MCP, REST, or CLI requests resolve the workspace and optionally a project.
4. Retrieval combines index and memory signals within a token budget.
5. Policy and file-boundary checks filter tools, paths, providers, and remote context.
6. Results are returned locally or sent to an explicitly configured model provider.
