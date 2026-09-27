# Sprint 103 — Harness Runtime Completion

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Harness Runtime Completion |
| **Sprint Goal** | Complete lifecycle events, persistent working set, dashboard adapter, and Autopilot runtime budgets. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P0 |
| **Sprint Type** | Feature + Reliability + Security |
| **Primary Owner** | Harness team |
| **Source** | [Current state](../../docs/current-state.md), beta audit, [harness guide](../../docs/harness.md) |
| **Depends On** | S98, S100, S101 |
| **Status** | ⏳ Planned |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> Every ticket must pass its acceptance criteria and the full health check.

## Sprint Goal Statement

The harness is implemented but not product-complete. This sprint turns its
placeholder session/lifecycle behavior into durable runtime contracts and makes
Autopilot budgets enforceable during execution.

## Health Check Commands

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S103-001 — Persistent working set and lifecycle events

| Field | Value |
|---|---|
| **Ticket ID** | S103-001 |
| **Title** | Durable sessions, checkpoints, branches, queue, and resume |
| **Priority** | P0 |
| **Type** | Feature |
| **Estimated Effort** | XL |
| **Source Finding** | Beta audit limitations |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Active session working set survives process restart and crash recovery.
- [ ] `tool_call_started`, `tool_call_finished`, `checkpoint_created`, branch, queue, cancel, and resume events are emitted and persisted.
- [ ] Dashboard adapter maps all lifecycle events without placeholder actions.
- [ ] Resume validates sequence, workspace, model, policy, and package compatibility.
- [ ] Reconnect resumes from a server-confirmed sequence/cursor and does not invent missing events.
- [ ] Event ordering, deduplication keys, and replay behavior are defined and tested.
- [ ] Replayed lifecycle events cannot duplicate tool calls, approvals, mutations, charges, or checkpoints.
- [ ] Crash/restart and duplicate-event tests pass.
- [ ] Run the health check command successfully.

### S103-002 — Runtime Autopilot budgets and kill semantics

| Field | Value |
|---|---|
| **Ticket ID** | S103-002 |
| **Title** | Enforce cost, token, time, mutation, and tool budgets |
| **Priority** | P0 |
| **Type** | Security + Reliability |
| **Estimated Effort** | L |
| **Source Finding** | Autopilot product gap; technical decisions |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Runtime enforces token, cost, wall-clock, tool-call, and mutation budgets.
- [ ] Budget exhaustion produces a structured terminal event and recoverable state.
- [ ] Kill switch cancels provider, tool, subprocess, and pending hook work.
- [ ] Destructive mutations require policy-approved checkpoints.
- [ ] Budget decisions are observable without leaking prompt, keys, or workspace content.
- [ ] Run the health check command successfully.

### S103-003 — Complete dashboard harness adapter

| Field | Value |
|---|---|
| **Ticket ID** | S103-003 |
| **Title** | Replace harness adapter stub with full SSE/tool-event contract |
| **Priority** | P1 |
| **Type** | Feature |
| **Estimated Effort** | L |
| **Source Finding** | Beta audit limitation |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] Dashboard can select gateway or harness transport through capability negotiation.
- [ ] Thinking, tools, approvals, diffs, terminal, checkpoints, errors, usage, and completion events render consistently.
- [ ] Cancel/retry/reconnect behavior is idempotent and tested with event cursors and deduplication.
- [ ] Fallback to gateway mode is explicit, preserves terminal state, and cannot replay a mutation already accepted by harness.
- [ ] Harness unavailable state falls back cleanly to gateway mode.
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-103): complete harness runtime contracts and budgets"
```
