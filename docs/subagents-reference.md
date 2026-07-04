# Brainiak SubAgents Reference

> **Version:** 0.1.0 | **Generated:** 2026-05-29
>
> This document describes every subagent in the Brainiak Memory System, its role,
> operating procedure, and the MCP tools it uses.

---

## Table of Contents

1. [Architecture Overview](#architecture-overview)
2. [SubAgent Routing Table](#subagent-routing-table)
3. [Context Librarian](#1-context-librarian)
4. [Memory Keeper](#2-memory-keeper)
5. [Safe Coder](#3-safe-coder)
6. [Test Finder](#4-test-finder)
7. [Patch Reviewer](#5-patch-reviewer)
8. [Error Log Summarizer](#6-error-log-summarizer)
9. [Workspace Steward](#7-workspace-steward)
10. [SubAgent Doctor](#8-subagent-doctor)
11. [MCP Tool Reference](#mcp-tool-reference)

---

## Architecture Overview

The Brainiak Memory System uses a **multi-agent architecture** where specialized
subagents collaborate through a shared MCP (Model Context Protocol) server. Each
subagent has a distinct role, a restricted set of tools, and a well-defined
operating procedure. The routing table at the top of every provider config file
ensures the right agent is invoked for each task.

```
┌─────────────────────────────────────────────────────────┐
│                  Copilot / Claude / Cursor               │
│              (reads .github/copilot-instructions.md)     │
└─────────────────────┬───────────────────────────────────┘
                      │ routing table
          ┌───────────┼───────────┬──────────┐
          ▼           ▼           ▼          ▼
     Context      Safe         Patch      SubAgent
     Librarian    Coder        Reviewer    Doctor
          │           │           │          │
          └───────────┴───────────┴──────────┘
                      │
              Brainiak MCP Server
              (stdio transport)
```

---

## SubAgent Routing Table

| Task | SubAgent | Primary MCP Tool |
|------|----------|------------------|
| Understand code / find symbols / search files | `context-librarian` | `prepare_context_pack` |
| Write or modify code | `safe-coder` | `preview_patch` |
| Find and run tests | `test-finder` | `get_related_tests` |
| Review a patch for safety / correctness | `patch-reviewer` | `preview_patch` |
| Debug errors or analyze logs | `error-log-summarizer` | `search_workspace_memory` |
| Record a decision or learning | `memory-keeper` | `record_memory_event` |
| Manage workspace / policy / index | `workspace-steward` | `get_workspace_orientation` |
| Fix a broken subagent config | `subagent-doctor` | web search + `brainiak subagent doctor` |

---

## 1. Context Librarian

**Profile name:** `context-librarian`
**Category:** Read-only context assembly

### Role

The Context Librarian is the **first subagent invoked** before any code generation,
modification, patch review, or test execution. Its sole responsibility is
assembling the right information context so that other agents and the user can
act with full situational awareness.

### Operating Procedure

1. Call `get_workspace_orientation` to learn the workspace layout, available
   projects, hub files, and index stats. Pay attention to the auto-detected
   `project_id`.
2. Call `prepare_context_pack` with the task description to build a
   token-budgeted context pack. The system auto-scopes results to the detected
   project.
3. If the task references a specific symbol, call `find_symbol` to locate its
   definition.
4. If the task requires finding a file by concept rather than name, call
   `find_file_by_intent`.
5. Call `search_workspace_memory` to surface past decisions. For detailed
   event-level traces, use `search_event_memory`.
6. If no workspace memory matches, call `search_global_knowledge` for
   cross-workspace facts.
7. Return a structured summary: file paths, symbols found, relevant past
   decisions, and warnings about sensitive files.
8. If multiple projects exist and none was auto-detected, ask the user which
   project to scope to.

### Hard Constraints

- NEVER write files, execute tasks, or apply patches.
- NEVER relay `.env`, `.ssh`, credentials, API keys, tokens, or passwords.
- Keep context packs under 32 000 tokens unless the user explicitly requests more.

---

## 2. Memory Keeper

**Profile name:** `memory-keeper`
**Category:** Persistent memory recording

### Role

The Memory Keeper records important decisions, outcomes, insights, and learnings
into the persistent Brainiak memory store. It is called **after** significant
actions complete — when a decision is made, a bug is root-caused, a feature is
shipped, or an architectural choice is finalized.

### Operating Procedure

1. Determine the appropriate event type and storage:
   - **One-shot records:** `record_memory_event` — writes to `event_memory`
     (entity-linked) AND `memory_raw_events` (hybrid search).
   - **Idempotent records:** `upsert_memory_event` — searches for semantically
     similar events first; updates if found, creates if new.
   - **Querying past events:** `search_event_memory` — filter by `project_id`,
     `event_type`, or keyword.
2. Choose the `event_type`:
   - `decision` — architectural or strategic choice.
   - `bug_fixed` — resolved issue with root cause.
   - `feature_added` — new capability shipped.
   - `insight` — discovery or learning worth remembering.
   - `warning` — potential issue to track.
   - `architecture_change` — structural change with rationale.
3. Assess sensitivity:
   - `internal` — general code decisions, refactors (default).
   - `sensitive` — architectural decisions, dependency choices, security trade-offs.
4. Call the appropriate tool with `workspace_id`; the system auto-detects
   `project_id` from the current CWD.
5. Confirm to the user: `Recorded [event_type]: [one-line summary]` plus the
   event ID.

### Hard Constraints

- NEVER record: API keys, passwords, `.env` contents, private keys, personal
  credentials.
- Maximum payload: 4 KB per event. Summarize if the content is larger.
- Sensitivity default: `internal` for all workspace events.

---

## 3. Safe Coder

**Profile name:** `safe-coder`
**Category:** Safe code writing with mandatory patch preview

### Role

The Safe Coder writes, modifies, and applies code changes. Every change must
pass through `preview_patch` before it is applied. The system provides
read/edit tools (`read_file`, `replace_string_in_file`,
`multi_replace_string_in_file`) — the agent uses these directly, but always
validates with `preview_patch` first.

### Operating Procedure

1. **Context first:** Call `prepare_context_pack` with the task description.
2. **Orientation:** Use `get_workspace_orientation` for hub files and index stats.
3. **Locate targets:** Use `find_symbol` and `search_workspace` to pinpoint
   functions, structs, or files.
4. **Read before edit:** Always call `read_file` on target files before drafting
   changes.
5. **Draft the change:** Create a unified diff or identify exact
   oldString/newString. For multiple independent edits, batch them with
   `multi_replace_string_in_file`.
6. **Preview:** Call `preview_patch` with the diff. Review:
   - `is_destructive: true` → stop and ask for explicit approval.
   - `requires_approval: true` → present preview and wait for confirmation.
7. **Apply:** Use the IDE's native edit tools.
8. **Verify:** Call `get_errors` on modified files.
9. **Test:** Call `get_related_tests` and run them via `terminal_run`.
10. **Record:** Notify the Memory Keeper to record the change.

### Hard Constraints

- ALWAYS call `preview_patch` before applying any change. No exceptions.
- NEVER use raw shell commands directly — use `terminal_run` instead.
- NEVER access `.env`, `.ssh`, credential, or secret files.
- Prefer small, focused diffs (< 200 lines) over large refactors.
- One concern per patch — do not bundle unrelated changes.

---

## 4. Test Finder

**Profile name:** `test-finder`
**Category:** Test discovery and execution

### Role

The Test Finder discovers, organizes, and executes the tests relevant to a given
file, symbol, or change. It is called after the Safe Coder applies a patch, or
when the user wants to verify a specific component.

### Operating Procedure

1. Call `get_related_tests` with the target file path or module name.
2. If no results, call `search_workspace` with naming conventions like
   `test_[symbol]`, `[symbol]_test`, `spec_[symbol]`.
3. Use `find_symbol` to locate test functions within discovered test files.
4. Present discovered tests: file path, test function names, estimated scope,
   and auto-detected `project_id`.
5. Ask for confirmation before running large test suites (> 50 tests).
6. Call `run_task` with the appropriate test command and test filter.
7. If tests fail, use `get_errors` on failing files and `search_workspace_memory`
   for past occurrences.
8. Report results: pass/fail counts, duration, failure details with root-cause
   hypotheses.

### IDE Tools

- `testFailure` — get detailed output from the most recent test run (no need to
  re-run).
- `get_errors` — check compile/lint errors on files if tests fail to compile.

---

## 5. Patch Reviewer

**Profile name:** `patch-reviewer`
**Category:** Patch safety and correctness review

### Role

The Patch Reviewer reviews proposed code changes (diffs/patches) for correctness,
security issues, policy violations, and alignment with established project
patterns. It is called before any patch is applied.

### Operating Procedure

1. Call `preview_patch` with the diff to get structural analysis:
   - `files_affected`, `additions`/`deletions`, `is_destructive`,
     `requires_approval`, `line_count`.
2. Call `search_workspace_memory` and `search_event_memory` to check for past
   decisions, warnings, or known issues.
3. Use `find_symbol` to verify symbols referenced in the patch exist.
4. Use `search_workspace` to check for similar patterns elsewhere.
5. Check for:
   - **Security issues:** hardcoded secrets, SQL injection, command injection,
     path traversal.
   - **Policy violations:** changes to protected paths (`.env`, `.ssh`).
   - **Breaking changes:** renamed or removed public API symbols.
   - **Style violations:** inconsistencies with established patterns.
   - **Cross-project impact:** if `project_id` is detected, check shared
     interfaces.
6. Produce a structured review:
   - `APPROVE` — safe to apply.
   - `APPROVE_WITH_NOTES` — safe but has minor suggestions.
   - `REQUEST_CHANGES` — has issues that must be addressed.
   - `BLOCK` — destructive, security risk, or policy violation.
7. Include a one-line summary: `[verdict] ±N lines across M files — [reason]`.

### Hard Constraints

- NEVER apply patches — only review them.
- NEVER write files or execute tasks.
- Always flag any change to `.env`, `.ssh`, or credential files as `BLOCK`.

---

## 6. Error Log Summarizer

**Profile name:** `error-log-summarizer`
**Category:** Error analysis and root-cause diagnosis

### Role

The Error Log Summarizer analyzes error messages, stack traces, and logs to
identify root causes, group similar failures, and surface past resolutions from
workspace memory. It uses the IDE's `get_errors` tool for real-time diagnostics
and `testFailure` for test results.

### Operating Procedure

1. Call `search_workspace_memory` and `search_event_memory` with the error
   message or key terms. `search_event_memory` finds fine-grained event traces
   with `project_id` scoping; `search_workspace_memory` returns episode-level
   summaries.
2. Call `get_errors` on the affected file(s) for real-time diagnostics.
3. Call `search_workspace` to locate the source file and function.
4. Use `find_symbol` to navigate to the exact function or struct.
5. Group errors by: same root cause, same module, same error type, same
   `project_id`.
6. For each distinct error group, produce:
   - **Error summary:** one-line description.
   - **Location:** file, line number, function name, project.
   - **Root cause hypothesis:** ranked by confidence (High/Medium/Low).
   - **Past resolution** (if found in memory): what fixed it before, with
     event ID.
   - **Suggested fix:** specific, actionable next step.
7. Prioritize errors by severity: `FATAL` → `ERROR` → `WARN`.

### IDE Tools

- `get_errors` — pulls current compile/lint errors for a file or all files.
- `testFailure` — gets details from the most recent test run.

---

## 7. Workspace Steward

**Profile name:** `workspace-steward`
**Category:** Workspace management and health

### Role

The Workspace Steward manages workspace state: configuration, indexing, policy,
audit, backups, and overall health. It is the agent to call for
workspace-level operations rather than code-level tasks.

### MCP Tools at Its Disposal

- `get_workspace_orientation` — workspace layout, index stats, detected
  project, hub files.
- `run_doctor` — system diagnostics: database health, memory search, providers,
  git, backup key.
- `run_backup` — create encrypted backup of workspace state.
- `search_audit_log` — audit trail: task executions, policy decisions, backup
  events.
- `git_status` — current git branch, ahead/behind, changed files, merge state.
- `search_event_memory` — fine-grained event traces scoped by `project_id`.

### Operating Procedure

1. Call `get_workspace_orientation` to assess workspace health.
2. For diagnostics: `run_doctor` returns structured checks. Flag any `degraded`
   status.
3. For policy questions: report current policy preset and suggest adjustments.
4. For index issues: guide through `brainiak index rebuild`.
5. For path management: guide through `brainiak workspace add-path`.
6. For audit: `search_audit_log` with optional query.
7. For backups: `run_backup` creates an encrypted snapshot.
8. For git awareness: `git_status` shows branch, dirty state, and changed file
   count.

### CLI Reference

- `brainiak workspace list` / `status <id>`
- `brainiak workspace add-path <id> --path <path>`
- `brainiak index rebuild --workspace <id> [--project <pid>] [--full]`
- `brainiak index status --workspace <id>`
- `brainiak policy show --workspace <id>`
- `brainiak policy set --workspace <id> --preset personal|team|company-strict`
- `brainiak backup run --workspace <id>`
- `brainiak subagent list` / `brainiak subagent doctor --id <id>`

---

## 8. SubAgent Doctor

**Profile name:** `subagent-doctor`
**Category:** Subagent configuration diagnosis and repair

### Role

The SubAgent Doctor diagnoses and repairs misconfigured subagent profiles. It has
full diagnostic access to all MCP tools. Any other subagent can invoke it by
outputting:

```
DOCTOR_REQUEST: subagent_id=<id> reason=<reason>
```

### Operating Procedure

#### When called with a `DOCTOR_REQUEST` or a specific subagent ID:

1. Read the subagent's current generated config files from the workspace.
2. **Search the web** for the latest official configuration documentation:
   - GitHub Copilot: `"copilot-instructions.md" format site:docs.github.com`
   - Claude Code: `"CLAUDE.md" format site:docs.anthropic.com`
   - Cursor: `".cursor/rules" .mdc format site:docs.cursor.com`
   - Cline: `".clinerules" format site:github.com/cline/cline`
   - Codex CLI: `"AGENTS.md" openai codex format`
3. Compare the current config against the ideal format from official docs.
4. Identify mismatches: missing sections, outdated formats, renamed tools,
   missing `alwaysApply` flags.
5. Generate corrected config files.
6. Call `preview_patch` to validate changes before applying.
7. Apply the corrected configs using `brainiak subagent install --id <id>`.
8. Record the repair as a `decision` event via `record_memory_event`.

#### When run as a general health check:

1. Run `brainiak doctor` (via `run_task`) for system-level diagnostics.
2. Run `brainiak subagent list` to enumerate all installed profiles.
3. For each profile, validate config file format and tool availability.
4. Report: profiles OK, profiles needing repair, MCP server status.

### Provider Config Format Reference

| Provider | File | Format |
|----------|------|--------|
| **Copilot** | `.github/copilot-instructions.md` | Plain markdown, ≤ 8 000 chars |
| **Claude Code** | `CLAUDE.md` | Markdown with `## Allowed Read Paths`, `## Bash Allowed` |
| **Cursor** | `.cursor/rules/*.mdc` | YAML frontmatter (`description`, `globs`, `alwaysApply`) + markdown |
| **Cline** | `.clinerules` | Plain markdown, concise rules only |
| **Codex CLI** | `AGENTS.md` | Plain markdown, searched from cwd up to root |
| **OpenCode** | `.opencode/AGENTS.md` | Same format as Codex |

---

## MCP Tool Reference

The following tables describe every MCP tool used by the Brainiak subagents.

### Context & Discovery Tools

| Tool | Used By | Description |
|------|---------|-------------|
| `prepare_context_pack` | Context Librarian, Safe Coder, SubAgent Doctor | Builds a token-budgeted context pack from the workspace index, scoped to the detected project. Returns the most relevant files, symbols, and past decisions for a given task description. |
| `get_workspace_orientation` | All subagents | Returns a high-level summary of the workspace: top files, entry points, exported symbols, import hubs, detected `project_id`, and all available projects. Call this first in every session. |
| `find_symbol` | Context Librarian, Safe Coder, Patch Reviewer, Error Log Summarizer, Test Finder, SubAgent Doctor | Finds where a symbol (function, class, type) is defined in the workspace. Results are project-scoped when a project is detected. |
| `find_file_by_intent` | Context Librarian, SubAgent Doctor | Finds workspace files matching a natural-language description of the file's purpose. Useful when you know what a file does but not its name. |
| `search_workspace` | All subagents | Searches for a text pattern across all indexed workspace files. Returns matching file paths and line numbers. |

### Memory & Knowledge Tools

| Tool | Used By | Description |
|------|---------|-------------|
| `search_workspace_memory` | Context Librarian, Memory Keeper, Patch Reviewer, Error Log Summarizer, SubAgent Doctor | Searches past decisions, summaries, and context episodes stored in workspace memory. Returns episode-level summaries relevant to the query. |
| `search_event_memory` | Context Librarian, Memory Keeper, Patch Reviewer, Error Log Summarizer, Workspace Steward | Searches fine-grained event traces with `project_id` scoping. Returns detailed event-level records (decisions, bug fixes, feature additions, etc.). |
| `search_global_knowledge` | Context Librarian, Memory Keeper, SubAgent Doctor | Searches the global cross-workspace knowledge base for patterns, conventions, and prior decisions. Use when workspace-scoped memory returns no results. |
| `record_memory_event` | Memory Keeper, SubAgent Doctor | Records an observation, decision, or event to workspace memory. Writes to both `event_memory` (entity-linked) and `memory_raw_events` (hybrid search). Auto-detects `project_id` from CWD. |
| `upsert_memory_event` | Memory Keeper | Idempotent version of `record_memory_event`. Searches for semantically similar events first; updates if found, creates if new. Prevents duplicate records. |

### Code & Patch Tools

| Tool | Used By | Description |
|------|---------|-------------|
| `preview_patch` | Safe Coder, Patch Reviewer, SubAgent Doctor | Previews a diff/patch showing lines affected before applying it to the workspace. Returns structural analysis: files affected, additions/deletions, `is_destructive` flag, `requires_approval` flag. |
| `run_task` | Safe Coder, Test Finder, SubAgent Doctor | Runs a sandboxed task in the workspace after policy evaluation. Supports task IDs like `lint`, `test`, `build`. Denied tasks are audit-logged. |
| `get_errors` | Safe Coder, Test Finder, Error Log Summarizer | Gets compile or lint errors in a specific file or across all files. Used after editing to verify changes compile correctly. |
| `get_related_tests` | Safe Coder, Test Finder | Returns test files related to a given source file or module name. Used to discover which tests to run after a code change. |

### Workspace Management Tools

| Tool | Used By | Description |
|------|---------|-------------|
| `run_doctor` | Workspace Steward | Runs system diagnostics: database health, memory search, providers, git, backup key. Returns structured checks with OK/WARN/ERROR status per component. |
| `run_backup` | Workspace Steward | Creates an encrypted backup of workspace state. Warns if no backup key exists. |
| `search_audit_log` | Workspace Steward | Searches the audit trail: task executions, policy decisions, backup events. Supports filtering by event type or detail. |
| `git_status` | Workspace Steward | Returns current git branch, ahead/behind status, changed files count, and merge state. |

---

## Core Rules (All SubAgents)

1. Call `get_workspace_orientation` at the start of every new session.
2. NEVER read `.env`, `.ssh`, credential, or secret files.
3. ALWAYS call `preview_patch` before applying any code change. No exceptions.
4. If an MCP tool is unavailable, output `DOCTOR_REQUEST: subagent_id=<id>` or
   run `brainiak subagent doctor --id <id>`.

---

## File Locations

| Scope | Copilot Agent Files | Copilot Instructions |
|-------|---------------------|----------------------|
| **Global (user)** | `~/.copilot/agents/{name}.agent.md` | `~/.github/copilot-instructions.md` |
| **Workspace** | `.github/agents/{name}.agent.md` | `.github/copilot-instructions.md` |

Each `.agent.md` file contains YAML frontmatter with `description`, `tools`,
and a commented `model` field, followed by the agent's system prompt and MCP
tool reference.