# Subagents

Brainiak supports 8 managed subagent profiles for routing tasks to the right agent.

## Routing Table

| Subagent | Use When | Primary MCP Tool |
|----------|----------|------------------|
| `context-librarian` | Understand code, find symbols, search files, prepare context packs, workspace orientation | `prepare_context_pack` |
| `safe-coder` | Write or modify code, focused patches, small/medium refactors | `preview_patch` |
| `test-finder` | Find, identify, or run tests related to a file/function/change | `get_related_tests` |
| `patch-reviewer` | Review a patch/diff for safety, correctness, security issues | `preview_patch` |
| `error-log-summarizer` | Debug errors, analyze logs, stack traces, build/lint failures | `search_workspace_memory` |
| `memory-keeper` | Record a decision, learning, observation, or codebase state | `record_memory_event` |
| `workspace-steward` | Manage workspace config, check health, audit, policy, git status | `get_workspace_orientation` |
| `subagent-doctor` | Diagnose and repair broken subagent/IDE configurations | `list_subagents` |

## Model Defaults

| Subagent | Default Model | Cost |
|----------|-------------|------|
| context-librarian | OR \| Qwen3 Coder Next Nitro | $0.15/M |
| memory-keeper | OR \| DeepSeek V4 Flash Nitro | $0.14/M |
| safe-coder | OR \| MiniMax M2.5 Nitro | $0.30/M |
| test-finder | OR \| Qwen3 Coder 30B | $0.07/M |
| patch-reviewer | OR \| DeepSeek V3.2 | $0.26/M |
| error-log-summarizer | OR \| DeepSeek V4 Flash Nitro | $0.14/M |
| workspace-steward | OR \| Qwen3 32B | $0.10/M |
| subagent-doctor | OR \| Qwen3 Coder Nitro | $0.37/M |

## Installation

```bash
# See available profiles
brainiak subagent list

# Install profile for your IDE
brainiak subagent install --id <agent-id> --ide copilot     # VS Code + Copilot
brainiak subagent install --id <agent-id> --ide cursor      # Cursor
brainiak subagent install --id <agent-id> --ide claude      # Claude Code
brainiak subagent install --id <agent-id> --ide cline       # Cline
brainiak subagent install --id <agent-id> --ide opencode    # OpenCode
brainiak subagent install --id <agent-id> --ide codex       # Codex CLI
```

Generated files by IDE:

| IDE | File(s) generated |
|-----|-------------------|
| Copilot | `.github/copilot-instructions.md` |
| Cursor | `.cursor/rules/*.mdc` |
| Claude Code | `CLAUDE.md` |
| Cline | `.clinerules` |
| OpenCode | `.opencode/AGENTS.md` |
| Codex CLI | `AGENTS.md` |

All installations backup existing files before overwrite.

## Escalation

If the default subagent is insufficient, escalate to the same agent with a DeepSeek V4 Pro Nitro model override for high-confidence, risky, or multi-module tasks.
