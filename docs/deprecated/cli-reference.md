# CLI Reference

*Last updated: 2026-06-13*

## Synopsis

```
brainiak [OPTIONS] <COMMAND>
```

Version: `brainiak -v` / `brainiak -v --dev`

---

## Global Options

| Option | Description |
|--------|-------------|
| `-v`, `--version` | Show release version |
| `-v --dev`, `-v -d` | Show dev version with build number and date |

---

## Commands by Category

### Workspace Management

| Command | Description |
|---------|-------------|
| `brainiak init [--password <pwd>] [--create-mcp] [--global-linked]` | Initialise `~/.brainiak/` directory and SQLite DB |
| `brainiak login` | Unlock session with password (Argon2) |
| `brainiak workspace create <id> --path <dir> [--storage-mode <mode>] [--runtime-mode <mode>]` | Create workspace |
| `brainiak workspace list` | List workspaces |
| `brainiak workspace status <id>` | Show workspace details |
| `brainiak workspace add-path <id> --path <dir>` | Add a project path |
| `brainiak workspace set-mode <id> --mode <mode>` | Change runtime mode |
| `brainiak workspace delete <id> --force` | Delete workspace and all its data |

### Indexing

| Command | Description |
|---------|-------------|
| `brainiak index rebuild --workspace <id> [--project <id>] [--full]` | Rebuild index from disk |
| `brainiak index status --workspace <id>` | Show index statistics |

### Memory

| Command | Description |
|---------|-------------|
| `brainiak memory list --workspace <id>` | List episodes |
| `brainiak memory search --workspace <id> --query <q> [--limit N]` | Search memory (BM25 + optional embedding) |
| `brainiak memory add-event --workspace <id> --type <t> --content <c>` | Record a raw event |
| `brainiak memory add-episode --workspace <id> --theme <t> --summary <c>` | Record an episode |
| `brainiak memory add-fact --workspace <id> --key <k> --value <v> [--level confirmed/likely/speculative]` | Record a fact |

### Knowledge Graph

| Command | Description |
|---------|-------------|
| `brainiak graph build --workspace <id>` | Build graph from index + memory |
| `brainiak graph show --workspace <id>` | Print graph summary |
| `brainiak graph export --workspace <id> --output <file>` | Export graph as JSON |
| `brainiak graph god-nodes --workspace <id> [--top N]` | List high-degree nodes |

### Context & Retrieval

| Command | Description |
|---------|-------------|
| `brainiak context prepare --workspace <id> --task <t>` | Generate context pack |
| `brainiak context search-memory --workspace <id> --query <q>` | Search memory history |
| `brainiak context search-global --query <q>` | Cross-workspace knowledge search |
| `brainiak context preview-patch --patch-file <f>` | Preview diff before applying |

### Policy

| Command | Description |
|---------|-------------|
| `brainiak policy show --workspace <id>` | Show effective policy |
| `brainiak policy set --workspace <id> --preset <p>` | Apply a preset (strict, balanced, permissive, etc.) |
| `brainiak policy allow-tool <tool> --workspace <id>` | Allow a tool |
| `brainiak policy deny-tool <tool> --workspace <id>` | Deny a tool |
| `brainiak policy allow-provider <id> --workspace <id>` | Allow a model provider |
| `brainiak policy suggest --workspace <id>` | Suggest sensible defaults |

### Audit

| Command | Description |
|---------|-------------|
| `brainiak audit list --workspace <id>` | List audit events |
| `brainiak audit export --workspace <id> --output <file>` | Export audit log as JSON |
| `brainiak security audit --workspace <id>` | Alias for audit list |

### Projects

| Command | Description |
|---------|-------------|
| `brainiak project add --workspace <id> --path <dir> [--name <n>]` | Register a project |
| `brainiak project list --workspace <id>` | List registered projects |
| `brainiak project show <id>` | Show project details |
| `brainiak project remove <id> [--force]` | Unregister a project |
| `brainiak project update <id> --name <n>` | Rename project |
| `brainiak project relation add <from> <to> --type <t>` | Add relationship |
| `brainiak project relation list <id>` | List relationships |
| `brainiak project relation explain <from> <to>` | Explain relationship path |

### Model Providers

