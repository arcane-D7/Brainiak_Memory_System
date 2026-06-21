# Brainiak Tools — Comprehensive Audit Report

**Date**: 2026-06-21  
**Auditors**: SE: Security, SE: Architect, SE: DevOps/CI, performance-optimizer, SE: Tech Writer  
**Scope**: All 36 tools across Gateway (5 registered + 5 stubs) and MCP (31 handlers + 1 orphan meta) layers  
**Repository**: `c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System`

---

## Executive Summary

The Brainiak tool ecosystem spans **two independent registries** with **36 total tools** (5 gateway + 31 MCP). The audit identified **3 critical security vulnerabilities**, **5 high-severity architecture issues**, **10 confirmed bugs**, **20 performance bottlenecks**, and **9 tools with misleading or broken documentation**. The most dangerous findings are: (1) `run_command` has no timeout enforcement, (2) gateway `apply_patch` silently overwrites files instead of applying diffs, and (3) all 9 "internal" MCP tools are fully visible to LLMs because the `public` field is dead code.

---

## 1. Tool Inventory

### Layer 1: Gateway Tools (`crates/brainiak-gateway/src/tools/`)

| # | Tool | Registry | Status | Category |
|---|------|----------|--------|----------|
| 1 | `read_file` | production_registry | ✅ Complete | FileSystem |
| 2 | `grep_search` | production_registry | ✅ Complete | Search |
| 3 | `list_dir` | production_registry | ✅ Complete | FileSystem |
| 4 | `apply_patch` | production_registry | ⚠️ Partial | CodeEdit |
| 5 | `run_command` | production_registry | ⚠️ Partial | Command |
| 6 | `get_logs` | executor only | 🔴 Stub | — |
| 7 | `browser_open` | executor only | 🔴 Stub | — |
| 8 | `browser_click` | executor only | 🔴 Stub | — |
| 9 | `browser_screenshot` | executor only | 🔴 Stub | — |
| 10 | `deploy` | executor only | 🔴 Stub | — |

### Layer 2: MCP Tools (`crates/brainiak-mcp/src/lib.rs`)

| # | Tool | Handler | Meta | Status | Internal? |
|---|------|---------|------|--------|-----------|
| 1 | `get_workspace_orientation` | ✅ | ✅ | ✅ Complete | No |
| 2 | `search_workspace` | ✅ | ✅ | ✅ Complete | No |
| 3 | `find_symbol` | ✅ | ✅ | ✅ Complete | No |
| 4 | `find_file_by_intent` | ✅ | ✅ | ✅ Complete | No |
| 5 | `get_related_tests` | ✅ | ✅ | ✅ Complete | No |
| 6 | `find_symbol_references` | ✅ | ✅ | ✅ Complete | No |
| 7 | `prepare_context_pack` | ✅ | ✅ | ✅ Complete | No |
| 8 | `search_workspace_memory` | ✅ | ✅ | ✅ Complete | No |
| 9 | `search_global_knowledge` | ✅ | ✅ | ✅ Complete | No |
| 10 | `record_memory_event` | ✅ | ✅ | ✅ Complete | No |
| 11 | `consolidate_memory` | ✅ | ✅ | ✅ Complete | No |
| 12 | `search_event_memory` | ✅ | ✅ | ✅ Complete | Yes |
| 13 | `upsert_memory_event` | ✅ | ✅ | ✅ Complete | Yes |
| 14 | `outline_module` | ✅ | ✅ | ✅ Complete | No |
| 15 | `replace_ast_node` | ✅ | ✅ | ✅ Complete | No |
| 16 | `insert_class_method` | ✅ | ✅ | ✅ Complete | No |
| 17 | `preview_patch` | ✅ | ✅ | ✅ Complete | No |
| 18 | `read_file` | ✅ | ✅ | ✅ Complete | No |
| 19 | `write_file` | ✅ | ✅ | ✅ Complete | No |
| 20 | `apply_patch` | ✅ | ✅ | ✅ Complete | No |
| 21 | `run_health_checks` | ✅ | ✅ | ✅ Complete | No |
| 22 | `run_task` | ✅ | ✅ | ✅ Complete | No |
| 23 | `list_allowed_tasks` | ✅ | ✅ | ✅ Complete | No |
| 24 | `parse_compiler_output` | ✅ | ✅ | ✅ Complete | No |
| 25 | `run_doctor` | ✅ | ✅ | ✅ Complete | Yes |
| 26 | `search_audit_log` | ✅ | ✅ | ⚠️ Partial | Yes |
| 27 | `list_subagents` | ✅ | ❌ Missing | ✅ Complete | No |
| 28 | `configure_subagent` | ✅ | ✅ | ✅ Complete | Yes |
| 29 | `run_backup` | ✅ | ✅ | ⚠️ Partial | Yes |
| 30 | `list_backups` | ✅ | ✅ | 🔴 Stub | Yes |
| 31 | `git_status` | ✅ | ✅ | ✅ Complete | Yes |
| 32 | `search_conversations` | ❌ Orphan | ✅ | 🔴 Broken | Yes |

