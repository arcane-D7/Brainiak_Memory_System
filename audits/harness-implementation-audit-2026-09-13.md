# Harness Implementation Audit — 2026-09-13

Branch `feat/sprint-80-execution`, sprints 76–79. Audited security, performance,
and UI (impeccable framework). Evidence gathered by read-only subagents.

---

## 1. Security Audit

| ID  | Severity | Finding                                                                                                                                                                    |
| --- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| S1  | **P1**   | `McpToolProvider::execute` bypasses policy/approval/audit — harness loop can call `write_file`/`terminal_run` with zero friction; `db_path` comes from model-supplied args |
| S2  | **P1**   | Workspace `brainiak.json` `harness.hooks` = arbitrary shell exec (currently inert — HookBus not wired)                                                                     |
| S3  | **P2**   | Hook kill only kills shell, not grandchildren; blocking 50ms poll loop                                                                                                     |
| S4  | **P2**   | AnthropicClient: unbounded `resp.json()` (no 16 MiB cap like OpenAI path); empty API key silently sent; no TLS pinning parity                                              |
| S5  | **P2**   | Anthropic tool-call round-trip broken: `split_messages` drops assistant `tool_calls` → Messages API rejects step 2                                                         |
| S6  | **P2**   | vscode-extension: API key in plaintext settings; `/api/v1/local-key` fetched unauthenticated from arbitrary endpoint                                                       |
| S7  | **P3**   | `search_learning_blocks` `expect()` panic on corrupt row; `CREATE TABLE` on every call; cluster_key `instr` split breaks tool names with `:`                               |
| S8  | **P3**   | Skills name unbounded (filesystem limit); compaction `truncate` byte-slices UTF-8                                                                                          |

## 2. Performance Audit

| ID  | Severity | Finding                                                                                                                              |
| --- | -------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| P1  | **P2**   | `ContextBuilder::build/total_token_estimate/to_chat_messages` re-serialize + clone every section per step → O(n²) over long sessions |
| P2  | **P2**   | Compaction runs a synchronous model call in-loop (extra LLM round-trip per step when over budget)                                    |
| P3  | **P2**   | Compaction can split assistant `tool_calls` from its `tool` results → OpenAI 400 (dangling tool_calls)                               |
| P4  | **P3**   | Trailing `StreamDelta` duplicated in `--json` output                                                                                 |
| P5  | **P3**   | `list_failure_clusters` doesn't create its index on fresh DB (query-first unindexed)                                                 |

## 3. Integration Gaps (functional)

| ID  | Severity | Finding                                                                                                                                           |
| --- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1  | **P2**   | `HarnessLoop` never wires `HookBus`, `memory_store::save_session`, or `maybe_compact` → `brainiak sessions` always empty, compaction is dead code |
| G2  | **P3**   | `McpToolProvider::canonical` gets empty `IndexOutput::default()` → `search_workspace`/`prepare_context_pack` return empty in harness runs         |

## 4. UI Audit (impeccable audit framework)

Stack: custom React 19 SPA, CSS variables (oklch tokens), no MUI.

| #         | Dimension     | Score     | Key Finding                                                                                  |
| --------- | ------------- | --------- | -------------------------------------------------------------------------------------------- |
| 1         | Accessibility | 3/4       | Strong aria/focus-trap/live-regions; heading hierarchy gaps (dialog jumps h1→h3)             |
| 2         | Performance   | 3/4       | Healthy memoization + polling cleanup; no virtualization, index-key usage                    |
| 3         | Responsive    | 1/4       | **Zero breakpoints** except prefers-reduced-motion; minWidth on selects; auto-fit grids only |
| 4         | Theming       | 3/4       | oklch tokens + dark toggle; ThemeProvider no-op; 16 hardcoded hex in 2 files                 |
| 5         | Anti-Patterns | 3/4       | 5 side-stripe borders, 4 backdropFilter blur; no gradient text/purple                        |
| **Total** |               | **13/20** | **Acceptable**                                                                               |

### Anti-pattern verdict

Pass with warnings. Not AI-slop: oklch token system, no purple/gradient-text. But
5 colored side-stripe borders (KnowledgePage:592, MemoryBrowserPage:197,
SkillsPage:92) and 4 backdrop-blur glass panels (TerminalPanel:45,103,
ProjectsPage:177) are the classic tells to remove.

### P1 issues

- No responsive breakpoints (desktop-only UI)
- i18n scaffold inert (0 translations used — hardcoded English)

### P2 issues

- Heading hierarchy (dialogs h3 without h2)
- Array-index keys (TerminalPanel:169, EventMemoryPage:58, AuditPage:209)
- Side-stripe borders + glassmorphism
- No `prefers-color-scheme` auto-dark

## Verdict

**Security**: 2×P1 (policy bypass + hook trust model), 4×P2 — arch is sound, the
harness execution path must enforce the same policy/approval/audit as MCP.

**Performance**: O(n²) context serialization + compaction correctness are the
top risks; both fixable in one pass.

**UI**: 13/20 Acceptable — responsive is the weakest dimension.

---

## Fix Plan (applied next)

### Security

- F1: `McpToolProvider::execute` → load `WorkspacePolicy` + `brainiak_policy::evaluate_tool` before dispatch; reject `db_path` from args; audit event per call
- F2: AnthropicClient — 16 MiB response cap, propagate key resolve error, TLS pinning parity, preserve assistant `tool_calls` in split_messages
- F3: vscode-extension — SecretStorage for API key; only fetch local-key on loopback
- F4: skills name length cap; memory_store `expect()` → error; index creation in list_failure_clusters; cluster_key stored as columns

### Performance

- F5: Cache per-section serialization + token estimate in ContextBuilder (invalidate on set/push)
- F6: Compaction — never split assistant/tool pairs (extend protection to message groups); UTF-8-safe truncate; run after step (not mid)
- F7: Fix duplicated trailing StreamDelta

### Integration

- F8: Wire HookBus + session persistence + maybe_compact into HarnessLoop
- F9: Load real workspace index in `brainiak run`

### UI (impeccable polish/adapt)

- F10: Remove side-stripe borders → background tint/leading icon
- F11: Replace backdrop-blur glass → solid tinted surfaces
- F12: Responsive: add breakpoints (useBreakpoint hook), fluid grids, touch targets ≥44px
- F13: Heading hierarchy in dialogs; auto dark via prefers-color-scheme
