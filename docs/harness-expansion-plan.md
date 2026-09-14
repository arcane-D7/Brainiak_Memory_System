# Brainiak Harness — Expansion Plan & Research

> Research + implementation plan for evolving Brainiak from a memory/tool
> provider into a complete, maximally-autonomous agent harness.
> Inspirations: **Hermes** (Nous Research), **DeepSeek** harness, **Manus**,
> **Claude Code**, **OpenHands**, **Voyager**, **ExpeL**.
> Date: 2026-09-12. Research-grounded (sources at the end).

---

## 0. Executive summary

Brainiak today is a **tool provider + memory system + external-harness enhancer**.
The plan turns it into a **first-class harness** while keeping every existing
surface (MCP server, REST API, IDE integrations) fully functional — the harness
is a **new consumer** of the existing tool registry, not a replacement.

Core idea the whole plan is built on:

> **Context as a Variable.** The context is not a transcript — it is a
> _state object_ the harness programs: what goes in, in which order, at which
> cache breakpoint, with which tools masked, with which memories injected.
> Brainiak already has the hard part (semantic search + fluid context packing);
> the harness exposes it as a programmable primitive with KV-cache discipline.

Design constraints:

- **Modular**: every capability lives in its own crate/feature; the core stays
  functional with `--no-default-features` style exclusion of the harness.
- **Decoupled**: the harness _consumes_ the MCP tool registry and the memory
  system via the same public APIs any external client would use.
- **Opt-in**: all self-improvement writes are behind consent (same principle as
  the crash-reporting opt-in).

---

## 1. Research findings (state of the art, 2026)

### 1.1 What the best harnesses share

| Harness         | Signature technique                                                                                                                                                                                                                                                    |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Manus**       | KV-cache-first context design; file system as ultimate context; tool **masking via logit prefilling** (never remove tools); `todo.md` attention recitation each step; **errors kept in context** ("erasing failure removes evidence"); ~100:1 input:output token ratio |
| **Claude Code** | Interleaved thinking between tool calls; auto-compaction; CLAUDE.md memory; plan mode; checkpointing                                                                                                                                                                   |
| **Hermes**      | One agent + one memory across every surface (Telegram/Discord/CLI); auto-generated skills; isolated subagents with own terminals; scheduled unattended runs                                                                                                            |
| **SWE-agent**   | Agent-Computer Interface: tool shapes designed for model ergonomics measurably dominate benchmark scores                                                                                                                                                               |
| **OpenHands**   | Event-stream architecture; sandboxed execution; pluggable agents                                                                                                                                                                                                       |
| **Kimi K2**     | Agentic data synthesis + joint RL in real/synthetic environments; 65.8% SWE-bench Verified without extended thinking                                                                                                                                                   |

### 1.2 Techniques with scientific backing

| Technique                                                                  | Evidence                                                                                                                                                                                                        |
| -------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Failure memory** — keep failed attempts + stack traces in context        | Manus: shifts the model's prior away from repeating the mistake. ExpeL (AAAI-24): mines successes _and_ failures for transferable insights                                                                      |
| **Reflection loops** — verbal self-reflection in episodic memory           | Reflexion: 91% vs 80% pass@1 HumanEval; DeepSeek-R1 shows reflection emerges from RL                                                                                                                            |
| **Skill library** — executable, verified code snippets reused across tasks | Voyager: 3.3× more unique items; skills transfer to new worlds                                                                                                                                                  |
| **Memory evolution** — new memories trigger updates of historical ones     | A-MEM (NeurIPS 2025) Zettelkasten networks                                                                                                                                                                      |
| **Hierarchical memory paging**                                             | MemGPT/Letta: main context ↔ external storage, self-directed via function calls                                                                                                                                 |
| **Adaptive thinking budgets** — model decides effort per step              | Anthropic 4.6+ adaptive thinking + `output_config.effort`; s1 budget-forcing lifts AIME24 50%→57%                                                                                                               |
| **KV-cache discipline**                                                    | Manus: cached vs uncached input = **10× cost gap** ($0.30 vs $3.00/MTok). Rules: stable prefix, append-only, deterministic serialization, tools never removed (masked instead), ≤4 cache breakpoints, 5-min TTL |
| **Self-consistency** — sample N reasoning paths, marginalize               | +17.9% GSM8K                                                                                                                                                                                                    |
| **Attention recitation** — rewrite todo.md at context end each step        | Manus: counters lost-in-the-middle over ~50-step loops                                                                                                                                                          |

