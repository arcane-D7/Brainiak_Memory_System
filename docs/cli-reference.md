# CLI Reference

The CLI is defined by `apps/cli/src/main.rs`. Run `brainiak --help` or `brainiak <command> --help` for the exact build-specific help.

## Top-level commands

`init`, `login`, `workspace`, `index`, `mcp`, `context`, `security`, `subagent`, `backup`, `model`, `agent`, `memory`, `graph`, `policy`, `audit`, `project`, `profiles`, `conversations`, `skills`, `search`, `api`, `gateway`, `dashboard`, `api-key`, `sync`, `doctor`, `smoke-test`, and `release-check`.

## Core workflows

### Initialization and workspace

```bash
brainiak init [--password <password>] [--create-mcp] [--global-linked]
brainiak login [--password <password>]
brainiak workspace create <id> --path <root>... [--storage <mode>] [--runtime <mode>]
brainiak workspace add-path <id> --path <root>...
brainiak workspace list
brainiak workspace status <id>
brainiak workspace set-mode <id> --storage <mode>
brainiak workspace delete <id> [--force]
```

Storage modes: `local_only`, `local_plus_backup`, and `online_only`. Runtime modes: `deterministic_only`, `external_ide_subagent`, `local_micro_agent`, and `hybrid`.

### Index and context

```bash
brainiak index rebuild --workspace <id> [--project <id>] [--full]
brainiak index status --workspace <id> [--project <id>]
brainiak context prepare --workspace <id> --task <text>
brainiak context search-memory --workspace <id> --query <text>
brainiak context search-global --query <text>
brainiak context preview-patch --workspace <id> --patch <text>
brainiak search --workspace <id> --query <text> [--limit <n>]
```

### MCP

```bash
brainiak mcp start [--transport stdio|http] [--port <port>] [--api-key <key>] [--mode local|online]
brainiak mcp status
brainiak mcp clients
brainiak mcp register-client --client-id <id>
```

### Models and gateway

```bash
brainiak model add --id <id> --kind <kind> --base-url <url> [--api-key-env <env>] [--default-model <model>]
brainiak model list
brainiak model test --id <id>
brainiak model models --id <id>
brainiak model chat --provider <id> [--model <model>] --prompt <text> [--max-tokens <n>] [--stream]
brainiak gateway serve [--addr 127.0.0.1:7748] [--config <path>] [--profiles <path>] [--policies <path>]
brainiak gateway status
```

Provider kinds: `open_ai_compatible`, `nvidia_nim`, `open_router`, `ollama_http`, `tgi`, `vllm`, `custom_http`.

### Memory and knowledge

```bash
brainiak memory list --workspace <id> [--limit <n>]
brainiak memory search --workspace <id> --query <text> [--limit <n>]
brainiak memory add-event --workspace <id> --event-type <type> [--payload <text>|--payload-file <path>] [--sensitivity <level>]
brainiak memory add-episode --workspace <id> --title <text> --summary <text> [--themes a,b] [--sensitivity <level>]
brainiak memory add-fact --workspace <id> --fact <text> [--themes a,b] [--confidence <number>]
brainiak graph build|show|export|god-nodes --workspace <id>
brainiak policy show|set|allow-tool|deny-tool|allow-provider|suggest --workspace <id>
brainiak audit list|export --workspace <id>
```

### Projects, conversations, skills, and agents

```bash
brainiak project add|list|show|remove|update ...
brainiak conversations detect|import|import-all|list|search|mark-compaction ...
brainiak skills create|list|approve|reject ...
brainiak profiles list|show|use|create|delete ...
brainiak agent create|list|show|run|run-history ...
brainiak subagent setup|create|models|test|install ...
```

Use the subcommand help for required flags because these groups have different request shapes.

### Backup and sync

```bash
brainiak backup setup --provider <provider>
brainiak backup test
brainiak backup run --workspace <id>
brainiak backup restore --workspace <id>
brainiak backup list
brainiak sync setup --workspace <id> --provider <provider> --url <url> --api-key <env:NAME|keychain:NAME|value>
brainiak sync push --workspace <id>
brainiak sync pull --workspace <id> [--since <RFC3339>]
brainiak sync status --workspace <id>
brainiak sync schema --provider <provider>
```

### API, dashboard, and diagnostics

```bash
brainiak api [--addr <host:port>] [--mode local|online]
brainiak dashboard [--port <port>]
brainiak api-key
brainiak doctor
brainiak smoke-test
brainiak release-check
```

`brainiak dashboard` delegates to the desktop shell. The `--port` option is passed to that launcher, but the current embedded desktop API remains fixed at `127.0.0.1:7747`; browser development uses Vite directly on port `4173`.

### Update and model catalog

```bash
# Check for a newer release on the download site (no changes made)
brainiak update

# Download, verify SHA-256 and replace the binary
brainiak update --install

# Show the model catalog (recipes, download URLs, setup hints)
brainiak model catalog
brainiak model catalog --filter embedding
brainiak model catalog --filter qwen --json
```

`brainiak update` fetches `downloads/latest.json` from the landing site,
compares semantic versions, verifies the SHA-256 of the downloaded binary and
swaps it atomically (with rollback on failure). `brainiak model catalog`
prints each recipe's `download` URL and `setup` hint so agents and users can
obtain embedding/reranker artifacts (Qwen3 GGUF via llama.cpp, ONNX, OpenVINO)
or register any OpenAI-compatible provider with `brainiak model add`.

### Telemetry and crash reporting (opt-in)

```bash
# Show status, payload description and how to toggle
brainiak telemetry

# Enable / disable crash reporting (disabled by default)
brainiak telemetry --enabled true
brainiak telemetry --enabled false
```

Crash reporting sends panic messages and gateway 5xx errors with an OS/CPU/RAM
snapshot and the Brainiak version — never memory content or credentials. The
destination endpoint is operator-configured via `BRAINIAK_CRASH_ENDPOINT`; with
no endpoint set, reports are silently dropped. See `docs/security-model.md`.
