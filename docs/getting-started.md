# Brainiak Memory System — Getting Started

*Last updated: 2026-06-13*

A 10-step tutorial to install, configure, and start using Brainiak with your AI coding agent.

---

## 1. Prerequisites

| Requirement | Version | Notes |
|-------------|---------|-------|
| Rust | 1.85+ | Install via [rustup.rs](https://rustup.rs) |
| Node.js | 22+ | Required for the Dashboard |
| Git | any | For cloning and indexing repositories |
| IDE with MCP support | latest | VS Code Insiders, Cursor, Claude Code, or Cline |
| OS | Windows / macOS / Linux | Full native support on all three |

Verify your toolchain:

```bash
rustc --version    # should print 1.85.x or higher
node --version     # should print v22.x.x or higher
git --version
```

---

## 2. Build from Source

```bash
# Clone the repository
git clone https://github.com/brainiak/ms.git brainiak
cd brainiak

# Build the release binary (~3–5 min on modern hardware)
cargo build --release

# The binary is now at:
# ./target/release/brainiak (Linux/macOS)
# .\target\release\brainiak.exe (Windows)
```

Add the binary to your `PATH` (optional but recommended):

```bash
# Linux / macOS
export PATH="$PWD/target/release:$PATH"

# Windows (PowerShell)
$env:PATH = "$PWD\target\release;$env:PATH"
```

---

## 3. Initialize Brainiak

Create the global configuration and generate the MCP server manifest:

```bash
brainiak init --create-mcp
```

What this does:
- Creates `~/.config/brainiak/` (or `%APPDATA%\brainiak\` on Windows)
- Writes `settings.toml` with sensible defaults
- Generates the MCP server descriptor for your IDE

---

## 4. Create a Workspace

A workspace is an isolated project context with its own index, memory store, and policies.

```bash
# Create and activate a workspace
brainiak workspace create my-project
brainiak workspace use my-project
```

Expected output:

```
Workspace 'my-project' created at ~/.local/share/brainiak/workspaces/my-project
Activated workspace: my-project
```

---

## 5. Index Your Code

Point Brainiak at a repository and build the searchable index:

```bash
# Inside the git repo you want to index
cd /path/to/your/repo

brainiak index rebuild
```

What happens under the hood:
- Parses every supported source file
- Extracts symbols, doc comments, and file structure
- Builds a BM25 full-text index
- Computes semantic embeddings for vector search

For large repositories, this may take a few minutes. Progress is printed per crate / module.

---

## 6. Test Memory and Search

Add a memory event and verify retrieval:

```bash
# Record a decision or learning
brainiak memory add-event \
  --type decision \
  --title "Use SQLite WAL mode" \
  --content "Switched to WAL for better concurrent read/write performance."

# Search across memory and code index
brainiak search "SQLite WAL"
```

You should see results from both the memory store and the code index, ranked by relevance.

---

## 7. Connect an AI Coding Agent via MCP

Start the MCP server so your IDE can talk to Brainiak:

```bash
brainiak mcp start
```

This launches a stdio-based MCP server. Configure your IDE:

| IDE | Configuration path |
|-----|-------------------|
| VS Code Insiders | `.vscode/mcp.json` → add `"brainiak": { "command": "brainiak", "args": ["mcp", "start"] }` |
| Cursor | Settings → MCP → add command above |
| Claude Code | `CLAUDE.md` or `claude config add-mcp` |
| Cline | `.clinerules` → reference the MCP command |

Once connected, the agent can call tools such as:
- `prepare_context_pack` — fetch relevant code context
- `search_workspace_memory` — query past decisions
- `record_memory_event` — persist new learnings

---

## 8. Generate a Context Pack

Context packs give your AI agent the right files and symbols for the current task:

```bash
brainiak context prepare \
  --task "Refactor auth middleware to use Bearer tokens" \
  --budget 15000 \
  --output context.json
```

Parameters:
- `--task`: natural-language description of what you are working on
- `--budget`: maximum token budget for the pack
- `--output`: JSON file consumed by the agent

The pack contains file paths, line ranges, and relevance scores (BM25 + cosine + RRF).

---

## 9. Start the Dashboard (Optional)

The web dashboard visualizes memory events, index health, and workspace stats:

```bash
brainiak dashboard
```

Then open http://localhost:3000 in your browser.

---

## 10. Tauri Desktop App (Optional)

Run Brainiak as a native desktop application:

```bash
# Windows
.\scripts\BuildAndRun.ps1

# macOS / Linux
./scripts/build-and-run.sh
```

The desktop app bundles the REST API + embedded dashboard UI.

---

## 11. Add a Model Provider (Optional)

Brainiak can route LLM calls through multiple providers:

```bash
brainiak model add openai --api-key $OPENAI_API_KEY
brainiak model add anthropic --api-key $ANTHROPIC_API_KEY
brainiak model add ollama --endpoint http://localhost:11434
```

List configured providers:

```bash
brainiak model list
```

---

## 12. Create an Encrypted Backup

Set up automatic backups of your workspace:

```bash
# One-time setup (choose provider: local, s3, gdrive)
brainiak backup setup --provider local --path ~/backups/brainiak

# Run a backup now
brainiak backup run
```

All backups are encrypted at rest with AES-256-GCM using a key derived from your master password.

---

## 13. Troubleshooting

> **See the [Troubleshooting Guide](troubleshooting.md) for a comprehensive list of common issues and solutions.**

| Symptom | Cause | Fix |
|---------|-------|-----|
| `brainiak: command not found` | Binary not in `PATH` | Use absolute path or add to `PATH` |
| `cargo build` fails | Missing Rust toolchain | Run `rustup update` |
| MCP connection refused | Server not running | Start with `brainiak mcp start` |
| Empty search results | Index not built | Run `brainiak index rebuild` |
| Dashboard 404 | Node.js not installed | Install Node.js 22+ and retry |
| Slow context packs | Large repository | Reduce `--budget` or narrow `--task` |
| Backup fails | Missing provider credentials | Re-run `brainiak backup setup` |

For verbose logs, add `-v` or `--trace` to any command.

---

Happy coding with Brainiak 🧠
