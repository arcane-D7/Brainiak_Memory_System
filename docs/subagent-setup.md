# Subagents

The subagent system generates provider-specific instruction files and can also create managed agent profiles. The active CLI contract is in `SubagentCommands` in `apps/cli/src/main.rs`.

## Setup and providers

```bash
brainiak subagent setup
brainiak subagent models --provider copilot
brainiak subagent create safe-coder --provider copilot --workspace my-project --install
brainiak subagent test --id safe-coder
brainiak subagent install --id safe-coder
```

Supported IDE/provider identifiers include `copilot`, `claude-code`, `cursor`, `cline`, `opencode`, `codex-cli`, `vscode-custom-mcp`, and `continue`.

`create` requires a profile name, provider, and workspace. Use `--global` to install generated files to the user-level target instead of the workspace root. The current create options also include `--model-strategy` and `--install`.

## Managed agents

Managed agents are a separate surface:

```bash
brainiak agent create --workspace my-project --provider ollama --model qwen2.5-coder:7b
brainiak agent list --workspace my-project
brainiak agent run --id <id> --task "run the diagnostics" --workspace my-project
brainiak agent run-history --workspace my-project
```

Their tool access is subject to workspace policy and approval behavior. Treat remote providers as external data destinations.

## Generated files

The exact file names depend on the provider profile implementation. Inspect generated output before committing it. Existing repository rules such as `AGENTS.md` and `.github/copilot-instructions.md` remain the authoritative rules for this repository.
