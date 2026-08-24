# Getting Started

This guide matches the current CLI in `apps/cli/src/main.rs`.

## Requirements

- Stable Rust with edition 2024 support.
- Node.js 22+ for the dashboard.
- Git for repository-aware indexing.
- PowerShell 7+ for the repository health script.
- An MCP-capable client if you want IDE integration.

## Build from source

```bash
git clone https://github.com/Freitas-MA/Brainiak_Memory_System.git
cd Brainiak_Memory_System
cargo install --path apps/cli
brainiak -v
```

The repository also contains the React dashboard and Tauri desktop package. See [CONTRIBUTING.md](../CONTRIBUTING.md) for development setup and validation.

## Initialize local state

```bash
brainiak init --password "your-local-password"
```

The default data directory is `~/.brainiak/`. The CLI creates `auth.db`, `global/`, `workspaces/`, `logs/`, and `secrets/`. The password is optional; it can be configured later through the dashboard.

To generate a VS Code-compatible MCP configuration in the current directory:

```bash
brainiak init --create-mcp
```

By default, the generated server command uses the current executable's absolute path. Add `--global-linked` to use `brainiak` from `PATH` instead.

## Create and index a workspace

A workspace must include one or more root paths:

```bash
brainiak workspace create my-project --path /absolute/path/to/project
brainiak workspace list
brainiak workspace status my-project
brainiak index rebuild --workspace my-project
brainiak index status --workspace my-project
```

For a multi-project workspace, add more roots or register project metadata:

```bash
brainiak workspace add-path my-project --path /absolute/path/to/another-project
brainiak project add --workspace my-project --id api --path /absolute/path/to/project
brainiak project list --workspace my-project
```

Indexing respects Git ignore rules and `.brainiakignore` when present. It records file metadata, symbols, imports, tests, and optional embeddings.

## Connect an MCP client

Start the default stdio transport:

```bash
brainiak mcp start
```

Example `.vscode/mcp.json` entry:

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

For HTTP MCP:

```bash
brainiak mcp start --transport http --port 7007 --api-key env:BRAINIAK_MCP_TOKEN
```

Use `BRAINIAK_MCP_TOKEN` for MCP authentication. See [MCP tools](mcp-tools.md).

## Start the API or dashboard

REST API:

```bash
brainiak api --addr 127.0.0.1:7747
brainiak api-key
```

The dashboard command launches the desktop shell, which embeds the dashboard and API. For a browser development session, run the Vite app directly:

```bash
cd apps/dashboard
npm install
npm run dev
```

The Vite server listens on `http://localhost:4173` and proxies `/api` to `http://127.0.0.1:7747`.

## Configure a model provider

Providers stored in SQLite are managed with the CLI:

```bash
brainiak model add \
  --id ollama \
  --kind ollama_http \
  --base-url http://localhost:11434/v1 \
  --default-model qwen2.5-coder:7b
brainiak model list
brainiak model test --id ollama
brainiak model models --id ollama
```

Supported kinds are `open_ai_compatible`, `nvidia_nim`, `open_router`, `ollama_http`, `tgi`, `vllm`, and `custom_http`.

## Memory, context, and backups

```bash
brainiak context prepare --workspace my-project --task "trace the authentication flow"
brainiak context search-memory --workspace my-project --query "authentication"
brainiak memory add-event --workspace my-project --event-type decision --payload "use SQLite WAL"
brainiak memory add-fact --workspace my-project --fact "the API uses Bearer authentication"
brainiak backup run --workspace my-project
brainiak backup list
```

Backup encryption uses the random device key in `~/.brainiak/secrets/backup.key`; see [backup and restore](backup-and-restore.md).

## Verify the installation

```bash
brainiak doctor
brainiak smoke-test
brainiak release-check
```

For repository development, use the unified [health check](../scripts/health-check.ps1) described in [CONTRIBUTING.md](../CONTRIBUTING.md).