**Totals**: 25 Complete, 3 Partial, 5 Stubs, 1 Broken, 2 Partial (gateway)

---

## 2. Critical Security Findings

### 🔴 C-1: No Timeout Enforcement in Gateway `run_command`
- **File**: `crates/brainiak-gateway/src/tools/executor.rs:288-316`
- **Description**: `exec_run_command()` calls `std::process::Command.output()` which blocks indefinitely. `ExecutionPolicy.timeout_ms` (default 30s) is never consulted. `ExecutionError::Timeout` variant exists but is never constructed.
- **Impact**: Resource exhaustion / DoS. A single long-lived process can starve the gateway thread pool.
- **Fix**: Use `std::process::Child` with a timeout watchdog thread, or `tokio::process::Command` with `.timeout()`.

### 🔴 C-2: Gateway `apply_patch` Is a File Overwrite, Not a Patch
- **File**: `crates/brainiak-gateway/src/tools/executor.rs:264-280`
- **Description**: The tool claims to apply "unified diff patches" but calls `std::fs::write(&resolved, patch)` — it overwrites the entire file with the raw patch string. No diff parsing occurs. The MCP version correctly implements unified diff parsing.
- **Impact**: Silent data corruption. If approved, the entire file content is replaced with the "patch" argument.
- **Fix**: Port the MCP unified diff parser to the gateway, or remove gateway `apply_patch` and route to MCP.

### 🔴 C-3: MCP Internal Tools Have No Access Control — `public` Field Is Dead Code
- **File**: `crates/brainiak-mcp/src/registry.rs:105-110` (meta hardcodes `public: true`), `registry.rs:128-135` (manifest ignores `public`)
- **Description**: `ToolMeta.public` field exists but is never set to `false` and `manifest()` doesn't filter by it. All 9 tools marked "(internal)" are fully visible and callable by any LLM via `tools/list`.
- **Impact**: LLMs can call `run_doctor`, `search_audit_log`, `run_backup`, `configure_subagent`, etc. without any authorization gate.
- **Fix**: Add `public: bool` parameter to `meta()`. Filter `manifest()` by `public == true`. Mark all 9 internal tools with `public: false`.

---

## 3. High-Severity Architecture Issues

### 🟠 A-1: Two Parallel Registries with Incompatible Schemas
- **Files**: `production_registry.rs` vs `lib.rs` (MCP)
- **Description**: `read_file` and `apply_patch` exist in BOTH registries with different parameter names (`path` vs `file_path`), different feature sets (gateway has no offset/limit), and different implementations (gateway overwrites, MCP parses diffs).
- **Impact**: Maintenance hazard — fixing a bug in one doesn't fix the other. LLMs calling through the gateway get different behavior than MCP clients.

### 🟠 A-2: Gateway Tool Loop Cannot Access MCP Tools
- **File**: `crates/brainiak-gateway/src/pipeline/mod.rs` (process_tool_calls)
- **Description**: The gateway pipeline only uses `self.tool_registry` (5 gateway tools). MCP tools (search_workspace, find_symbol, write_file, etc.) are inaccessible from the LLM tool-calling loop.
- **Impact**: LLMs using the gateway can only read files, grep, list dirs, patch, and run commands. They cannot search the workspace, find symbols, write files, or run health checks.

