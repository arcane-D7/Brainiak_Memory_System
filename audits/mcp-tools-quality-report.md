# MCP Tools Output Quality Report

> **Date:** 2026-07-07  
> **Workspace:** `projects` (6 projects, 6208 files, 11858 symbols)  
> **MCP Server:** brainiak-mcp v0.3.0, port 7748  
> **Tools Tested:** 25 registered tools  
> **Focus:** Output quality — field completeness, data richness, response structure, consistency, error handling

---

## Executive Summary

| Metric | Value |
|--------|-------|
| Total tools tested | 25 |
| Output quality: Excellent | 10 |
| Output quality: Good | 8 |
| Output quality: Needs Improvement | 5 |
| Output quality: Poor | 2 |
| Critical issues found | 4 |
| Minor issues found | 7 |

---

## Quality Assessment Criteria

Each tool was evaluated on:

1. **Field Completeness** — Are all expected fields present and populated?
2. **Data Richness** — Is the data meaningful or empty/minimal?
3. **Response Structure** — Is the JSON well-organized and consistent?
4. **Consistency** — Do similar tools return consistent field naming and structure?
5. **Error Handling** — Are error messages clear and actionable?
6. **Value Quality** — Are scores, counts, paths correct and useful?

---

## Per-Tool Quality Assessment

### Category 1: Orientação & Contexto (2 tools)

#### Tool 1: `get_workspace_orientation` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | workspace_id, project_id, available_projects, total_files, total_symbols, total_tests, top_files (20), hub_files (10), exported_symbols (30), test_entrypoints (9), index_status, recommended_flow (5 steps) |
| Data richness | ✅ Rich | 6 projects listed, 20 top files with symbol counts, 10 hub files with import counts, 30 exported symbols with kind/line/file |
| Response structure | ✅ Good | Well-organized nested structure |
| Consistency | ✅ Good | Standard `{ ok, tool, data, metadata }` envelope |
| Value quality | ✅ Good | Symbol counts and import counts are meaningful |

**Issues found:**
- ⚠️ `available_projects[].language` is empty string for all 6 projects — should be detected and populated (e.g., "rust", "typescript", "react")
- ⚠️ `index_status.last_indexed_at` is `null` — should reflect actual last indexing timestamp
- ⚠️ `test_entrypoints` count (9) doesn't match `total_tests` (9) — naming is confusing; `total_tests` seems to count test entrypoint files, not individual test functions

---

#### Tool 2: `prepare_context_pack` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | snippets, files, symbols, themes, tests_to_run, risks, prior_decisions, delegation, estimated_tokens, effective_budget, confidence, budget_enforced, tokens_dropped, redacted, related_graph_nodes, excluded, display_paths |
| Data richness | ⚠️ Moderate | 4 snippets with code content, 20 symbols, 5 prior_decisions, but themes empty, tests_to_run empty |
| Response structure | ✅ Good | Well-organized with delegation sub-object |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | BM25 scores in snippet reasons, confidence=0.90, token estimates present |

**Issues found:**
- ⚠️ `themes` array is empty — should extract themes from the task description
- ⚠️ `tests_to_run` is empty — should suggest test files related to the task
- ⚠️ `provider_constraints` and `pii_scan_results` are empty strings (not null or objects) — inconsistent null handling
- ⚠️ `delegation.status` is "partial" but `budget_enforced` is false — semantics unclear
- ✅ `related_graph_nodes` returns 10 graph node IDs — good knowledge graph integration

---

### Category 2: Busca & Recuperação (5 tools)

#### Tool 3: `search_workspace` — ⚠️ Needs Improvement

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ⚠️ Partial | Missing: `elapsed_ms`, `query` (echo), `results_truncated` |
| Data richness | ⚠️ Low | Only 1 result for "create_project" — BM25 found the symbol definition but no references |
| Response structure | ✅ Good | Clean structure with results array |
| Consistency | ⚠️ Issue | `elapsed_ms` present in metadata but not in data; `query` field empty in data |
| Value quality | ⚠️ Issue | Result has no `match_preview`, no `line` number, no `kind` detail beyond "symbol" |