| Command | Description |
|---------|-------------|
| `brainiak model add --id <id> --kind <k> --base-url <url> [--api-key-env <var>] [--default-model <m>]` | Register provider |
| `brainiak model list` | List providers |
| `brainiak model test --id <id>` | Health check provider |
| `brainiak model models --id <id>` | List available models |
| `brainiak model remove --id <id>` | Remove provider |
| `brainiak model chat --id <id> --prompt <p> [--stream]` | Chat with provider |

### Agents

| Command | Description |
|---------|-------------|
| `brainiak agent create --id <id> --role <r> --provider <p> --model <m>` | Create managed agent |
| `brainiak agent list` | List agents |
| `brainiak agent run --id <id> --task <t>` | Run agent with task |
| `brainiak agent show --id <id>` | Show agent config |
| `brainiak agent run-history --id <id>` | Show past runs |

### Subagents

| Command | Description |
|---------|-------------|
| `brainiak subagent setup` | Initialise subagent system |
| `brainiak subagent create --id <id> --role <r>` | Create profile |
| `brainiak subagent list` | List profiles |
| `brainiak subagent models` | List available models |
| `brainiak subagent test --id <id>` | Quick test profile |
| `brainiak subagent install --id <id> --ide <ide> [--dry-run]` | Install IDE config files |

### Conversations

| Command | Description |
|---------|-------------|
| `brainiak conversations detect` | Detect chat transcript sources |
| `brainiak conversations import --source <s>` | Import from one source |
| `brainiak conversations import-all` | Import from all detected sources |
| `brainiak conversations list` | List conversations |
| `brainiak conversations search --query <q>` | Search imported transcripts |
| `brainiak conversations mark-compaction <id>` | Mark conversation for compaction |

### Skills (Workflow)

| Command | Description |
|---------|-------------|
| `brainiak skills create --name <n> --task <t>` | Create workflow skill |
| `brainiak skills list [--status <s>]` | List skills (filter by status: pending/approved/rejected) |
| `brainiak skills approve <id>` | Approve skill |
| `brainiak skills reject <id>` | Reject skill |

### Search

| Command | Description |
|---------|-------------|
| `brainiak search --workspace <id> --query <q> [--limit N]` | Hybrid BM25 search |

### API & Dashboard

| Command | Description |
|---------|-------------|
| `brainiak api [--addr 127.0.0.1:7747]` | Start REST API server |
| `brainiak dashboard [--addr 127.0.0.1:4173]` | Start API + dashboard frontend |
| `brainiak api-key` | Print the API bearer token |

### Backup

| Command | Description |
|---------|-------------|
| `brainiak backup setup` | Generate backup key |
| `brainiak backup test` | Test roundtrip backup + restore |
| `brainiak backup run --workspace <id>` | Create encrypted backup |
| `brainiak backup restore --workspace <id>` | Interactive restore |
| `brainiak backup list --workspace <id>` | List backup manifests |

### Sync

| Command | Description |
|---------|-------------|
| `brainiak sync setup --provider supabase --url <url> --key <key>` | Configure cloud sync |
| `brainiak sync push --workspace <id>` | Push to cloud |
| `brainiak sync pull --workspace <id>` | Pull from cloud |
| `brainiak sync status --workspace <id>` | Show sync state |
| `brainiak sync schema` | Print sync schema DDL |

### MCP

| Command | Description |
|---------|-------------|
| `brainiak mcp start [--transport stdio|http] [--port 7007] [--api-key <key>]` | Start MCP server |
| `brainiak mcp status` | Show MCP server status |
| `brainiak mcp clients` | List registered IDE clients |
| `brainiak mcp register-client --ide <ide> --path <path>` | Register IDE client |

### Security

| Command | Description |
|---------|-------------|
| `brainiak security sessions` | List active sessions |
| `brainiak security unlock` | Unlock sensitive access |
| `brainiak security clients` | Show registered clients |

### Diagnostics

| Command | Description |
|---------|-------------|
| `brainiak doctor` | Health checks (DB, workspaces, providers, memory, backup, git) |
| `brainiak smoke-test` | End-to-end functional test |
| `brainiak release-check` | Pre-release validation |

---

## Version Control

| Command | Description |
|---------|-------------|
| `brainiak -v` | Release version (e.g. `brainiak 0.1.0`) |
| `brainiak -v --dev` | Dev version (e.g. `brainiak 0.1.0+dev.5  (built 2026-06-01)`) |