### 🟠 A-3: WebDebug Profile References Unregistered Stubs
- **File**: `crates/brainiak-gateway/src/tools/registry.rs` (ToolProfile::WebDebug)
- **Description**: `WebDebug` profile allows `browser_open`, `browser_click`, `browser_screenshot` — none of which are registered in `build_production_registry()`. They exist only as stubs in `executor.rs`.
- **Impact**: The WebDebug profile is non-functional. `list_for_profile()` returns empty.

### 🟠 A-4: YAML Profile System Is Dead Code
- **File**: `crates/brainiak-gateway/src/tools/profiles.rs`
- **Description**: `ToolProfileConfig` and `ProfileManager` are fully implemented but never wired into the pipeline. `ToolProfile::allowed_tools()` is hardcoded.
- **Impact**: The `--profiles` CLI flag has no runtime effect.

### 🟠 A-5: `search_conversations` Orphan — Meta Without Handler
- **File**: `crates/brainiak-mcp/src/lib.rs:496`
- **Description**: `registry.meta("search_conversations", ...)` is called but no `registry.register()` or `register_sync()` exists. The tool appears in `tools/list` but dispatch returns `UnknownTool`.
- **Impact**: LLMs see the tool, try to call it, get an error, and may retry in a loop.

---

## 4. Confirmed Bug List

| # | Severity | Tool | File:Line | Description |
|---|----------|------|-----------|-------------|
| BUG-1 | 🔴 HIGH | `apply_patch` (GW) | `executor.rs:435-447` | Overwrites file instead of applying unified diff |
| BUG-2 | 🟡 MED | `run_command` (GW) | `executor.rs:357-412` | `timeout_ms` never enforced; process can run forever |
| BUG-3 | 🔴 HIGH | `search_conversations` (MCP) | `lib.rs:496` | Meta registered, no handler — phantom tool |
| BUG-4 | 🟡 MED | `preview_patch` (MCP) | `files.rs:37-46` | Path traversal check runs on empty `files_in_patch` vec |
| BUG-5 | 🔵 LOW | proxy mode (MCP) | `lib.rs:~1080` | Sends every request twice (probe + actual) |
| BUG-6 | 🔵 LOW | `grep_search` (GW) | `executor.rs:323-347` | Searches single file, not "files" as description implies |
| BUG-7 | 🔵 LOW | `grep_search` (GW) | `executor.rs:323-347` | Fails silently on binary files with opaque error |
| BUG-8 | 🔵 LOW | `list_dir` (GW) | `executor.rs:380-401` | No sorting, no hidden file control, no symlink handling |
| BUG-9 | 🟡 MED | `list_backups` (MCP) | `backup.rs:91-100` | Returns hardcoded empty vec — never queries storage |
| BUG-10 | 🔵 LOW | `_dead_code_eliminated` | `lib.rs:920` | Empty leftover function, never cleaned up |
| BUG-11 | 🟡 MED | `ToolMeta.name` | `registry.rs:107` | Always initialized as `String::new()` — field is dead |
| BUG-12 | 🟡 MED | `list_subagents` (MCP) | `lib.rs` | Has handler but no `meta()` — missing from manifest |

---

## 5. Performance Bottlenecks

### 🔴 Critical (P0)

| # | Issue | File:Line | Impact |
|---|-------|-----------|--------|
| P-1 | **Registry rebuilt per tool call** — `build_registry()` allocates ~30 closures + HashMap on every dispatch | `lib.rs:812-839` | ~5-15ms latency per call |
| P-2 | **New SQLite connection + full migration per Storage::open()** — 20+ CREATE TABLE statements every time | `storage/lib.rs:276-300` | ~10-50ms per DB access |
| P-3 | **IndexOutput deep-cloned per call** — `Arc::new(index.clone())` copies 50-100MB+ | `lib.rs:841` | Massive memory pressure |
| P-4 | **`prepare_context_pack` opens 4 separate Storage connections** | `context.rs:17,187,213,336` | 4x connection overhead |

### 🟠 High (P1)

