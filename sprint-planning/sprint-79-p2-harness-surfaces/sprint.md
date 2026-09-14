# Sprint 79 — P2 Harness Surfaces: Hooks, TUI REPL, Copilot Chat Integration

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                                                                                                                      |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Harness Surfaces — Hooks, TUI REPL, Copilot Chat Integration                                                                                                                                                                                                                                               |
| **Sprint Goal**       | Give the harness its user-facing surfaces: a lifecycle hooks system (configurable via brainiak.json), a streaming TUI REPL (ratatui), and a VS Code extension that plugs Brainiak into Copilot Chat both as tool provider (LM Tools API) and as a full Chat Participant running the Brainiak harness loop. |
| **Duration Estimate** | ~3 weeks                                                                                                                                                                                                                                                                                                   |
| **Priority**          | P2                                                                                                                                                                                                                                                                                                         |
| **Sprint Type**       | Feature                                                                                                                                                                                                                                                                                                    |
| **Primary Owner**     | Brainiak core team + VS Code extension                                                                                                                                                                                                                                                                     |
| **Source**            | [Harness expansion plan](../../docs/harness-expansion-plan.md), sections W7 + W8 (TUI + Copilot)                                                                                                                                                                                                           |
| **Depends On**        | Sprint 76, Sprint 77, Sprint 78                                                                                                                                                                                                                                                                            |
| **Status**            | ✅ Complete (feat/sprint-80-execution, 2026-09-13)                                                                                                                                                                                                                                                         |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Make the harness observable and reachable from every surface. Hooks let users
and subsystems react to the loop lifecycle (audit, telemetry, custom
automation) via brainiak.json. The TUI REPL gives interactive users streaming
output, spinners, and diff rendering. The VS Code extension brings Brainiak
into Copilot Chat in two modes: Brainiak tools inside Copilot's own agent mode
(LM Tools API), and the `@brainiak` participant that runs the full Brainiak
harness loop in the chat panel — the same way users can pick Claude Code or the
Copilot SDK instead of the built-in Copilot harness. OUT OF SCOPE: native macOS
installers (pending code signing), JetBrains extension.

**Decisions locked** (harness plan addendum):

- **Extension location**: subdirectory `vscode-extension/` inside the Brainiak
  monorepo (not a separate repo).
- **Extension ↔ harness transport**: REST + SSE against the running
  `brainiak api` server (not in-process) — the extension installs/uninstalls
  independently of the CLI.
- **License**: all new crates and the extension inherit the existing Brainiak
  license (Apache-2.0).

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S79-001 — Hooks: lifecycle event bus

| Field                | Value                                                         |
| -------------------- | ------------------------------------------------------------- |
| **Ticket ID**        | S79-001                                                       |
| **Title**            | Harness hooks (on_before_tool, on_after_tool, on_session_end) |
| **Priority**         | P0                                                            |
| **Type**             | Feature                                                       |
| **Estimated Effort** | M                                                             |
| **Source Finding**   | Harness plan W7                                               |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)            |

#### Context

Hooks let subsystems and users react to the loop. Built-in subscribers: audit
log, telemetry, policy gate. User hooks: shell commands from brainiak.json
(`on_after_tool: "notify-send ..."`), with timeout + error isolation (a failing
hook never fails the loop).

#### Acceptance Criteria

- [ ] `Hook` trait in brainiak-harness: `on_session_start`, `on_before_tool`, `on_after_tool`, `on_task_complete`, `on_error`
- [ ] Built-in subscribers wired: audit event write, telemetry increment
- [ ] brainiak.json `harness.hooks`: `onBeforeTool`, `onAfterTool`, `onTaskComplete` shell commands with env vars (`BRAINIAK_TOOL`, `BRAINIAK_ARGS_JSON`, `BRAINIAK_STATUS`, `BRAINIAK_SESSION_ID`)
- [ ] Hook failure isolation: non-zero exit or timeout (5s) logs a warning and continues the loop
- [ ] Unit tests: hook invoked with correct env, failure isolation, timeout
- [ ] Run the health check command successfully.

### S79-002 — TUI REPL (ratatui)

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S79-002                                            |
| **Title**            | Interactive TUI REPL over the loop                 |
| **Priority**         | P1                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | XL                                                 |
| **Source Finding**   | Harness plan W8-TUI                                |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

Interactive users need a terminal-native experience: streaming model output,
tool-call spinners with status, syntax-highlighted diffs for write tools,
session picker, and `brainiak terminal` as the entry point. The TUI consumes
the same loop event stream as the headless JSON output (sprint 76) — one loop,
two renderers.

#### Acceptance Criteria