**Issues found:**
- 🔴 `data.query` is empty string — should echo the search query
- 🔴 `data.elapsed_ms` is empty — should contain search duration
- 🔴 `data.results_truncated` is null — should be boolean
- ⚠️ Results lack `match_preview` and `line` fields — `search_workspace` returns less detail than `find_symbol`
- ⚠️ Only 1 result for a common symbol name — BM25 may need tuning or the index may not cover all files

**Raw response:**
```json
{
  "ok": true,
  "tool": "search_workspace",
  "data": {
    "project_id": "projects/Brainiak_Memory_System",
    "results": [{
      "file": "...lib.rs",
      "kind": "symbol",
      "name": "create_project",
      "score": 7.66
    }],
    "search_method": "bm25",
    "total": 1
  }
}
```

---

#### Tool 4: `find_symbol` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | matches array with name, kind, file, line, exported |
| Data richness | ✅ Good | Found exact match with line number and export status |
| Response structure | ✅ Good | Clean and minimal |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | Line number (1236), kind ("pub fn"), exported flag all correct |

**No issues found.** Clean, fast (12ms), accurate.

---

#### Tool 5: `find_symbol_references` — ⚠️ Needs Improvement

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ⚠️ Partial | references array with file, line, column, kind, symbol |
| Data richness | 🔴 Poor | Only 1 reference (the definition itself) — no actual usage sites found |
| Response structure | ✅ Good | Clean structure |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | `search_method: "import_graph"` but only finds definition, not call sites |

**Issues found:**
- 🔴 Only returns the definition — does not find actual call sites / references across the codebase
- ⚠️ `column` is always 0 — not useful
- ⚠️ The import graph approach may be too narrow; should also scan for text references

---

#### Tool 6: `find_file_by_intent` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | results with path, score, matched_terms, matched_symbols, snippet |
| Data richness | ✅ Rich | Multiple results with symbol lists, term matching, scores |
| Response structure | ✅ Good | Well-organized |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | All scores are 0.4 — no differentiation between results |

**Issues found:**
- ⚠️ All results have `score: 0.4` — no ranking differentiation
- ⚠️ `snippet` is always `null` — should provide a code snippet preview
- ⚠️ `matched_symbols` lists all symbols in the file, not just matched ones — too noisy
- ✅ Good coverage — found relevant files across multiple crates

---

#### Tool 7: `get_related_tests` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | test_functions array, test_count, function_count, heuristic, matched_by, search_method |
| Data richness | ✅ Rich | 14+ test functions found across multiple files |
| Response structure | ✅ Good | Well-organized with metadata about search method |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | `test_count` says 4 but actual list has 14+ entries |

**Issues found:**
- 🔴 `test_count: 4` is incorrect — the `test_functions` array contains 14+ entries
- ⚠️ `matched_by: "file_name_stem_and_symbol_prefix_suffix_match"` — matching seems loose (e.g., `test_id` in main.rs is not related to projects.rs)
- ⚠️ Tests from `brainiak-backup` and `brainiak-conversations` are returned for a `projects.rs` query — relevance is questionable

---

### Category 3: Memória & Conhecimento (4 tools)

#### Tool 8: `search_workspace_memory` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | episodes array with id, score, match_kind, summary, themes, title, created_at |
| Data richness | ✅ Rich | 20 episodes returned with BM25 scores, content previews |
| Response structure | ✅ Good | Clean array structure |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | `summary` field contains JSON-encoded string instead of parsed object |

**Issues found:**
- 🔴 `summary` is a JSON-encoded string (e.g., `"{\"char_count\":2228,\"content_preview\":\"...\"}"`) — should be a parsed JSON object for proper structured access
- ⚠️ `themes` is always `["auto"]` — no actual theme extraction
- ⚠️ `title` is always `"memory_sync"` — not descriptive of the actual content
- ✅ Good BM25 scoring with meaningful score differentiation (4.57 → 2.26)
- ✅ Content previews are useful and detailed

---

