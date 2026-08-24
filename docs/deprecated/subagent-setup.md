# Subagent Setup Guide

Brainiak uses specialized subagents to handle different tasks within a workspace. This guide covers how to set up, configure, and verify subagents across all supported IDEs.

---

## Supported IDEs

| IDE / Platform | Config File | Provider ID | Notes |
|----------------|-------------|-------------|-------|
| VS Code + Copilot | `.github/copilot-instructions.md` | `copilot` | ≤ 8 000 characters, plain markdown |
| Claude Code | `CLAUDE.md` | `claude` | Supports `## Allowed Read Paths` and `## Bash Allowed` |
| Cursor | `.cursor/rules/*.mdc` | `cursor` | YAML frontmatter + markdown, supports globs and `alwaysApply` |
| Cline | `.clinerules` | `cline` | Plain markdown, concise rules only |
| Codex CLI | `AGENTS.md` | `codex` | Searched from cwd up to root |
| OpenCode | `.opencode/AGENTS.md` | `opencode` | Same format as Codex CLI |

---

## Quick Start

Run these commands to get started with subagents:

```bash
# Initialize default subagent profiles for your workspace
brainiak subagent setup

# List all installed profiles
brainiak subagent list

# Test a specific profile
brainiak subagent test --id context-librarian

# Install (or reinstall) a profile into the workspace
brainiak subagent install --id safe-coder
```

---

## Profile Configuration

Each subagent profile is defined by a set of fields stored in Brainiak's internal registry:

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `id` | string | Yes | Unique identifier for the subagent (e.g. `safe-coder`) |
| `role` | string | Yes | Human-readable description of the subagent's purpose |
| `provider_id` | string | Yes | IDE provider (`copilot`, `claude`, `cursor`, `cline`, `codex`, `opencode`) |
| `model` | string | No | Specific LLM model to use (falls back to provider default) |
| `system_prompt` | string | Yes | Core instructions injected into every session for this subagent |
| `tools` | string[] | Yes | List of MCP tools this subagent is allowed to call |

Example profile definition:

```json
{
  "id": "safe-coder",
  "role": "Write or modify code safely using preview_patch",
  "provider_id": "copilot",
  "model": "gpt-4o",
  "system_prompt": "You are Brainiak Coder...",
  "tools": ["preview_patch", "read_file", "write_file", "apply_patch"]
}
```

---

## Creating a Custom Profile

You can create your own subagent profile with the `brainiak subagent create` command:

```bash
brainiak subagent create \
  --id my-custom-agent \
  --role "Custom task handler" \
  --provider copilot \
  --system-prompt "You are a specialized agent for..." \
  --tools "search_workspace,read_file,write_file"
```

After creation, install it:

```bash
brainiak subagent install --id my-custom-agent
```

This generates the correct config file for the specified provider and writes it to the workspace.

---

## Per-IDE Setup Details

### VS Code + Copilot

- **Config file**: `.github/copilot-instructions.md`
- **Format**: Plain markdown, no frontmatter.
- **Size limit**: 8 000 characters.
- **Install command**:
  ```bash
  brainiak subagent install --id <id> --provider copilot
  ```
- **Notes**: Copilot reads this file automatically when present in the repository.

### Claude Code

- **Config file**: `CLAUDE.md` (in workspace root)
- **Format**: Markdown with optional `## Allowed Read Paths` and `## Bash Allowed` sections.
- **Install command**:
  ```bash
  brainiak subagent install --id <id> --provider claude
  ```
- **Notes**: Claude searches for `CLAUDE.md` from cwd up to root.

### Cursor

- **Config file**: `.cursor/rules/<subagent-id>.mdc`
- **Format**: YAML frontmatter followed by markdown.
  ```yaml
  ---
  description: Role description
  globs: "**/*.ts"
  alwaysApply: true
  ---
  ```
- **Install command**:
  ```bash
  brainiak subagent install --id <id> --provider cursor
  ```
- **Notes**: `alwaysApply: true` makes the rule active for all files matching `globs`.

### Cline

- **Config file**: `.clinerules`
- **Format**: Plain markdown, keep rules concise.
- **Install command**:
  ```bash
  brainiak subagent install --id <id> --provider cline
  ```
- **Notes**: Single file for all rules; Brainiak appends profile instructions to existing content.

### Codex CLI

- **Config file**: `AGENTS.md`
- **Format**: Plain markdown; searched from cwd up to root.
- **Install command**:
  ```bash
  brainiak subagent install --id <id> --provider codex
  ```
- **Notes**: Can be placed at any level; Codex walks up the directory tree to find it.

### OpenCode

- **Config file**: `.opencode/AGENTS.md`
- **Format**: Same as Codex CLI.
- **Install command**:
  ```bash
  brainiak subagent install --id <id> --provider opencode
  ```

---

## Subagent Routing

Brainiak ships with 8 built-in profiles. The following table shows which subagent handles each task and its primary MCP tool:

| Task | SubAgent | Primary MCP tool |
|------|----------|------------------|
| Understand code / find symbols / search files | `context-librarian` | `prepare_context_pack` |
| Write or modify code | `safe-coder` | `preview_patch` (required before applying) |
| Find and run tests | `test-finder` | `get_related_tests` |
| Review a patch for safety / correctness | `patch-reviewer` | `preview_patch` |
| Debug errors or analyze logs | `error-log-summarizer` | `search_workspace_memory` |
| Record a decision or learning | `memory-keeper` | `record_memory_event` |
| Manage workspace / policy / index | `workspace-steward` | `get_workspace_orientation` |
| Fix a broken subagent config | `subagent-doctor` | (web search + `brainiak subagent doctor`) |

Each profile includes the minimum set of tools required for its primary task.

---

## Verifying Installation

After installing a profile, verify it is recognized by your IDE:

1. **Check the config file exists**:
   ```bash
   brainiak subagent list --installed
   ```

2. **Test the profile**:
   ```bash
   brainiak subagent test --id <id>
   ```
   This validates the config file format and ensures all referenced tools are available.

3. **Trigger the subagent** in your IDE by starting a chat session and referencing the subagent ID (e.g., `@safe-coder` or via slash commands depending on the IDE).

---

## Troubleshooting

> **See the [Troubleshooting Guide](troubleshooting.md) for a comprehensive list of common issues and solutions.**

| Symptom | Cause | Solution |
|---------|-------|----------|
| `Profile not found` after install | Wrong provider or path | Run `brainiak subagent list` to confirm provider; re-run `install` with correct `--provider` |
| IDE ignores subagent instructions | Config file not in expected location | Ensure file is at the path shown in the Per-IDE table above |
| `Tool not available` error | MCP server not running or tool renamed | Start the server with `brainiak mcp start` and check tool names with `brainiak mcp tools` |
| Cursor `.mdc` not applied | Missing `globs` or `alwaysApply` | Add `alwaysApply: true` in frontmatter; verify `globs` match your files |
| Copilot instructions truncated | File exceeds 8 000 characters | Trim content or split into multiple focused rules |
| Cline `.clinerules` too verbose | Long rules degrade performance | Keep each rule to 1-2 sentences; use bullet lists |
| Custom profile fails to create | Missing required field (`id`, `role`, `system_prompt`) | Ensure all required fields are provided to `brainiak subagent create` |

---

*For additional help, run `brainiak subagent --help`.*
