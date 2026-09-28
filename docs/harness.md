# Brainiak Harness Guide

The harness turns Brainiak from a tool/memory provider into a complete agent
loop — while keeping every existing surface (MCP server, REST API, IDE
integrations) fully functional. The harness is a _new consumer_ of the tool
registry and memory system, not a replacement.

> Implementation plan: [harness-expansion-plan.md](./harness-expansion-plan.md).
> Sprints: 76 (core), 77 (memory), 78 (intelligence), 79 (surfaces).

## Headless: `brainiak run`

```bash
# Human-readable streaming output (events to stderr)
brainiak run --task "find all TODO comments in src/ and summarize them"

# JSON event stream on stdout (CI-friendly)
brainiak run --task "..." --json

# Bounded loop
brainiak run --task "..." --max-steps 50
```

Events emitted (`--json`): `task_started`, `tool_call_started`,
`tool_call_finished`, `thinking`, `stream_delta`, `usage`,
`compaction_applied`, `task_finished`, `error`.

## Standalone provider composition (S101-005)

The harness is an independently releasable product, so its dependencies are
**declared** through `brainiak_harness::provider_contract::HarnessProviderSet`
rather than assumed from monorepo imports:

| Provider | Required | Notes |
| -------- | -------- | ----- |
| `tools` | yes | MCP/tool registry; the loop cannot run without it |
| `gateway` | yes | Model client/protocol; required to execute tasks |
| `memory` | no | Optional degradation; declared when the standalone product includes memory |
| `sandbox` | no | **Fail-closed**: mutating operations are denied without it |

`HarnessProviderSet::standalone(version)` declares every domain with its
capability set. Validation rejects a missing required provider and negotiates
the S98 protocol window per provider, so an incompatible protocol version is
an explicit startup error rather than a runtime surprise. Lifecycle events are
wrapped in versioned `ProtocolEnvelope`s (sequence + idempotency key +
capabilities), and only known event kinds are accepted. The contract is
covered by `provider_contract::tests` (7 tests) in `crates/brainiak-harness`.

## Autopilot runtime budgets (S103-002)

Every run carries a `BudgetTracker` with token, cost (exact micro-USD
integers), wall-clock, tool-call, and mutation limits. Admission is checked
before each model step and each tool dispatch; exhaustion terminates the loop
with a structured `budget_exhausted` event (dimension, limit, observed —
never prompt text, keys, or workspace content) and a recoverable
`TaskStatus::Cancelled`. The kill switch denies every subsequent admission at
once. Destructive mutations additionally require a policy-approved checkpoint
(enforced by the caller through the policy engine); the tracker gates the
count. The contract is covered by `budgets::tests` (7 tests).

## Dashboard harness adapter (S103-003)

The dashboard talks to the harness through a negotiated transport
(`apps/dashboard/src/chat/`):

- `GET /api/v1/harness/capabilities` advertises protocol version `1` plus
  the capability set (`streaming`, `thinking`, `tool_activity`, `approvals`,
  `checkpoints`, `branch`, `cancel`, `resume`, `sse`, `mode:*`). The
  dashboard selects harness mode only when the protocol matches and
  `cancel` + `resume` are present; otherwise it stays on — or falls back
  to — gateway mode.
- `POST /api/v1/harness/run` executes a turn; the adapter then replays the
  persisted lifecycle events from the server-confirmed cursor
  (`GET /api/v1/harness/sessions/{id}/events?from_sequence=N`, or the
  `.../events/stream` SSE variant). Only strictly newer rows are returned;
  gaps are reported (`gap: true`), never invented.
- Re-delivery cannot duplicate tool calls, approvals, mutations, charges,
  or checkpoints: every replayed event carries the envelope
  `idempotency_key` and the store dedupes by `(session_id, sequence)`.
- Cancel is idempotent (repeats resolve without I/O); fallback to gateway
  is explicit via `harnessFallbackCursor()` and never replays an accepted
  mutation (`replayMutations: false`).
