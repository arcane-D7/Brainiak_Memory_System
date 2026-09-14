# Sprint 78 — P1 Harness Intelligence: Adaptive Thinking Router + Streaming

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                                                                                                |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Sprint Name**       | Harness Intelligence — Adaptive Thinking Router + Streaming Loop                                                                                                                                                                                                                     |
| **Sprint Goal**       | Cut simple-task cost by ≥60% and raise complex-task accuracy: a per-task triage call classifies effort (low/medium/high/max) using the user's picker model at low effort (or a dedicated triage model), the loop streams, and thinking capabilities degrade gracefully per provider. |
| **Duration Estimate** | ~2 weeks                                                                                                                                                                                                                                                                             |
| **Priority**          | P1                                                                                                                                                                                                                                                                                   |
| **Sprint Type**       | Feature                                                                                                                                                                                                                                                                              |
| **Primary Owner**     | Brainiak core team                                                                                                                                                                                                                                                                   |
| **Source**            | [Harness expansion plan](../../docs/harness-expansion-plan.md), sections W3 + W9                                                                                                                                                                                                     |
| **Depends On**        | Sprint 76, Sprint 77                                                                                                                                                                                                                                                                 |
| **Status**            | ✅ Complete (feat/sprint-80-execution, 2026-09-13)                                                                                                                                                                                                                                   |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Implement the "first prompt decides the model configuration" system: a triage
call (user's picker model at low thinking effort, or a dedicated triage model
if configured) classifies the task as simple/medium/complex/max and picks the
execution model + thinking budget. Providers without thinking support are
treated as default (no thinking); CoT-in-prompt fallback only when explicitly
needed. The loop streams from `stream_chat` with full event emission. OUT OF
SCOPE: TUI, Copilot extension (sprint 79).

**Decisions locked** (harness plan addendum):

- **Triage model**: the user's currently selected picker model, with thinking
  effort set to low and the system prompt aligned for classification; the user
  may override it via `brainiak.json → harness.thinking.triageModel`.
- **Degradation**: provider without thinking support → treated as default (no
  thinking emitted); CoT-in-prompt fallback only when explicitly needed
  (`harness.thinking.cotFallback: "auto" | "always" | "never"`).
- **Per-task, not per-step**: the triage decision is made once per task —
  changing effort per step would invalidate the KV cache (Anthropic renders
  thinking config into the prompt).

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S78-001 — Thinking capability matrix per provider

| Field                | Value                                               |
| -------------------- | --------------------------------------------------- |
| **Ticket ID**        | S78-001                                             |
| **Title**            | Provider thinking capability detection              |
| **Priority**         | P0                                                  |
| **Type**             | Feature                                             |
| **Estimated Effort** | M                                                   |
| **Source Finding**   | Harness plan W3 + decision 4 (graceful degradation) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)  |

#### Context

Thinking APIs differ per provider: Anthropic `output_config.effort` +
adaptive thinking (4.6+), DeepSeek R1 reasoning effort, llama.cpp reasoning
budget, OpenAI reasoning_effort. Providers without any thinking support must
be treated as default (no thinking parameters sent) with an optional
chain-of-thought prompt fallback.

#### Acceptance Criteria

- [ ] `ThinkingCapability` enum on the provider layer: `EffortLevels { low, medium, high, max }`, `BudgetTokens { min, max }`, `None`
- [ ] Detection per provider kind in `brainiak-models` (Anthropic, DeepSeek, OpenAI, Ollama/llama.cpp, vLLM, OpenRouter, custom HTTP)
- [ ] `chat_with_thinking(request, effort)` on the client trait: maps effort to the provider's mechanism; `None`-capability providers ignore the effort parameter silently
- [ ] CoT fallback: when `cotFallback` is `auto` and the task effort is medium+ but the provider has no thinking support, a CoT instruction is appended to the system prompt (`always` forces it, `never` disables)
- [ ] Unit tests per provider kind mapping
- [ ] Run the health check command successfully.

### S78-002 — Triage call: task classification → effort selection

| Field                | Value                                                          |
| -------------------- | -------------------------------------------------------------- |
| **Ticket ID**        | S78-002                                                        |
| **Title**            | Triage router (first prompt decides configuration)             |
| **Priority**         | P0                                                             |
| **Type**             | Feature                                                        |
| **Estimated Effort** | L                                                              |
| **Source Finding**   | Harness plan W3 + decision 1 (user picker model at low effort) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)             |

#### Context

