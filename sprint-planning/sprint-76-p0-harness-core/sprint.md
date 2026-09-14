# Sprint 76 — P0 Harness Core: Tool Registry, Context Engine, Headless Loop

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                       |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Harness Core — Tool Registry, Context Engine, Headless Loop                                                                                                                                                 |
| **Sprint Goal**       | Ship the minimal credible harness: a unified tool registry shared by MCP and a new agent loop, a Context-as-a-Variable engine with per-provider cache policy, and a headless `brainiak run --task` command. |
| **Duration Estimate** | ~2 weeks                                                                                                                                                                                                    |
| **Priority**          | P0                                                                                                                                                                                                          |
| **Sprint Type**       | Feature                                                                                                                                                                                                     |
| **Primary Owner**     | Brainiak core team                                                                                                                                                                                          |
| **Source**            | [Harness expansion plan](../../docs/harness-expansion-plan.md), sections W1, W2 (core), W8-headless                                                                                                         |
| **Depends On**        | None                                                                                                                                                                                                        |
| **Status**            | ✅ Complete (feat/sprint-80-execution, 2026-09-13)                                                                                                                                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Extract the tool dispatch from `brainiak-mcp` into a standalone
`brainiak-tool-registry` crate so the same 25+ tools serve both the MCP server
and a new in-process agent loop. Implement the Context-as-a-Variable engine
(ordered sections, cache breakpoints, per-provider cache policy: Anthropic
precise mechanism vs prefix-stability fallback). Ship `brainiak run --task`
headless with JSON event output. OUT OF SCOPE: thinking router, memory
self-improvement, sessions, TUI, Copilot extension (sprints 77-79).

**Decisions locked** (harness plan addendum):

- **Tool masking**: hybrid — logit prefilling when the provider supports it,
  prompt-based fallback otherwise (provider capability detected at runtime).
- **Cache policy**: provider detected — Anthropic uses `cache_control`
  breakpoints (≤4, tools→system→memory→messages); every other provider uses
  prefix-stability discipline only (stable ordering, append-only, no dynamic
  front content).
- **brainiak.json `harness` section** (authoritative schema for later
  sprints):
  ```jsonc
  "harness": {
    "thinking": { "triageModel": null, "defaultEffort": "auto" },
    "memory":   { "selfImprovement": false, "failureRetentionPerClass": 25 },
    "cache":    { "mode": "auto" },   // auto | anthropic | prefix
    "hooks":    {}
  }
  ```

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S76-001 — Create brainiak-tool-registry crate with ToolDef/HandlerFn ABI

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S76-001                                            |
| **Title**            | brainiak-tool-registry crate skeleton              |
| **Priority**         | P0                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | Harness plan W1 (unified dispatch gap)             |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The MCP server holds all tool dispatch inline in `brainiak-mcp/src/lib.rs`
(registry built at lines 42–~600, `handle_tool` dispatch at ~941). The agent
loop in `brainiak-agents` has its own 3 hardcoded tools and cannot reach the 25
MCP tools. A standalone registry crate breaks this coupling: both the MCP
server (as a transport) and the harness loop (as a consumer) use one source of
truth.

#### Acceptance Criteria

- [ ] New crate `crates/brainiak-tool-registry` with `ToolDef { name, description, parameters_schema, category }`, `HandlerFn = async fn(ToolRequest) -> ToolResponse`, and `ToolRegistry` with `register`/`execute`/`list`/`manifest`
- [ ] `execute` runs the policy gate (`brainiak-policy`) before invoking the handler — parity with the current MCP path
- [ ] Zero behavior change: `brainiak mcp start` serves the identical 25-tool manifest through the registry (regression test compares manifests pre/post refactor)
- [ ] Crate compiles with no default features (no MCP/axum dependency — registry is transport-agnostic)
- [ ] Run the health check command successfully.

### S76-002 — Migrate MCP tool dispatch into the registry

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S76-002                                            |
| **Title**            | MCP server as a transport over the registry        |
| **Priority**         | P0                                                 |
| **Type**             | Refactor                                           |
| **Estimated Effort** | L                                                  |
| **Source Finding**   | Harness plan W1                                    |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

With S76-001 in place, the MCP server's inline dispatch (handlers + registry
construction in `brainiak-mcp/src/lib.rs` and `tools/*.rs`) moves behind
registry registrations. The MCP server keeps only transport concerns: stdio
loop, HTTP routes, JSON-RPC protocol, proxy handling.

#### Acceptance Criteria

- [ ] All 25 public + 9 internal tools register through `ToolRegistry` (handler fns move to the registry or wrap registry handlers)
- [ ] `brainiak-mcp/src/lib.rs` shrinks by ≥800 lines (registry/transport split)
- [ ] `handle_tool` dispatch deleted from lib.rs — replaced by `registry.execute(...)`
- [ ] All existing MCP tests pass unchanged; `test_mcp_tool_manifest` count assertions still assert 25 public / 9 internal
- [ ] Run the health check command successfully.

### S76-003 — Context-as-a-Variable section engine

| Field                | Value                                               |
| -------------------- | --------------------------------------------------- |
| **Ticket ID**        | S76-003                                             |
| **Title**            | Context builder: ordered sections + cache semantics |
| **Priority**         | P0                                                  |
| **Type**             | Feature                                             |
| **Estimated Effort** | L                                                   |
| **Source Finding**   | Harness plan W2 (Context-as-a-Variable)             |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)  |

#### Context

The harness context is not a transcript — it is a state object the harness
programs. This ticket implements the section model that makes KV-cache
discipline mechanical instead of manual: fixed section order (stable prefix),
append-only messages, deterministic serialization, and explicit cache
breakpoints.

