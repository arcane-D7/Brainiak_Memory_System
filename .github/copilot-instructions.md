<!-- BYOK-BRIDGE:BEGIN terminal-rule -->
## Terminal commands — use BYOK Bridge tool

The built-in agent terminal tool is disabled. Always run terminal/shell commands with the
`byok_run_command` tool (reference `#byokRun`), never the native terminal tool.

- Prefer delegating terminal execution to a **subagent** so the main conversation stays clean.
- For long-running processes (servers, watchers), call `byok_run_command` with `background: true`
  and poll output with `byok_get_terminal_output`.
- Output is returned within the same turn and interpreted by the model selected in chat.
<!-- BYOK-BRIDGE:END terminal-rule -->
