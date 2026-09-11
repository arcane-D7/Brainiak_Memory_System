# Brainiak Memory System

**Local-first context gateway and memory system for coding agents.** Current workspace version: `0.3.0` (build metadata: build `8`, last built `2026-08-26`). The project is experimental; public interfaces and storage schemas may change.

Brainiak indexes local workspaces, records workspace-scoped memory, prepares ranked context packs, applies file and tool policies, and exposes those capabilities through an MCP server, REST API, dashboard, desktop app, and local AI gateway.

## Current surface

| Surface        | Current implementation                                                                                           |
| -------------- | ---------------------------------------------------------------------------------------------------------------- |
| Rust workspace | 31 Cargo packages, including the CLI and Tauri desktop package                                                   |
| Storage        | SQLite at `~/.brainiak/auth.db`, with workspace index and memory data                                            |
| MCP            | JSON-RPC over stdio by default, or HTTP; 25 public tools and 9 internal handlers                                 |
| REST API       | Axum at `127.0.0.1:7747` by default; 62 registered route patterns; Bearer auth except `/health` and `/local-key` |
| Dashboard      | React 19 + Vite; 20 navigation pages; dev server on `4173`                                                       |
| Desktop        | Tauri v2; embeds the API on `127.0.0.1:7747`, tray behavior, single-instance guard                               |
| Gateway        | OpenAI-compatible proxy at `127.0.0.1:7748` by default, with provider routing and secret filtering               |
| Backups        | Local AES-256-GCM + zstd; device key in `~/.brainiak/secrets/backup.key`                                         |
| Sync           | User-owned providers: Supabase, Turso, Neon, PlanetScale, and MongoDB Atlas                                      |

The counts above are a snapshot of the current checkout. The implementation files listed in [docs](docs/README.md) are authoritative when the project changes.

## Quick start

Requirements: stable Rust with edition 2024 support, Node.js 22+, Git, and PowerShell 7+ for the repository health script.

```bash
git clone https://github.com/Freitas-MA/Brainiak_Memory_System.git
cd Brainiak_Memory_System
cargo install --path apps/cli
brainiak init --password "use-a-local-secret"
brainiak workspace create my-project --path /absolute/path/to/project
brainiak index rebuild --workspace my-project
brainiak mcp start
```

`brainiak init --create-mcp` also writes `.vscode/mcp.json` in the current directory. Use `--global-linked` with it to write a PATH-relative `command`; otherwise the generated configuration uses the running executable's absolute path.

For the complete first-run flow, see [docs/getting-started.md](docs/getting-started.md).

## Main commands

```text
init, login, workspace, index, mcp, context, security, subagent,
backup, model, agent, memory, graph, policy, audit, project, profiles,
conversations, skills, search, api, gateway, dashboard, api-key, sync,
doctor, smoke-test, release-check
```

Examples:

```bash
brainiak api --addr 127.0.0.1:7747
brainiak dashboard
brainiak model add --id ollama --kind ollama_http --base-url http://localhost:11434/v1 --default-model qwen2.5-coder:7b
brainiak context prepare --workspace my-project --task "trace authentication startup"
brainiak memory add-fact --workspace my-project --fact "SQLite uses WAL mode" --themes storage
brainiak backup run --workspace my-project
brainiak sync setup --workspace my-project --provider supabase --url https://example.supabase.co --api-key env:SUPABASE_KEY
```

See [docs/cli-reference.md](docs/cli-reference.md) for the current flags and subcommands.

## Interfaces

- [MCP tools](docs/mcp-tools.md) — public tool names, schemas, transports, and patch staging.
- [REST API](docs/rest-api-reference.md) — authentication and route groups.
- [Dashboard](docs/dashboard-guide.md) — development server and API connection.
- [Desktop](docs/desktop-guide.md) — embedded API, tray, and build behavior.
- [Gateway configuration](docs/configuration-reference.md) — YAML providers, aliases, profiles, and policies.

## Security boundaries

- The REST API binds to loopback by default and uses a generated 256-bit Bearer key stored in SQLite. `/api/v1/health` and `/api/v1/local-key` are public; other `/api/` routes require a global or workspace key.
- MCP stdio is unauthenticated unless `BRAINIAK_MCP_TOKEN` is configured. MCP HTTP can use the same environment token or an explicit key; online mode requires authentication.
- File operations reject absolute paths, traversal, and paths outside the workspace root. Sensitive paths are protected by workspace policy.
- Backups use a randomly generated 32-byte device key and AES-256-GCM. The key is not derived with Argon2id; losing `backup.key` makes encrypted backups unrecoverable.
- Remote model providers receive the task content and context selected for a request. Review provider and workspace policy settings before enabling them.
- Native ONNX embedding is an optional feature pack. Its `ort` dependency is distributed under MIT OR Apache-2.0, and `tokenizers` under Apache-2.0; model files retain their own licenses and must be installed only after explicit consent and verification. The default build does not load or download model weights.

Read [SECURITY.md](SECURITY.md) and [docs/security-model.md](docs/security-model.md) before exposing any service beyond localhost.

## Development checks

```powershell
pwsh -File scripts/health-check.ps1
pwsh -File scripts/health-check.ps1 -WithUI
pwsh -File scripts/health-check.ps1 -WithBench
```

The default script runs Rust check, tests, Clippy, dashboard TypeScript, Vitest, and Biome. `-WithUI` adds the Tauri desktop build; `-WithBench` adds workspace benchmarks.

## Documentation

Start at [docs/README.md](docs/README.md). Superseded public guides are preserved in [docs/deprecated/](docs/deprecated/); audits and sprint plans remain historical records in their original directories.

## License

Apache-2.0 — see [LICENSE](LICENSE).