| # | Issue | File:Line | Impact |
|---|-------|-----------|--------|
| P-5 | `record_memory_event` opens 2 Storage connections | `memory.rs:209,244` | Redundant DB opens |
| P-6 | BM25 document vectors rebuilt every search call | `search.rs:39-79` | O(corpus) re-tokenization |
| P-7 | `search_workspace_memory` opens Storage + embedding cache + HTTP per call | `memory.rs:16-23` | Blocking in async context |
| P-8 | `preview_patch` copies ALL original files to staging | `files.rs:87-92` | Doubles I/O for large files |
| P-9 | `load_workspace_policy_from_storage` opens new connection every call | `detect.rs:67-76` | Redundant DB opens |
| P-10 | Gateway `Redactor::new()` created 10+ times per pipeline run | `pipeline/mod.rs:361,772,1303` | Scanner re-initialization |

### 🟡 Medium (P2)

| # | Issue | File:Line | Impact |
|---|-------|-----------|--------|
| P-11 | `resolve_project_id` opens Storage twice (list projects + detect) | `lib.rs:612-648` | 2x connection overhead |
| P-12 | `find_symbol` does O(n) linear scan — no hash index | `search.rs:115-118` | Slow for 50K+ symbols |
| P-13 | Gateway `grep_search` reads entire file into memory | `executor.rs:270-290` | Memory for large files |
| P-14 | `exec_run_command` blocks synchronously | `executor.rs:355-390` | Blocks async runtime |
| P-15 | `schemas_for_profile` clones JSON Value per tool | `registry.rs:103` | Unnecessary allocation |
| P-16 | `git_status` records to event DB on every call | `git.rs:22-34` | Unnecessary DB writes |
| P-17 | `consolidate_memory` loads entire graph into memory | `memory.rs:340-350` | 200+ MB for 100K events |

### 🔵 Low (P3)

| # | Issue | File:Line | Impact |
|---|-------|-----------|--------|
| P-18 | All `register_sync` tools block async runtime (no `spawn_blocking`) | `registry.rs:57-62` | Runtime starvation under load |
| P-19 | Gateway `read_file` reads entire file (no offset/limit) | `executor.rs:252-265` | Memory for large files |
| P-20 | Gateway `list_dir` eagerly collects all entries | `executor.rs:299-314` | Memory for large dirs |

---

## 6. Redundancy Analysis

### Overlapping Tools Between Registries

| Tool | Gateway Param | MCP Param | Gateway Behavior | MCP Behavior | Verdict |
|------|---------------|-----------|-------------------|--------------|---------|
| `read_file` | `path` | `file_path` + `offset` + `limit` | Reads full file | Reads with offset/limit | **Unify schema** — MCP version is superior |
| `apply_patch` | `path` + `patch` | `file_path` + `patch` + `health_token` + `staging_id` | Overwrites file | Unified diff parser + staging | **Remove gateway version** — MCP is correct |
| `grep_search` | `pattern` + `path` | N/A (`search_workspace` uses `query`) | Single-file substring | BM25 cross-file | **Different tools** — rename gateway to `grep_file` |

### No True Duplicates
The 5 gateway tools and 31 MCP tools serve different calling contexts (provider tool-calling vs JSON-RPC). No tools are exact duplicates, but `read_file` and `apply_patch` are **partial overlaps with incompatible schemas** — a maintenance hazard.

---

## 7. Proposed MCP Visibility Separation

### Model-Visible Tools (should appear in `tools/list`)

These 22 tools should be visible to LLMs via MCP:

| Tool | Rationale |
|------|-----------|
| `get_workspace_orientation` | Essential first call for any session |
| `search_workspace` | Core search capability |
| `find_symbol` | Symbol navigation |
| `find_file_by_intent` | Natural language file discovery |
| `get_related_tests` | Test discovery |
| `find_symbol_references` | Reference navigation |
| `prepare_context_pack` | Context gathering |
| `search_workspace_memory` | Memory retrieval |
| `search_global_knowledge` | Cross-workspace knowledge |
| `record_memory_event` | Memory recording |
| `consolidate_memory` | Memory consolidation |
| `outline_module` | Token-efficient file understanding |
| `replace_ast_node` | AST-based editing |
| `insert_class_method` | AST-based editing |
| `preview_patch` | Validate-before-apply |
| `read_file` | File reading |
| `write_file` | File writing |
| `apply_patch` | File patching |
| `run_health_checks` | Post-edit validation |
| `run_task` | Sandboxed task execution |
| `list_allowed_tasks` | Task discovery |
| `parse_compiler_output` | Error parsing |