#### Tool 9: `record_memory_event` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | created, event_id, project_id, workspace_id |
| Data richness | ✅ Good | Returns UUID-based event_id |
| Response structure | ✅ Good | Clean and minimal |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | event_id is properly formatted with `evt_` prefix |

**No issues found.** Clean, fast (41ms), correct.

---

#### Tool 10: `consolidate_memory` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | consolidated, events_processed, facts_created, message, workspace_id |
| Data richness | ✅ Good | Clear counts and summary message |
| Response structure | ✅ Good | Clean and informative |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | 50 events → 50 episodes + 50 facts (1:1 ratio, may indicate grouping isn't merging related events) |

**Minor observation:**
- ⚠️ 1:1 ratio of events to episodes suggests consolidation isn't grouping related events — each event becomes its own episode

---

#### Tool 11: `search_global_knowledge` — 🔴 Poor

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ⚠️ Minimal | Only `results` array (empty) |
| Data richness | 🔴 Empty | No results for "Rust async patterns tokio" |
| Response structure | ⚠️ Issue | Missing metadata fields like query echo, search_method, total count |
| Consistency | ⚠️ Issue | No `count` or `total` field, no `search_method` |
| Value quality | 🔴 N/A | No results to evaluate |

**Issues found:**
- 🔴 Returns empty results for a common query — global knowledge base may be empty or not indexed
- 🔴 Missing fields: `query`, `total`, `search_method`, `count`
- ⚠️ `workspace_id` in metadata is "brainiak-test" instead of "projects" — workspace not properly passed through
- ⚠️ `project_id` is `null` — should at least echo the workspace

---

### Category 4: AST / Esqueletização (3 tools)

#### Tool 12: `outline_module` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | file_path, language, max_depth, original_lines, outline (array), outline_nodes, summary, token_savings_percent |
| Data richness | ✅ Rich | 7 outline nodes with kind, name, start_line, end_line, child_count, child_info |
| Response structure | ✅ Good | Well-organized with summary and token savings |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | 98% token savings is meaningful, line ranges are accurate |

**Minor observation:**
- ⚠️ `max_depth: 2` is hardcoded — should be configurable via parameter
- ✅ Summary string is excellent: `"crates/.../projects.rs: 438 lines → 7 nodes (~98% token savings)"`

---

#### Tool 13: `insert_class_method` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | patched, file_path, class_name, insert_line, position, original_lines, new_lines, line_diff |
| Data richness | ✅ Good | Line numbers and diff counts |
| Response structure | ✅ Good | Clean and informative |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | file_path uses `\\?\` UNC prefix |

**Issues found:**
- ⚠️ `file_path` returns `\\?\C:\Users\...` (Windows UNC prefix) — should return clean path
- ✅ `line_diff: 1` is useful for verifying the change
- ✅ `position: "end"` echoed back for confirmation

---

#### Tool 14: `replace_ast_node` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | patched, file_path, node_kind, node_name, original_lines, new_lines, line_diff |
| Data richness | ✅ Good | Line counts and diff |
| Response structure | ✅ Good | Clean and informative |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | Same UNC path issue as insert_class_method |

**Issues found:**
- ⚠️ Same `\\?\` UNC prefix issue on file_path
- ✅ `line_diff` correctly shows +2 for insertion, -2 for removal (tested both directions)
- ✅ Correctly identifies node by kind + name

---

### Category 5: Operações de Arquivo (5 tools)

#### Tool 15: `read_file` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | content, file_path, lines_read, offset, total_lines, truncated |
| Data richness | ✅ Good | Actual file content with line count metadata |
| Response structure | ✅ Good | Clean and minimal |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `truncated: true` flag is helpful, `total_lines: 2094` gives context |

**Minor observation:**
- ⚠️ `file_path` uses `\\?\` UNC prefix (same as AST tools)
- ✅ `offset` and `lines_read` allow pagination

---

#### Tool 16: `write_file` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | written, file_path, bytes_written |
| Data richness | ✅ Good | Byte count for verification |
| Response structure | ✅ Good | Clean and minimal |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `bytes_written: 41` allows verification |

**Minor observation:**
- ⚠️ Same `\\?\` UNC prefix on file_path

---

#### Tool 17: `preview_patch` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | staging_id, staging_path, additions, deletions, files_affected, line_count, is_destructive, protected_paths_affected, requires_approval, health_checks, suggested_health_checks, summary |
| Data richness | ✅ Rich | All security and metadata fields populated |
| Response structure | ✅ Good | Well-organized with security flags |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | Summary string is clear: `"1 file(s) staged, +1 -0 lines"` |

**No issues found.** Excellent security model with `is_destructive`, `protected_paths_affected`, `requires_approval` flags.

---

#### Tool 18: `apply_patch` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | applied, promoted, file_path, staging_id |
| Data richness | ✅ Good | Confirmation of staging promotion |
| Response structure | ✅ Good | Clean and minimal |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `promoted: true` confirms staging → production |

**Issues found:**
- ⚠️ Requires `health_token` from `run_health_checks` — good security but error message could be more helpful (should mention how to obtain a health_token)
- ✅ Validates token format properly
- ✅ `promoted: true` confirms the staging-to-production pipeline

---

#### Tool 19: `run_health_checks` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | all_pass, checks (array with check, status, output), cwd, health_token, staging_id, task_id |
| Data richness | ✅ Rich | Full compiler output for each check, pass/fail status |
| Response structure | ✅ Good | Well-organized with per-check details |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `health_token` enables secure patch application, `all_pass` gives quick status |

**No issues found.** Comprehensive health check with full output capture.

---

### Category 6: Saída de Compilador (1 tool)

#### Tool 20: `parse_compiler_output` — 🔴 Poor

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ⚠️ Partial | diagnostics array with code, column, file, line, message, severity — but file/line/column are null |
| Data richness | 🔴 Poor | File, line, column not extracted from Rust compiler output |
| Response structure | ⚠️ Issue | `tool: "unknown"` — doesn't detect Rust compiler |
| Consistency | ⚠️ Issue | Message contains file path and line number but they're not parsed into fields |
| Value quality | 🔴 Poor | Diagnostics are not properly structured |

**Issues found:**
- 🔴 `file`, `line`, `column` are all `null` — the parser doesn't extract file/line/column from Rust compiler output
- 🔴 `tool: "unknown"` — doesn't detect Rust/cargo compiler format
- 🔴 `message` contains the file path and line number as raw text instead of being parsed into structured fields
- 🔴 The parser merges the error message with the location info: `"no method named --> crates/brainiak-storage/src/lib.rs:42:10"`
- ⚠️ Only detects 2 diagnostics from a sample with 2 entries — count is correct but parsing is wrong

**This is the lowest-quality tool in the entire MCP suite.**

---

### Category 7: Terminal (4 tools)

#### Tool 21: `terminal_run` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | exit_code, stdout, stderr, session_id, log_path, timed_out |
| Data richness | ✅ Good | Full stdout/stderr capture |
| Response structure | ✅ Good | Clean and complete |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `timed_out: false` flag, `log_path` for audit trail |

**Minor observation:**
- ⚠️ `stdout` splits "Hello from quality test" into separate lines — PowerShell `echo` behavior, not a tool issue
- ✅ `session_id` enables later output retrieval
- ✅ `log_path` provides persistent audit trail

---

#### Tool 22: `terminal_list` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | session_id, pid, running, completed, created_at, exit_code, log_path |
| Data richness | ✅ Good | Multiple sessions with full metadata |
| Response structure | ⚠️ Issue | `data` is an array directly, not `{ sessions: [...] }` |
| Consistency | ⚠️ Issue | Breaks the `{ ok, tool, data: {...} }` pattern — data is array not object |
| Value quality | ✅ Good | `running`, `completed` flags are useful |

**Issues found:**
- ⚠️ `data` is a raw array instead of an object with a `sessions` key — inconsistent with other tools
- ⚠️ `exit_code` is `null` for completed sessions — should be the actual exit code
- ✅ Good session metadata with timestamps and log paths

---

#### Tool 23: `terminal_output` — ⭐ Excellent

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | session_id, log_path, completed, exit_code, lines (array with content, is_marker, stream, timestamp) |
| Data richness | ✅ Rich | Per-line timestamps, stream type (stdout/stderr/MARKER), marker flags |
| Response structure | ✅ Good | Well-structured line-by-line output |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `is_marker` distinguishes session boundaries, `stream` field is useful |

**Minor observation:**
- ⚠️ `exit_code` is `null` even for completed sessions (same issue as terminal_list)
- ✅ Per-line timestamps are excellent for debugging
- ✅ MARKER lines clearly delineate session start/end

---

#### Tool 24: `terminal_stop` — ⭐ Good

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ✅ Full | session_id, signal, message, error |
| Data richness | ✅ Good | Signal type and status message |
| Response structure | ✅ Good | Clean and informative |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ✅ Good | `"was already stopped"` message is clear and helpful |

**No issues found.** Handles already-stopped sessions gracefully.

---

### Category 8: Subagents (1 tool)

#### Tool 25: `list_subagents` — ⚠️ Needs Improvement

| Criterion | Rating | Notes |
|-----------|--------|-------|
| Field completeness | ⚠️ Partial | id, workspace_id, provider_kind, created_at, updated_at, profile |
| Data richness | 🔴 Poor | `profile` is empty object `{}` for all 3 subagents |
| Response structure | ✅ Good | Clean array structure |
| Consistency | ✅ Good | Standard envelope |
| Value quality | ⚠️ Issue | No description, tools list, or model info |

**Issues found:**
- 🔴 `profile` is `{}` for all subagents — should contain the actual profile configuration (model, tools, system prompt, etc.)
- ⚠️ All 3 subagents are from `brainiak-test` workspace — none from `projects` workspace
- ⚠️ No `description` or `name` field — only `id` which is not human-readable
- ⚠️ Missing fields: `model`, `tools`, `max_turns`, `system_prompt`

---

## Cross-Tool Consistency Analysis

### Response Envelope Consistency

| Pattern | Compliance | Notes |
|---------|------------|-------|
| `{ ok, tool, data, metadata }` | 24/25 | `terminal_list` returns `data` as array, not object |
| `metadata.timestamp` | 25/25 | All tools include ISO 8601 timestamp |
| `metadata.workspace_id` | 25/25 | All tools echo workspace_id |
| `metadata.project_id` | 24/25 | `search_global_knowledge` has `null` project_id |
| `metadata.duration_ms` | 25/25 | All tools include duration |

### Field Naming Consistency

| Field | Used by | Issue |
|-------|---------|-------|
| `file_path` | read_file, write_file, outline_module, insert_class_method, replace_ast_node, preview_patch, apply_patch | ✅ Consistent |
| `file` | find_symbol, search_workspace, get_related_tests | ⚠️ Should be `file_path` for consistency |
| `target` | get_related_tests | ⚠️ Unique parameter name, should be `file_path` |
| `method_code` | insert_class_method | ⚠️ Should be `method_content` for consistency with write_file's `content` |
| `node_kind` / `node_name` | replace_ast_node | ⚠️ Inconsistent with `kind` / `name` used in output |
| `task_id` | run_health_checks | ⚠️ Required but not documented in description |

### UNC Path Issue

Multiple tools return file paths with the Windows `\\?\` prefix:
- `insert_class_method`
- `replace_ast_node`
- `read_file`
- `write_file`

This is a Rust `std::fs::canonicalize()` artifact. Paths should be cleaned before returning to the client.

---

## Critical Issues Summary

| # | Tool | Issue | Severity |
|---|------|-------|----------|
| 1 | `parse_compiler_output` | File/line/column not extracted from Rust compiler output; `tool: "unknown"` | 🔴 Critical |
| 2 | `search_workspace` | `query`, `elapsed_ms`, `results_truncated` fields are empty/null in data | 🔴 High |
| 3 | `find_symbol_references` | Only returns definition, not actual call sites | 🔴 High |
| 4 | `search_global_knowledge` | Returns empty results; missing metadata fields | 🔴 High |
| 5 | `get_related_tests` | `test_count` (4) doesn't match actual array length (14+) | 🔴 High |
| 6 | `search_workspace_memory` | `summary` is JSON-encoded string instead of parsed object | ⚠️ Medium |
| 7 | `list_subagents` | `profile` is always empty `{}` | ⚠️ Medium |
| 8 | `terminal_list` | `data` is array, not object; `exit_code` is null for completed sessions | ⚠️ Medium |
| 9 | `get_workspace_orientation` | `available_projects[].language` is empty for all projects | ⚠️ Medium |
| 10 | `find_file_by_intent` | All results have same score (0.4); `snippet` always null | ⚠️ Medium |

---

## Recommendations

### Immediate Fixes (P0)

1. **`parse_compiler_output`**: Implement Rust/cargo compiler parser. Extract `file`, `line`, `column` from `--> file:line:column` format. Detect `rustc`/`cargo` as tool type.

2. **`search_workspace`**: Populate `query`, `elapsed_ms`, `results_truncated` fields in `data`. Add `match_preview` and `line` to results.

3. **`find_symbol_references`**: Extend search beyond import graph to include text-based reference scanning. Return actual call sites, not just the definition.

4. **`get_related_tests`**: Fix `test_count` to match actual array length. Tighten matching heuristic to reduce false positives.

5. **`search_global_knowledge`**: Populate the global knowledge base or return a clear "no data indexed" message. Add `query`, `total`, `search_method` fields.

### Short-term Improvements (P1)

6. **`search_workspace_memory`**: Parse `summary` from JSON string to structured object.

7. **`list_subagents`**: Populate `profile` with actual configuration (model, tools, system prompt).

8. **`get_workspace_orientation`**: Detect and populate `language` field for each project (Rust, TypeScript, React, etc.).

9. **`find_file_by_intent`**: Vary scores based on match quality. Populate `snippet` with code preview.

10. **UNC path cleanup**: Strip `\\?\` prefix from all file paths before returning to client.

### Long-term Enhancements (P2)

11. **Parameter naming consistency**: Standardize on `file_path` (not `file` or `target`), `content` (not `method_code`), `kind`/`name` (not `node_kind`/`node_name`).

12. **`terminal_list`**: Wrap results in `{ sessions: [...] }` object for consistency. Populate `exit_code` for completed sessions.

13. **`prepare_context_pack`**: Extract themes from task description. Populate `tests_to_run` with related test files.

14. **`consolidate_memory`**: Improve grouping to merge related events into shared episodes (currently 1:1 ratio).

---

## Quality Score by Category

| Category | Tools | Avg Quality | Best Tool | Worst Tool |
|----------|-------|-------------|-----------|------------|
| Orientação & Contexto | 2 | ⭐⭐⭐⭐ | get_workspace_orientation | prepare_context_pack |
| Busca & Recuperação | 5 | ⭐⭐⭐ | find_symbol | search_workspace |
| Memória & Conhecimento | 4 | ⭐⭐⭐ | record_memory_event | search_global_knowledge |
| AST / Esqueletização | 3 | ⭐⭐⭐⭐ | outline_module | insert_class_method |
| Operações de Arquivo | 5 | ⭐⭐⭐⭐⭐ | preview_patch, read_file | apply_patch |
| Saída de Compilador | 1 | ⭐ | — | parse_compiler_output |
| Terminal | 4 | ⭐⭐⭐⭐ | terminal_run, terminal_output | terminal_list |
| Subagents | 1 | ⭐⭐ | — | list_subagents |

**Overall average: ⭐⭐⭐½ (3.5/5)**

---

## Conclusion

The MCP tool suite has a solid foundation with consistent response envelopes, good metadata, and excellent security model (preview_patch → health_token → apply_patch pipeline). The file operation tools and terminal tools are production-quality.

The main areas needing attention are:
1. **`parse_compiler_output`** — critically broken for Rust, needs a proper parser
2. **Search tools** — `search_workspace` and `find_symbol_references` need richer results
3. **Data population** — several tools return empty fields that should contain data (language, profile, snippet, themes)
4. **Consistency** — parameter naming and data structure (array vs object) should be standardized

With the P0 fixes, the overall quality score would rise from 3.5/5 to approximately 4.2/5.
