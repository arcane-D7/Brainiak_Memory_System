# Sprint 77 — P1 Harness Memory: Self-Improvement, Sessions, Compaction

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                                                                                                     |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Harness Memory — Self-Improvement, Sessions, Compaction                                                                                                                                                                                                                                   |
| **Sprint Goal**       | Make the harness learn and persist: failure memory distilled into condensed learning blocks (cross-referenced with official docs and web research), a user-accessible skill library, resumable SQLite-backed sessions, and token-budget compaction that never discards failures or goals. |
| **Duration Estimate** | ~2.5 weeks                                                                                                                                                                                                                                                                                |
| **Priority**          | P1                                                                                                                                                                                                                                                                                        |
| **Sprint Type**       | Feature                                                                                                                                                                                                                                                                                   |
| **Primary Owner**     | Brainiak core team                                                                                                                                                                                                                                                                        |
| **Source**            | [Harness expansion plan](../../docs/harness-expansion-plan.md), sections W4, W5, W6                                                                                                                                                                                                       |
| **Depends On**        | Sprint 76                                                                                                                                                                                                                                                                                 |
| **Status**            | ✅ Complete (feat/sprint-80-execution, 2026-09-13)                                                                                                                                                                                                                                        |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Give the harness its memory moat. Failed attempts are stored as clustered
episodes (error, category, language, tool, stack digest); when a cluster hits
the retention threshold the system automatically distills it into a condensed
learning block, cross-referencing official documentation and web research to
raise the quality of the distilled lesson. Consolidated skills live in a
dedicated, always-indexed, user-accessible location. Sessions persist to SQLite
with resume; compaction runs when the token budget is exceeded, never touching
failures or goals. OUT OF SCOPE: thinking router (sprint 78), TUI/Copilot
(sprint 79).

**Decisions locked** (harness plan addendum):

- **Skill library location**: dedicated folder `~/.brainiak/skills/` — always
  indexed by the workspace indexer, human-readable files, user-editable.
- **Failure memory format**: clustered episodes storing error, category,
  language, tool, args digest, stack digest. Distillation threshold:
  `failureRetentionPerClass` (default 25) similar episodes per class.
- **Distillation quality gate**: the distillation step cross-references
  official documentation and web search results before writing the condensed
  learning block; the block cites its sources.
- **Thinking degradation**: providers without thinking support are treated as
  default (no thinking); CoT-in-prompt fallback only when explicitly needed.
- **brainiak.json `harness.memory` schema**:
  ```jsonc
  "memory": {
    "selfImprovement": false,             // opt-in master switch
    "failureRetentionPerClass": 25,       // distill when a class hits this
    "skillLibraryPath": "~/.brainiak/skills",
    "distillation": {
      "crossReferenceDocs": true,         // fetch official docs during distillation
      "webResearch": true                 // allow web search during distillation
    }
  }
  ```

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S77-001 — Failure memory: clustered episode storage

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S77-001                                            |
| **Title**            | Failure episodes with clustering fields            |
| **Priority**         | P0                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | L                                                  |
| **Source Finding**   | Harness plan W4 + decision 3 (agglomerated format) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

Manus and ExpeL found that keeping failures in context/memory is the cheapest
accuracy lever. Brainiak stores failed tool calls as structured episodes:
tool, error message, error class, language detected, args digest, stack digest
— clustered by (tool, error_class) so similar failures aggregate instead of
piling up.

#### Acceptance Criteria

- [ ] `failure_episodes` table in brainiak-storage: tool, error_class, error_message, language, args_digest, stack_digest, task_context_summary, created_at, episode_cluster_key (tool+error_class)
- [ ] Harness writes a failure episode on every `ToolResponse` error when `memory.selfImprovement` is enabled (opt-in, default off)
- [ ] Clustering query: episodes grouped by cluster_key with counts
- [ ] Semantic injection: the ContextBuilder (sprint 76) injects top-k relevant failure episodes into the Failures section via embedding similarity on task+error text (uses existing brainiak-memory hybrid search)
- [ ] Master switch respected: `selfImprovement: false` writes nothing (test)
- [ ] Run the health check command successfully.

### S77-002 — Automatic distillation into condensed learning blocks

| Field                | Value                                                    |
| -------------------- | -------------------------------------------------------- |
| **Ticket ID**        | S77-002                                                  |
| **Title**            | Failure distillation with docs/web cross-reference       |
| **Priority**         | P0                                                       |
| **Type**             | Feature                                                  |
| **Estimated Effort** | XL                                                       |
| **Source Finding**   | Harness plan W4 + decision 3 (distillation quality gate) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)       |

#### Context

When a failure cluster reaches `failureRetentionPerClass` episodes, a
distillation job condenses them into a single learning block. Quality gate:
the distillation prompt includes relevant excerpts from official documentation
(fetching from the erroring tool/library's documented sources when URLs are
known) and web search results, so the lesson is grounded in authoritative
material — not just the model's prior.

#### Acceptance Criteria

- [ ] Distillation trigger: cluster count ≥ threshold → background job enqueued
- [ ] Distillation prompt: all episodes in the cluster + official docs excerpts (when available) + web search results (when `webResearch: true`) + instruction to produce a condensed learning block with: root cause pattern, correct approach, prevention rule, source citations
- [ ] Learning block stored as a first-class memory (searchable via the same hybrid search) tagged `learning:{tool}:{error_class}` with `sources:` list
- [ ] Distilled clusters marked distilled; original episodes retained for audit but excluded from further distillation triggers
- [ ] Distillation respects opt-out: disabled when `selfImprovement: false`
- [ ] Unit test with a mock model: 25 mock episodes → one learning block with sources list
- [ ] Run the health check command successfully.