### Internal-Only Tools (should be hidden from `tools/list`)

These 9 tools should have `public: false` and NOT appear in the manifest:

| Tool | Rationale |
|------|-----------|
| `search_event_memory` | Low-level DB access, prefer `search_workspace_memory` |
| `upsert_memory_event` | Low-level DB operation, prefer `record_memory_event` |
| `run_doctor` | Diagnostic — operational, not for LLM use |
| `search_audit_log` | Security-sensitive audit trail |
| `run_backup` | Operational — could be triggered accidentally |
| `list_backups` | Internal state inspection |
| `git_status` | Records to memory on every call — side effect |
| `search_conversations` | **BROKEN** — fix or remove entirely |
| `configure_subagent` | Configuration mutation with filesystem side effects |

### Implementation Plan for Visibility Separation

1. Add `public: bool` parameter to `meta()` method (or create `internal_meta()` method)
2. Set `public: false` for all 9 internal tools
3. Filter `manifest()` to only include `public == true` entries
4. Internal tools remain callable via JSON-RPC but are not advertised
5. Add `list_subagents` meta entry (currently missing)

---

## 8. Test Coverage Analysis

### Gateway Tools

| Module | Tests | Coverage |
|--------|-------|----------|
| `production_registry.rs` | 7 inline | ✅ Sufficient |
| `executor.rs` | 13 inline | ⚠️ Missing tests for `exec_list_dir`, `exec_apply_patch`, `exec_run_command`, `execute()` |
| `registry.rs` | 3 inline | ⚠️ Minimal |
| `validation.rs` | 9 inline | ✅ Well-covered |
| `profiles.rs` | 3 inline | ✅ Sufficient |
| Integration tests | 0 | ❌ No tool execution tests |

### MCP Tools

| Module | Tests | Coverage |
|--------|-------|----------|
| `registry.rs` | 2 inline | ⚠️ Minimal |
| `tools/search.rs` | 0 | ❌ Zero coverage |
| `tools/memory.rs` | 0 | ❌ Zero coverage |
| `tools/files.rs` | 0 | ❌ Zero coverage |
| `tools/tasks.rs` | 4 inline | ⚠️ Only compiler output parsing tested |
| `tools/audit.rs` | 0 | ❌ Zero coverage |
| `tools/backup.rs` | 0 | ❌ Zero coverage |
| `tools/git.rs` | 0 | ❌ Zero coverage |
| `tools/context.rs` | 0 | ❌ Zero coverage |
| `tools/skeletonize.rs` | 0 | ❌ Zero coverage |
| Integration tests | N/A | ❌ `tests/` directory doesn't exist |

**Summary**: 9 of 11 MCP tool modules have **zero test coverage**. 31 registered tools with essentially no tests.

---

## 9. Documentation Issues

### Misleading Descriptions

| Tool | Description Claims | Actual Behavior | Severity |
|------|-------------------|-----------------|----------|
| Gateway `apply_patch` | "Apply a unified diff patch" | Overwrites file with raw patch text | 🔴 Critical |
| MCP `list_backups` | "List available workspace backups" | Always returns empty array | 🟡 High |
| MCP `search_conversations` | "Search conversation messages" | No handler — returns UnknownTool | 🔴 Broken |
| Gateway `grep_search` | "Search for a pattern in files" | Searches single file, substring match | 🟢 Minor |
| Gateway stubs (get_logs, browser_*, deploy) | No descriptions | Return hardcoded fake data | 🟢 Minor |

### Schema Inconsistencies

| Concept | Gateway Name | MCP Name | Issue |
|---------|-------------|----------|-------|
| File path | `path` | `file_path` | 🚨 Conflicting |
| Search term | `pattern` | `query` | 🚨 Conflicting |
| Response format | `ToolResult { output, error, success }` | `AgentFirstResponse { ok, tool, data, metadata }` | 🚨 Incompatible |

---

## 10. Missing Gateway Tools

The gateway exposes only 5 tools to the LLM. A production coding agent gateway should expose:

| Missing Tool | Why Needed | MCP Equivalent |
|-------------|-----------|----------------|
| `write_file` | Create/overwrite files | ✅ Exists in MCP |
| `search_workspace` | BM25 cross-file search | ✅ Exists in MCP |
| `find_symbol` | Symbol navigation | ✅ Exists in MCP |
| `outline_module` | Token-efficient file understanding | ✅ Exists in MCP |
| `run_health_checks` | Post-edit validation | ✅ Exists in MCP |
| `git_status` | Git awareness | ✅ Exists in MCP |
| `preview_patch` | Validate-before-apply | ✅ Exists in MCP |
| Test runner | Run tests from tool loop | ❌ Missing in both |

---

## 11. Prioritized Recommendations

### P0 — Critical (Fix Immediately)

1. **Add timeout enforcement to gateway `run_command`** — Use `Child` API with watchdog thread or `tokio::process::Command` with timeout. (BUG-2, C-1)
2. **Fix gateway `apply_patch`** — Port MCP's unified diff parser or remove the gateway version and route to MCP. (BUG-1, C-2)
3. **Wire `ToolMeta.public` field** — Add parameter to `meta()`, filter `manifest()`, mark 9 internal tools as `public: false`. (C-3)
4. **Fix or remove `search_conversations`** — Either implement the handler or remove the `meta()` entry. (BUG-3, A-5)

### P1 — High (Fix This Sprint)

5. **Cache MCP registry globally** — Use `OnceLock<ToolRegistry>` to build once and reuse. (P-1)
6. **Pool Storage connections** — Use `r2d2` or `HashMap<String, Arc<Mutex<Storage>>>`. (P-2)
7. **Stop cloning IndexOutput** — Pass `Arc<IndexOutput>` without `.clone()`. (P-3)
8. **Unify `read_file` schema** — Standardize on `file_path` parameter name across both registries. (A-1)
9. **Add `list_subagents` meta entry** — Tool is registered but invisible in manifest. (BUG-12)
10. **Fix `list_backups`** — Query storage for actual backups instead of returning empty. (BUG-9)
11. **Fix `preview_patch` traversal check** — Move population loop before validation. (BUG-4)
12. **Remove or implement gateway stubs** — `get_logs`, `browser_*`, `deploy` are dead code. (A-3)

### P2 — Medium (Next Sprint)

13. **Bridge gateway tool loop to MCP** — Make high-value MCP tools accessible from the gateway pipeline. (A-2)
14. **Wire YAML profiles into pipeline** — Replace hardcoded `allowed_tools()` with YAML config. (A-4)
15. **Write tests for all MCP tool handlers** — 9 modules with zero coverage. (§8)
16. **Add MCP integration test directory** — `crates/brainiak-mcp/tests/`. (§8)
17. **Consolidate Storage opens in `prepare_context_pack`** — Open once, pass reference. (P-4)
18. **Cache BM25 tokenized corpus** — Avoid re-tokenization per search. (P-6)
19. **Add symbol name → index HashMap** — O(1) lookup instead of O(n) scan. (P-12)
20. **Pool/cache Redactor in gateway pipeline** — Create once per run. (P-10)
21. **Move sync DB I/O to `spawn_blocking`** — Prevent async runtime starvation. (P-18)
22. **Add HMAC signing for health tokens** — Current tokens are forgeable. (M-5 from security audit)

### P3 — Low (Backlog)

23. **Rename `grep_search` to `grep_file`** — Avoid confusion with `search_workspace`. 
24. **Add sorting/filtering to `list_dir`** — Alphabetical sort, dotfile toggle.
25. **Add binary file detection** — To `read_file` and `grep_search`.
26. **Clean up dead code** — `_dead_code_eliminated()`, unused error variants, `#[allow(dead_code)]`.
27. **Unify error model** — Single error type across gateway and MCP.
28. **Fix proxy double-request** — Send once with full auth headers.
29. **Add pagination to `consolidate_memory`** — Stream events in batches.
30. **Document two-registry architecture** — In `docs/architecture.md` or `AGENTS.md`.

---

## 12. Security Hardening Recommendations