- [ ] `brainiak terminal` launches a ratatui REPL (uses/extends brainiak-terminal crate)
- [ ] Streaming model output rendered incrementally; tool calls show a spinner with tool name and status; completed write tools render a colorized diff
- [ ] Session commands inline: `/sessions`, `/resume <id>`, `/new`, `/effort <level>`, `/quit`
- [ ] Graceful terminal restore on exit and on panic (alternate screen cleanup)
- [ ] Works over the same event stream as S76-006 (no separate loop implementation)
- [ ] Run the health check command successfully.

### S79-003 — VS Code extension skeleton + Brainiak LM Tools

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S79-003                                            |
| **Title**            | vscode-extension/ with LM Tools registration       |
| **Priority**         | P0                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | L                                                  |
| **Source Finding**   | Harness plan W8-Copilot (tools mode)               |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The cheapest Copilot integration: Brainiak's memory/context tools registered
via `vscode.lm.registerTool` so Copilot's own agent mode can call them —
`brainiak_search_memory`, `brainiak_get_context_pack`, `brainiak_search_skills`,
`brainiak_record_failure`. Copilot runs the loop; Brainiak supplies the
memory.

#### Acceptance Criteria

- [ ] `vscode-extension/` subdirectory in the monorepo with a working extension (TypeScript, esbuild, package.json contributes)
- [ ] Tools registered: `brainiak_search_memory (query) → hybrid search results`, `brainiak_get_context_pack (task) → token-budgeted context pack`, `brainiak_search_skills (task) → matching skills`
- [ ] Tools call the running `brainiak api` REST endpoints with the user's API key (extension setting `brainiak.apiKey`, fallback to `/api/v1/local-key`)
- [ ] `prepareInvocation` confirmation for context pack generation (can be slow on first index)
- [ ] Extension settings: `brainiak.endpoint` (default `http://127.0.0.1:7747`), `brainiak.apiKey`
- [ ] Extension builds and packages (vsce) via `pnpm vscode:package` in the monorepo
- [ ] Run the health check command successfully.

### S79-004 — `@brainiak` Chat Participant (full harness in Copilot Chat)

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S79-004                                            |
| **Title**            | Chat Participant running the Brainiak harness loop |
| **Priority**         | P1                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | XL                                                 |
| **Source Finding**   | Harness plan W8-Copilot (participant mode)         |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The full-harness mode: `@brainiak <task>` in Copilot Chat starts a Brainiak
harness session (via REST to `brainiak api`), streams loop events into the
chat response, and renders tool calls, thinking digests, and diffs inline. The
user gets Brainiak's harness — with Brainiak's memory, failure learning, and
tool registry — instead of the built-in Copilot harness, while staying inside
Copilot Chat with its UX (file trees, buttons, follow-ups).

#### Acceptance Criteria

- [ ] `@brainiak` participant registered via `vscode.chat.createChatParticipant`; handler starts a harness session over REST and streams events
- [ ] Loop events mapped to chat response: `thinking` → collapsed "thinking" section, `tool_call_started/finished` → status line with tool name, write-tool diffs → code blocks, `task_finished` → summary markdown
- [ ] Follow-up suggestions: "Resume last session", "Show failure lessons learned", "Change effort level"
- [ ] Slash commands: `/effort <level>` (overrides triage), `/sessions`, `/resume <id>`
- [ ] Graceful degradation: server offline → participant replies with instructions to run `brainiak api` (and offers the auto-start command)
- [ ] Extension verified in VS Code Insiders with Copilot Chat enabled (manual smoke + automated extension host tests for the handler)
- [ ] Run the health check command successfully.

### S79-005 — Harness documentation + landing update

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S79-005                                            |
| **Title**            | Harness docs on landing + docs/                    |
| **Priority**         | P2                                                 |
| **Type**             | Docs                                               |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | Harness plan §8 surfaces                           |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The harness needs user-facing documentation: what it is, how `brainiak run`
differs from the MCP/IDE modes, the brainiak.json harness section reference,
skill library format, and the Copilot extension install/use guide. The landing
gains a Harness section (en/pt/es) and the self-install prompt gains an
optional harness step.

#### Acceptance Criteria

- [ ] `docs/harness.md`: harness guide (run, resume, sessions, skills, thinking, hooks, brainiak.json reference)
- [ ] Landing Harness section (en/pt/es): feature cards for `brainiak run`, TUI, `@brainiak` in Copilot Chat, failure memory
- [ ] Self-install prompt: optional "ETAPA 10 — Harness activation" asking the user if they want the harness enabled and the VS Code extension installed
- [ ] docs/README.md index updated
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-79): hooks, TUI REPL, VS Code Copilot Chat integration"

- S79-001: hooks lifecycle event bus
- S79-002: TUI REPL (ratatui)
- S79-003: vscode-extension skeleton + Brainiak LM Tools
- S79-004: @brainiak Chat Participant (full harness in Copilot Chat)
- S79-005: harness documentation + landing update
```