Sources: [Manus blog](https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus), [SWE-agent](https://arxiv.org/abs/2405.15793), [OpenHands](https://arxiv.org/abs/2407.16741), [Reflexion](https://arxiv.org/abs/2303.11366), [DeepSeek-R1](https://arxiv.org/abs/2501.12948), [Voyager](https://arxiv.org/abs/2305.16291), [ExpeL](https://arxiv.org/abs/2308.10144), [A-MEM](https://arxiv.org/abs/2502.12110), [MemGPT](https://arxiv.org/abs/2310.08560), [Anthropic thinking](https://platform.claude.com/docs/en/build-with-claude/extended-thinking), [s1](https://arxiv.org/abs/2501.19393), [Self-consistency](https://arxiv.org/abs/2203.11171), [Anthropic caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching).

### 1.3 Copilot integration paths (VS Code)

Three levels of integration, all official APIs:

1. **Language Model Tools API** (cheapest): `contributes.languageModelTools` +
   `vscode.lm.registerTool` — Brainiak tools (memory search, context pack)
   become tools _inside_ Copilot's own agent mode. Copilot runs the loop;
   Brainiak supplies the memory + tools.
2. **MCP server** (already shipped): same as (1) via MCP protocol.
3. **Chat Participant API** (full harness): `vscode.chat.createChatParticipant`
   — Brainiak owns the entire loop (its own harness) inside Copilot Chat,
   with streaming, slash commands, follow-ups. This is the "use Brainiak
   instead of the built-in Copilot harness" mode the user wants.

---

## 2. Brainiak today vs the harness target

| Capability                               | Best harnesses           | Brainiak now                                 | Gap                             |
| ---------------------------------------- | ------------------------ | -------------------------------------------- | ------------------------------- |
| Agent loop (dispatch, max steps, finish) | ✅                       | ✅ `run_managed_agent` (but only 3 tools)    | Wire registry                   |
| Tool breadth                             | 15–30                    | 25 MCP tools (not wired into loop)           | **Gap 1**                       |
| Permissions                              | modes+allowlists         | ✅ strongest surface (Policy/Sandbox/Redact) | allowlist persistence           |
| Context packing                          | cache-aware              | ✅ ContextPack semantic+fluid                | **Gap 2** (cache discipline)    |
| Memory/self-improvement                  | skills+failure memory    | ✅ memory system exists                      | **Gap 3** (harness integration) |
| Adaptive thinking                        | per-step budgets         | model-agnostic client                        | **Gap 4**                       |
| Sessions                                 | JSONL+resume+checkpoints | in-memory only (types exist)                 | **Gap 5**                       |
| Compaction                               | auto-compaction          | CompactionMarker type exists, unused         | **Gap 6**                       |
| Hooks                                    | pre/post tool events     | none                                         | **Gap 7**                       |
| Surfaces                                 | TUI+IDE+headless         | IDE configs only                             | **Gap 8**                       |
| Speed                                    | KV-cache 10×             | not addressed                                | **Gap 9**                       |

---

## 3. Architecture: the `brainiak-harness` crate (new, feature-gated)

```
brainiak-harness (new crate, default feature OFF in workspace apps)
├── loop.rs          the agent loop (consumes ToolRegistry, not hardcoded tools)
├── context.rs       Context-as-a-Variable: sections, ordering, cache breakpoints
├── thinking.rs      adaptive thinking router (triage → effort levels)
├── memory.rs        self-improvement: failure memory, skill library, insights
├── sessions.rs      persistence, resume, checkpoints (SQLite via brainiak-storage)
├── hooks.rs         lifecycle event bus (before/after tool, session end)
├── copilot.rs       VS Code extension bridge (participant + tools modes)
└── headless.rs      `brainiak run --task` JSON in/out
```

**Dependency rule (decoupling guarantee):**
`brainiak-harness` depends on `brainiak-core`, `brainiak-storage`,
`brainiak-memory`, `brainiak-models`, `brainiak-tool-registry` — never the
reverse. Every existing crate compiles and works with the harness crate
removed. The harness is enabled in the CLI via a cargo feature:

```toml
# apps/cli/Cargo.toml
[features]
default = ["harness"]
harness = ["dep:brainiak-harness"]
```

`brainiak run` exists only with the feature; `brainiak api`, `brainiak mcp`,
memory, policies — everything else — is untouched.

---

## 4. The nine workstreams

### W1 — Unified tool registry (`brainiak-tool-registry`, new crate) — GAP 1

Extract the tool dispatch from `brainiak-mcp` into a standalone registry keyed
by `ToolRequest`/`ToolResponse` (already in `brainiak-core`). Both the MCP
server and the harness loop consume it. Result: the loop instantly gains all
25 tools + TodoWrite/fuzzy-edit/glob/grep when added.

- `ToolRegistry::register(tool: ToolDef, handler: HandlerFn)`
- `ToolRegistry::execute(ToolRequest) -> ToolResponse` (policy-gated)
- MCP server becomes a _transport_ over the registry (no logic change)
- Effort: **M** | Unlocks: everything else

### W2 — Context-as-a-Variable + KV-cache discipline — GAP 2 + 9

`context.rs` models the context as ordered **sections** with cache semantics:

```rust
pub enum Section {
    Tools,            // pinned front — changes invalidate everything (Manus rule)
    SystemPrompt,     // pinned, stable
    Memory,           // injected from brainiak-memory (semantic, fluid)
    WorkspaceFacts,   // AGENTS.md-equivalents
    Failures,         // failure memory (kept, never erased — Manus finding)
    Todo,             // attention recitation — rewritten every step
    Messages,         // append-only transcript
}
```

Rules enforced by the builder:

- **Stable prefix ordering**: section order is fixed; timestamps never at front;
  deterministic JSON serialization (sorted keys).
- **Append-only messages**: never rewrite history; mask via state machine.
- **Cache breakpoints**: emit `cache_control` markers at Tools / SystemPrompt /
  Memory boundaries (≤4, per Anthropic); 5-min TTL budget accounted.
- **Restorable compression**: tool outputs >25k tokens dropped to
  path+summary (file-system-as-context, restorable via a `read` call).
- **KV hit-rate metric**: log cache_read vs cache_write tokens per call —
  the harness's #1 production metric (Manus 10× rule).

Effort: **M** | Unlocks: 10× cost/latency, Manus-grade context engineering.

### W3 — Adaptive thinking router (the "first prompt decides") — GAP 4

`thinking.rs`: before each task, a **cheap triage call** (fast model, low
budget) classifies the task:

```
simple  → low effort, short budget, cheap model      (~80% of traffic)
medium  → medium effort, interleaved thinking
complex → high effort, big budget, frontier model
max     → frontier model, max budget, self-consistency (N samples)
```

Key insight from research: **changing thinking effort invalidates the KV
cache** (it's rendered into the prompt). Mitigation: the triage decision is
made _once per task_, not per step — so cache stays stable within a task.
Provider mapping: Anthropic `output_config.effort`, DeepSeek R1 reasoning
effort, local models via llama.cpp `--reasoning-budget`.

- Effort: **M** | Unlocks: cost reduction ~60-80% on simple traffic, accuracy
  on complex traffic (s1 evidence)

### W4 — Self-improvement memory (the Brainiak-native moat) — GAP 3

`memory.rs` — three memory types, all flowing into the existing memory system:

1. **Failure memory** (Manus principle): failed tool calls + errors stay in
   context AND are written as episodes tagged `failure:{tool}:{error_class}`.
   On similar future tasks, the context packer injects the top-k relevant
   failures ("you failed this way before").
2. **Skill library** (Voyager): verified code snippets / command sequences
   stored as `WorkflowSkill` (type already exists!) with a verify step before
   promotion from Candidate → Approved.
3. **Insight extraction** (ExpeL): after each session, a cheap model call
   distills wins+losses into natural-language insights; A-MEM-style evolution —
   inserting a new insight triggers review/update of related old insights
   (Brainiak's `find_duplicate_facts_db` + merge already implement the core).

Consent: all writes gated by `telemetry.crashReports`-style opt-in +
`brainiak.json` key `memory.selfImprovement`.

- Effort: **M** | Unlocks: the moat — no external harness has Brainiak's
  memory substrate

### W5 — Sessions + resume — GAP 5

`sessions.rs`: persist the loop transcript per SessionId (SQLite,
`brainiak-conversations`); `--resume <id>` rebuilds context via W2's builder;
checkpoints before destructive tools (git stash / shadow copy).

- Effort: **M**

### W6 — Compaction — GAP 6

When the token estimate exceeds the budget: summarize oldest tool outputs via
the model, write `CompactionMarker` (type exists), keep failures + todo
immune to compaction (Manus/Anthropic rule: errors and goals stay).

- Effort: **M** | Depends on W2 (sections make this trivial — compact
  Messages section only)

### W7 — Hooks — GAP 7

`hooks.rs`: trait with `on_session_start`, `on_before_tool`, `on_after_tool`,
`on_task_complete`, `on_error`. Default subscribers: audit log, telemetry,
policy. User hooks via brainiak.json (`"hooks": { "afterTool": "cmd" }`).

- Effort: **M**

### W8 — Surfaces — GAP 8

- **Headless** (S): `brainiak run --task "..." --json` — the cheapest credible
  harness. Wraps the loop; JSON events on stdout; CI-friendly.
- **TUI** (L, later): ratatui streaming REPL over the W7 event bus.
- **Copilot Chat** (M): VS Code extension registering BOTH
  (a) `vscode.lm.registerTool` for memory/context tools inside Copilot's agent
  mode, and (b) a **Chat Participant** `@brainiak` that runs the full
  Brainiak harness loop inside Copilot Chat (streaming via the Chat
  Participant API). The user picks: Copilot's harness with Brainiak tools,
  or Brainiak's harness inside Copilot Chat.
- Effort: S + L + M

### W9 — Streaming + model routing — GAP 5 (loop side)

Replace the loop's blocking `chat()` with `stream_chat` (exists on
`ResilientModelClient`); emit loop events (tool start/end, thinking, tokens)
consumed by TUI/API/extension. Token + cost accounting per session via
telemetry.

- Effort: **M**

---

## 5. Implementation order (phases)

| Phase                             | Workstreams                 | Outcome                                                  | Effort      |
| --------------------------------- | --------------------------- | -------------------------------------------------------- | ----------- |
| **P1 — Minimal credible harness** | W1 + W2(core) + W8-headless | `brainiak run --task` with 25 tools, cache-aware context | M+S+M(core) |
| **P2 — Memory moat**              | W4 + W5 + W6                | self-improving, resumable, compaction-safe               | M+M+M       |
| **P3 — Intelligence**             | W3 + W9                     | adaptive thinking, streaming, cost drop                  | M+M         |
| **P4 — Surfaces**                 | W7 + W8(TUI+Copilot)        | hooks, TUI, Copilot Chat integration                     | M+L+M       |

Each phase ships value standalone. The harness feature flag keeps the core
shippable at every point.

---

## 6. Decoupling guarantees (hard rules)

1. `brainiak-harness` is a leaf consumer — no crate depends on it.
2. Every harness capability degrades gracefully: config file absent →
   defaults; memory opt-out → no self-improvement writes; feature off →
   `brainiak run` doesn't exist but everything else does.
3. The MCP server and REST API are _unaffected_ — they keep serving the same
   registry the harness uses (one registry, N transports).
4. The Copilot extension is a separate VS Code extension package that talks to
   the harness via REST/SSE (not in-process) — it can be installed/uninstalled
   independently.

---

## 7. Success metrics

| Metric                                      | Target                                                |
| ------------------------------------------- | ----------------------------------------------------- |
| KV-cache hit rate (cache_read/cache_total)  | >70% on steady-state sessions                         |
| Simple-task cost reduction (triage routing) | ≥60% vs always-max-effort                             |
| Task success after failure-memory injection | measurably higher than without (A/B via session logs) |
| Session resume fidelity                     | full context rebuild in <2s                           |
| Skill library hit rate                      | >30% of tasks reuse a stored skill by P3              |

---

## 8. Sources

- Manus — Context Engineering for AI Agents: KV-cache, masking, FS-as-context, recitation, failure retention — https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus
- SWE-agent — Agent-Computer Interface — https://arxiv.org/abs/2405.15793
- OpenHands — event-stream platform (ICLR 2025) — https://arxiv.org/abs/2407.16741
- Reflexion — verbal reflection memory — https://arxiv.org/abs/2303.11366
- DeepSeek-R1 — reflection via RL — https://arxiv.org/abs/2501.12948
- Voyager — skill library — https://arxiv.org/abs/2305.16291
- ExpeL — experiential insights (AAAI-24) — https://arxiv.org/abs/2308.10144
- A-MEM — Zettelkasten memory evolution (NeurIPS 2025) — https://arxiv.org/abs/2502.12110
- MemGPT/Letta — hierarchical memory — https://arxiv.org/abs/2310.08560
- Anthropic extended thinking / adaptive effort — https://platform.claude.com/docs/en/build-with-claude/extended-thinking
- Anthropic prompt caching — breakpoints, TTL, invalidation — https://platform.claude.com/docs/en/build-with-claude/prompt-caching
- s1 — budget forcing — https://arxiv.org/abs/2501.19393
- Self-consistency — https://arxiv.org/abs/2203.11171
- Kimi K2 tech report — https://arxiv.org/abs/2507.20534
- Hermes (Nous Research) — https://hermes-agent.nousresearch.com/
- VS Code Chat Participant API — https://code.visualstudio.com/api/extension-guides/ai/chat
- VS Code Language Model Tools API — https://code.visualstudio.com/api/extension-guides/ai/tools