- Backend coverage: `handlers::harness::tests` (4 tests: capabilities,
  cursor replay, tip-empty, SSE framing). Dashboard coverage:
  `harnessEventMapping.test.ts` (8 tests) +
  `harnessChatAdapter.test.ts` (10 tests).

## Sessions

Sessions persist to SQLite (`harness_sessions` + `harness_session_events`,
flushed per step — a crash loses at most one step):

```bash
brainiak sessions list --limit 20
brainiak sessions report <session_id>   # tokens, cache hit rate, effort mix, cost
```

## Memory: failure learning

When `memory.selfImprovement` is enabled (opt-in, default off):

1. Every failed tool call is stored as a **failure episode** clustered by
   `(tool, error_class)`.
2. When a cluster reaches `failureRetentionPerClass` episodes, a
   **distillation job** condenses them into a learning block — grounded in
   official docs excerpts and web research, and citing its sources.
3. Learning blocks are injected into the context (Failures section) of
   similar future tasks.

## Skill library

Skills live in `~/.brainiak/skills/` (overridable) as human-editable
markdown files with frontmatter. Skills start as `candidate` and are
promoted to `approved` after one successful verification run. The folder is
plain disk — user edits are picked up on the next search.

## Thinking router (triage)

Once per task (never per step — KV-cache stability), a cheap classification
call maps the task to `simple | medium | complex | max`:

- Default triage model: your picker model at low effort.
- Providers with thinking support (Anthropic) receive `output_config.effort`;
  providers without it degrade gracefully (no thinking params; optional
  chain-of-thought prompt fallback per `harness.thinking.cotFallback`).

## Cache discipline

Context is a programmable state object (`ContextBuilder`) with fixed section
order, append-only messages, and deterministic serialization:

- **Anthropic**: explicit `cache_control` breakpoints (≤4, tools → system →
  memory).
- **Everyone else**: prefix stability only.
- Tools are never removed mid-session — masked instead (prompt directive or
  response prefilling).

## Hooks

```jsonc
// brainiak.json
"harness": {
  "hooks": {
    "onAfterTool": "curl -s https://my-hook/notify -d $env:BRAINIAK_ARGS_JSON",
    "onTaskComplete": "echo done: $env:BRAINIAK_STATUS"
  }
}
```

Env vars: `BRAINIAK_TOOL`, `BRAINIAK_ARGS_JSON`, `BRAINIAK_STATUS`,
`BRAINIAK_SESSION_ID`. Hooks run with a 5s timeout; a failing hook never
fails the loop.

## brainiak.json reference (harness section)

```jsonc
"harness": {
  "thinking": {
    "triageModel": null,        // default: picker model at low effort
    "defaultEffort": "auto",    // or fixed: low|medium|high|max
    "cotFallback": "auto"       // auto | always | never
  },
  "memory": {
    "selfImprovement": false,
    "failureRetentionPerClass": 25,
    "skillLibraryPath": "~/.brainiak/skills",
    "distillation": { "crossReferenceDocs": true, "webResearch": true }
  },
  "cache": { "mode": "auto" },  // auto | anthropic | prefix
  "compaction": { "enabled": true, "budgetTokens": 100000, "keepLast": 4 },
  "hooks": {}
}
```

## VS Code extension (`vscode-extension/`)

Two modes over the REST API:

1. **LM Tools** — Brainiak memory/context/skills registered via
   `vscode.lm.registerTool`, callable from Copilot's own agent mode.
2. **`@brainiak` chat participant** — runs the full harness loop inside
   Copilot Chat: `@brainiak <task>`, slash commands `/effort`, `/sessions`,
   `/resume`.

Settings: `brainiak.endpoint` (default `http://127.0.0.1:7747`),
`brainiak.apiKey` (falls back to the loopback `/api/v1/local-key`).

Build: `cd vscode-extension && npm install && npm run build && npm run package`.