The first prompt of each task is a cheap classification call: the triage model
(default: the user's picker model at low thinking effort; overridable via
`harness.thinking.triageModel`) receives the task text and returns
`{effort: simple|medium|complex|max, rationale}`. The harness maps effort to
the execution model + thinking budget. The decision is made once per task —
never per step — so the KV cache stays stable for the whole session.

#### Acceptance Criteria

- [ ] Triage prompt: task text + compact effort rubric (simple: single-tool lookups; medium: multi-step edits; complex: multi-file refactors; max: architecture-level work)
- [ ] Default triage model = picker model with effort=low; override via `harness.thinking.triageModel`
- [ ] Output parsed defensively (invalid JSON → default `medium`)
- [ ] Triage result emitted as a `thinking {effort, model, rationale}` harness event
- [ ] Effort → execution mapping table in brainiak.json overridable (e.g. simple → same model low effort, max → frontier model)
- [ ] KV-cache guard: triage runs before the context build; the execution session never re-triages mid-task
- [ ] Run the health check command successfully.

### S78-003 — Streaming loop with event emission

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S78-003                                            |
| **Title**            | stream_chat in the loop + event bus                |
| **Priority**         | P0                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | Harness plan W9 (streaming)                        |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The loop currently blocks on `chat()`. Providers expose
`supports_streaming`; the loop switches to `stream_chat` when available and
emits fine-grained events consumed by the headless JSON output, future TUI,
and Copilot extension.

#### Acceptance Criteria

- [ ] Loop uses `stream_chat` for streaming-capable providers (fallback to blocking `chat` otherwise)
- [ ] Token-level streaming surfaced as harness events (throttled batches, not per-token spam)
- [ ] Thinking blocks from thinking-capable providers captured as `thinking {effort, content_digest}` events
- [ ] Interleaved thinking preserved across tool calls where the provider supports it (thinking blocks kept in the message history per Anthropic guidance)
- [ ] Token + cost accounting per session (prompt/completion/cache_read/cache_write) recorded to telemetry
- [ ] Run the health check command successfully.

### S78-004 — Cost + quality metrics report

| Field                | Value                                                 |
| -------------------- | ----------------------------------------------------- |
| **Ticket ID**        | S78-004                                               |
| **Title**            | Per-session metrics: cost, cache hit rate, effort mix |
| **Priority**         | P1                                                    |
| **Type**             | Feature                                               |
| **Estimated Effort** | M                                                     |
| **Source Finding**   | Harness plan success metrics (§7)                     |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)    |

#### Context

The plan's success metrics need measurement: simple-task cost reduction ≥60%
(triage routing), KV hit rate >70%, effort mix distribution. This ticket makes
the numbers visible per session and aggregate.

#### Acceptance Criteria

- [ ] `brainiak sessions report <session_id>`: total tokens, cost estimate, cache hit rate %, effort mix (simple/medium/complex/max counts), tool error rate
- [ ] Aggregate report: `brainiak sessions report --aggregate --last N`
- [ ] Simple-task cost A/B: with triage routing vs forced max effort — the harness logs both numbers when `harness.thinking.metricsAB` is enabled (dev only)
- [ ] Run the health check command successfully.

### S78-005 — Triage routing E2E: cost + accuracy proof

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S78-005                                            |
| **Title**            | E2E: triage routes simple→low, complex→max         |
| **Priority**         | P1                                                 |
| **Type**             | Test                                               |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | Harness plan W3 (routing proof)                    |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The routing proof: with mock models, a simple task ("read file X and tell me
the version") must be triaged `simple` → executed with low effort + cheap
model; a complex task ("refactor module Y across 5 files with tests") must be
triaged `complex` → executed with high effort + frontier model. Token costs
asserted: simple task costs <50% of complex task.

#### Acceptance Criteria

- [ ] Integration test with mock models: simple task → effort=low event, cost < 50% of complex task cost
- [ ] Complex task → effort=high event, thinking blocks present (mock thinking provider)
- [ ] Provider without thinking: effort mapped but no thinking params sent; CoT fallback applies when `cotFallback: always`
- [ ] Triage override: `triageModel` configured → the override model receives the triage call
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-78): adaptive thinking router, streaming loop, cost metrics"

- S78-001: provider thinking capability detection
- S78-002: triage router (first prompt decides configuration)
- S78-003: streaming loop with event emission
- S78-004: per-session cost/cache/effort metrics report
- S78-005: E2E triage routing proof
```