#### Acceptance Criteria

- [ ] `brainiak-harness/src/context.rs` with `Section` enum (Tools, SystemPrompt, Memory, WorkspaceFacts, Failures, Todo, Messages) and `ContextBuilder`
- [ ] Enforced invariants: section order fixed; Messages append-only; serialization deterministic (sorted JSON keys, no timestamps in prefix sections); tools never removed from the Tools section (masked instead — see S76-005)
- [ ] Emits the final prompt as an ordered list of blocks with cache-breakpoint markers at the Tools→SystemPrompt and Memory boundaries (≤4 total)
- [ ] Token estimate per section + total (feeds compaction in sprint 77)
- [ ] Unit tests: cache-marker placement, ordering stability across builds with identical inputs, append-only violation detection
- [ ] Run the health check command successfully.

### S76-004 — Per-provider cache policy (auto-detect)

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S76-004                                            |
| **Title**            | CachePolicy: Anthropic precise / prefix fallback   |
| **Priority**         | P0                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | Harness plan W2 + decision 8 (provider detection)  |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

Cache mechanisms differ per provider. Anthropic supports explicit
`cache_control` breakpoints (≤4, tools→system→messages hierarchy, 20-block
lookback, 5-min TTL). OpenAI/DeepSeek/local providers cache by stable prefix
only. The harness detects the provider from `brainiak-models` provider kind
and applies the best mechanism available, controlled by
`brainiak.json → harness.cache.mode` (`auto | anthropic | prefix`).

#### Acceptance Criteria

- [ ] `CachePolicy` trait with `AnthropicPrecise` and `PrefixStability` implementations; `auto` resolves via provider kind from `brainiak-models`
- [ ] AnthropicPrecise emits `cache_control: {type: "ephemeral"}` markers at section boundaries respecting the ≤4 limit and tools→system→messages order
- [ ] PrefixStability guarantees: no timestamps/hostnames in prefix sections, sorted-key serialization, append-only messages (asserted in tests)
- [ ] Cache hit-rate accounting: per-call log of cache_read vs cache_write vs uncached tokens; session summary exposes hit rate (target metric >70% documented)
- [ ] brainiak.json `harness.cache.mode` overrides auto-detection
- [ ] Run the health check command successfully.

### S76-005 — Hybrid tool masking (prefilling / prompt fallback)

| Field                | Value                                                       |
| -------------------- | ----------------------------------------------------------- |
| **Ticket ID**        | S76-005                                                     |
| **Title**            | Tool masking: state machine + prefilling or prompt fallback |
| **Priority**         | P1                                                          |
| **Type**             | Feature                                                     |
| **Estimated Effort** | M                                                           |
| **Source Finding**   | Harness plan W2 + decision 2 (hybrid masking)               |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)          |

#### Context

Removing tools mid-session invalidates the KV cache and confuses the model
(Manus finding). The harness keeps all tools registered and _masks_ the
invalid ones per state machine. Providers with response-prefilling support get
constrained decoding (logit prefilling); others get prompt-based masking
(explicit "currently unavailable" instructions injected adjacent to the tools
block).

#### Acceptance Criteria

- [ ] `ToolMask` state machine: per-phase allowed tool sets (e.g. `planning` masks write tools; `executing` masks planning-only tools)
- [ ] Prefilling path: when the provider API supports response prefilling, the harness prefills the assistant turn prefix to constrain the next tool choice
- [ ] Prompt-fallback path: otherwise injects a masking directive adjacent to the Tools section (deterministic text so the cache prefix is unaffected)
- [ ] Masking never mutates the Tools section definition (append-only/cache invariant holds)
- [ ] Unit tests for the state machine transitions and both masking paths
- [ ] Run the health check command successfully.

### S76-006 — Headless `brainiak run --task` with JSON events

| Field                | Value                                                |
| -------------------- | ---------------------------------------------------- |
| **Ticket ID**        | S76-006                                              |
| **Title**            | Headless harness command (JSON in/out)               |
| **Priority**         | P0                                                   |
| **Type**             | Feature                                              |
| **Estimated Effort** | M                                                    |
| **Source Finding**   | Harness plan W8-headless (cheapest credible harness) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)   |

#### Context

The cheapest way to prove the harness is a headless command: one task in, a
stream of JSON events out, a final result out. This wraps
`brainiak-agents::run_managed_agent` over the registry + context engine. It is
also the CI-friendly surface (no TUI required).

#### Acceptance Criteria

- [ ] `brainiak run --task "..." [--workspace <id>] [--max-steps N] [--json]` behind the `harness` cargo feature
- [ ] JSON events on stdout: `task_started`, `tool_call_started {tool, args_digest}`, `tool_call_finished {tool, status, duration_ms}`, `thinking {effort}`, `task_finished {status, summary}`, `error`
- [ ] The loop consumes `ToolRegistry::execute` (all 25+ tools reachable) and `ContextBuilder` for prompt assembly
- [ ] `--max-steps` stop condition + graceful `task_finished {status: "max_steps_reached"}` event
- [ ] Without `--json`, human-readable streaming output to stderr
- [ ] Feature-gated: `cargo check --no-default-features` for apps/cli compiles without `brainiak run`; default build includes it
- [ ] Integration test: a mock-model loop completing a 3-tool-call task end to end
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-76): tool registry, context engine, headless harness loop"

- S76-001: brainiak-tool-registry crate skeleton
- S76-002: migrate MCP tool dispatch into the registry
- S76-003: Context-as-a-Variable section engine
- S76-004: per-provider cache policy (Anthropic precise / prefix fallback)
- S76-005: hybrid tool masking (prefilling / prompt fallback)
- S76-006: headless `brainiak run --task` with JSON events
```