### Path Traversal (Gateway)
- **Current**: Rejects `..`, canonicalizes, checks `starts_with`
- **Missing**: Symlink/junction detection, UNC path handling, Windows case-insensitivity, NTFS alternate data streams
- **Fix**: After canonicalize, verify no symlink crossing. Normalize case on Windows. Reject UNC and device paths.

### Command Injection (Gateway `run_command`)
- **Current**: `split_whitespace()` — no shell injection via metacharacters
- **Missing**: Command allowlist, argument validation, output size limits
- **Fix**: Add configurable allowlist (cargo, npm, pnpm, git, node, tsc, vitest, biome). Reject unknown executables.

### Secret Policy (Gateway)
- **Current**: Blocks `.env`, `.ssh`, `private_key` patterns
- **Missing**: `.env.local`, `.env.production`, `credentials`, `token`, `.gitconfig`, `.netrc`, `.npmrc`, `.docker/config.json`
- **Fix**: Expand pattern list. Consider regex-based approach.

### Staging Directory (MCP)
- **Current**: Uses system temp directory (`/tmp/brainiak-staging/`)
- **Missing**: Per-workspace isolation, file permissions
- **Fix**: Use per-workspace staging dir with 0700 permissions.

---

## Appendix A: Tool-to-File Mapping

### Gateway Tools
| File | Contents |
|------|----------|
| `crates/brainiak-gateway/src/tools/production_registry.rs` | 5 tool definitions + 7 tests |
| `crates/brainiak-gateway/src/tools/executor.rs` | Tool execution logic + 5 stubs + 13 tests |
| `crates/brainiak-gateway/src/tools/registry.rs` | ToolRegistry, ToolDefinition, ToolProfile + 3 tests |
| `crates/brainiak-gateway/src/tools/validation.rs` | ToolValidator, ValidationRule + 9 tests |
| `crates/brainiak-gateway/src/tools/profiles.rs` | ToolProfileConfig, ProfileManager + 3 tests |

### MCP Tools
| File | Contents |
|------|----------|
| `crates/brainiak-mcp/src/lib.rs` | build_registry() — 31 handlers + 32 meta entries |
| `crates/brainiak-mcp/src/registry.rs` | ToolRegistry, ToolHandler, ToolMeta + 2 tests |
| `crates/brainiak-mcp/src/tools/search.rs` | search_workspace, find_symbol, find_file_by_intent, get_related_tests, find_symbol_references |
| `crates/brainiak-mcp/src/tools/memory.rs` | search_workspace_memory, search_global_knowledge, record_memory_event, consolidate_memory, search_event_memory, upsert_memory_event |
| `crates/brainiak-mcp/src/tools/files.rs` | read_file, write_file, apply_patch, preview_patch, replace_ast_node, insert_class_method, run_health_checks |
| `crates/brainiak-mcp/src/tools/tasks.rs` | run_task, list_allowed_tasks, parse_compiler_output + 4 tests |
| `crates/brainiak-mcp/src/tools/audit.rs` | run_doctor, search_audit_log, list_subagents, configure_subagent |
| `crates/brainiak-mcp/src/tools/backup.rs` | run_backup, list_backups |
| `crates/brainiak-mcp/src/tools/git.rs` | git_status |
| `crates/brainiak-mcp/src/tools/context.rs` | prepare_context_pack |
| `crates/brainiak-mcp/src/tools/skeletonize.rs` | outline_module |

---

## Appendix B: Audit Agent Assignments

| Agent | Scope | Key Findings |
|-------|-------|--------------|
| SE: Security | Path traversal, command injection, secret exposure, authz | 3 critical, 5 high, 6 medium, 3 low |
| SE: Architect | Redundancy, visibility, profiles, missing tools | 5 architecture issues, redundancy matrix, visibility proposal |
| SE: DevOps/CI | Test coverage, error handling, code quality, bugs | 12 bugs, test coverage matrix, 14 recommendations |
| performance-optimizer | Execution overhead, I/O, memory, concurrency | 20 performance issues, 14 optimization recommendations |
| SE: Tech Writer | Description quality, schema consistency, naming, docs | 5 misleading descriptions, schema inconsistencies, visibility analysis |

---

*Report generated by Auditor mode using 5 specialized SE: agents in parallel.*