### S77-003 — Skill library: dedicated folder, always indexed, user-accessible

| Field                | Value                                                               |
| -------------------- | ------------------------------------------------------------------- |
| **Ticket ID**        | S77-003                                                             |
| **Title**            | Skill library at ~/.brainiak/skills/                                |
| **Priority**         | P1                                                                  |
| **Type**             | Feature                                                             |
| **Estimated Effort** | L                                                                   |
| **Source Finding**   | Harness plan W4 (Voyager pattern) + decision 3 (dedicated location) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)                  |

#### Context

Consolidated skills need a home the user can browse, edit, and trust: a plain
folder of markdown files (one per skill: description, code/command, verification
status, usage count). The folder is always indexed by the workspace indexer so
skills surface in semantic search, and always injected as candidates in the
ContextBuilder Skills section.

#### Acceptance Criteria

- [ ] Default path `~/.brainiak/skills/` (overridable via `brainiak.json → memory.skillLibraryPath`), created on harness init
- [ ] Skill file format: markdown with frontmatter (name, description, language, verification status, usage count, created/updated)
- [ ] Skills promoted Candidate → Approved only after a successful verification run (tool call or command executed successfully once)
- [ ] The folder is registered as an always-indexed location: skills appear in `search_workspace` results and in the ContextBuilder Skills section
- [ ] User-editable: manual edits are picked up on the next index pass
- [ ] Run the health check command successfully.

### S77-004 — Session persistence + resume

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S77-004                                            |
| **Title**            | SQLite sessions, resume, checkpoints               |
| **Priority**         | P0                                                 |
| **Type**             | Feature                                            |
| **Estimated Effort** | L                                                  |
| **Source Finding**   | Harness plan W5                                    |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The loop currently keeps messages in memory only. Sessions persist per
SessionId to SQLite (rusqlite already a dependency) so a task can be resumed
after a crash or on demand, and so failure-memory distillation has real
session context to mine.

#### Acceptance Criteria

- [ ] `harness_sessions` table: session_id, task, workspace_id, status (running/completed/failed/max_steps), created_at, updated_at
- [ ] `harness_session_events` table: session_id, seq, event JSON (the same events emitted by S76-006)
- [ ] `brainiak run --resume <session_id>` rebuilds the ContextBuilder from stored events and continues the loop
- [ ] Automatic session listing: `brainiak sessions list [--limit N]`
- [ ] Crash-safe: events flushed per step (no batch buffering) so a kill -9 loses at most one step
- [ ] Run the health check command successfully.

### S77-005 — Compaction with protected sections

| Field                | Value                                                            |
| -------------------- | ---------------------------------------------------------------- |
| **Ticket ID**        | S77-005                                                          |
| **Title**            | Token-budget compaction (failures/goals immune)                  |
| **Priority**         | P0                                                               |
| **Type**             | Feature                                                          |
| **Estimated Effort** | L                                                                |
| **Source Finding**   | Harness plan W6 (CompactionMarker type already in brainiak-core) |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13)               |

#### Context

Long sessions exceed the token budget. Compaction summarizes the oldest tool
outputs via the model and replaces them with `CompactionMarker` entries — but
Manus/Anthropic rules apply: failure episodes, the Todo (goal recitation), and
the last N messages are immune; everything else is fair game.

#### Acceptance Criteria

- [ ] Trigger: ContextBuilder total estimate > configured budget (default from model context window × 0.8)
- [ ] Compaction: oldest Messages-section tool outputs summarized via a model call; replaced by CompactionMarker entries referencing the session event log
- [ ] Protected: Failures section, Todo section, and last 4 messages never compacted
- [ ] `brainiak.json → harness.compaction` knobs: enabled (default true), budget tokens
- [ ] Unit test: budget exceeded → markers written, protected sections intact, total under budget
- [ ] Run the health check command successfully.

### S77-006 — Failure injection E2E: the harness learns

| Field                | Value                                              |
| -------------------- | -------------------------------------------------- |
| **Ticket ID**        | S77-006                                            |
| **Title**            | E2E: failure → distill → inject → avoid repeat     |
| **Priority**         | P1                                                 |
| **Type**             | Test                                               |
| **Estimated Effort** | M                                                  |
| **Source Finding**   | Harness plan W4 (the moat proof)                   |
| **Status**           | ✅ Complete (feat/sprint-80-execution, 2026-09-13) |

#### Context

The moat proof: with a mock model, run a task that fails on tool X with error
class E, let the cluster distill, then run a similar task — the ContextBuilder
must inject the learning block, and the mock model's second run must not
repeat the failed call (asserted via the mock's call sequence).

#### Acceptance Criteria

- [ ] Integration test: task 1 fails (mock), episodes written, cluster distilled (mock distiller), task 2 (similar prompt) receives the learning block in the Failures section, mock model avoids the failing call
- [ ] The same test with `selfImprovement: false` shows NO injection (negative control)
- [ ] Test runs in CI without network (mock docs/web fetchers)
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-77): harness memory — failure distillation, skill library, sessions, compaction"

- S77-001: failure episodes with clustering fields
- S77-002: failure distillation with docs/web cross-reference
- S77-003: skill library at ~/.brainiak/skills/
- S77-004: SQLite sessions, resume, checkpoints
- S77-005: token-budget compaction with protected sections
- S77-006: E2E failure-learning proof
```
