# Sprint 48: Test Coverage & Code Quality

> **Date:** 2026-06-21
> **Sprint:** 48
> **Theme:** Add tests for all 31 MCP tools, fix remaining bugs, clean up dead code
> **Duration:** 2 weeks
> **Dependencies:** Sprint 47 (Security Hardening & Architecture)
> **Status:** ✅ Complete — commit `d4cf51b`
> **Audit Reference:** Tool Audit Report — §8 Test Coverage, BUG-5, BUG-6, BUG-7, BUG-8, BUG-10, P-6, P-12, P-16

---

## 1. Executive Summary

The audit found that 9 of 11 MCP tool modules have zero test coverage, and the `crates/brainiak-mcp/tests/` directory doesn't exist. This sprint adds comprehensive tests for all MCP tool handlers, creates integration tests, fixes remaining low-severity bugs, and cleans up dead code identified across both tool layers.

---

## 2. Goals & Objectives

| #   | Goal                                      | KPI                   | Audit Gap Addressed |
| --- | ----------------------------------------- | --------------------- | ------------------- |
| G1  | Add tests for MCP search tools            | 5 search tools tested | §8                  |
| G2  | Add tests for MCP memory tools            | 6 memory tools tested | §8                  |
| G3  | Add tests for MCP file tools              | 7 file tools tested   | §8                  |
| G4  | Add tests for MCP audit/backup/git tools  | 7 tools tested        | §8                  |
| G5  | Create MCP integration test directory     | E2E tests exist       | §8                  |
| G6  | Fix remaining bugs (BUG-5 through BUG-10) | All bugs resolved     | BUG-5..10           |
| G7  | Clean up dead code                        | No unused code        | §3 Code Quality     |
| G8  | Add BM25 cache and symbol hash index      | O(1) symbol lookup    | P-6, P-12           |

---

## 3. Tickets

### UX-4801: Add Tests for MCP Search Tools

**Priority:** P1
**Type:** Test
**Files:**

- `crates/brainiak-mcp/src/tools/search.rs` (add `#[cfg(test)] mod tests`)

**Description:**

All 5 search tool handlers have zero test coverage:

- `search_workspace` — BM25-ranked cross-file search
- `find_symbol` — symbol definition lookup
- `find_file_by_intent` — natural language file discovery
- `get_related_tests` — test file discovery
- `find_symbol_references` — SCIP/LSIF-style reference navigation

Add inline tests for each:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;
    use brainiak_indexer::IndexOutput;

    fn make_index() -> IndexOutput {
        // Create a minimal test index with known files/symbols
    }

    #[test]
    fn test_search_workspace_returns_results() {
        let index = make_index();
        let request = ToolRequest::from_json(json!({
            "workspace_id": "test-ws",
            "query": "function main"
        })).unwrap();
        let result = search_workspace(&request, &index, Some("proj"), "test.db").await;
        assert!(result.ok);
    }

    #[test]
    fn test_find_symbol_returns_definition() {
        // Test finding a known symbol
    }

    #[test]
    fn test_find_symbol_no_match_returns_empty() {
        // Test finding a non-existent symbol
    }

    #[test]
    fn test_find_file_by_intent_returns_files() {
        // Test natural language file discovery
    }

    #[test]
    fn test_get_related_tests_returns_test_files() {
        // Test test file discovery
    }

    #[test]
    fn test_find_symbol_references_returns_refs() {
        // Test reference navigation
    }
}
```

**Acceptance Criteria:**

- Each of the 5 search tools has at least 2 tests (happy path + edge case)
- Tests use a minimal test index fixture
- Tests cover: valid query, no results, missing parameters
- All new tests pass
- `cargo test -p brainiak-mcp` succeeds

---

### UX-4802: Add Tests for MCP Memory Tools

**Priority:** P1
**Type:** Test
**Files:**

- `crates/brainiak-mcp/src/tools/memory.rs` (add `#[cfg(test)] mod tests`)

**Description:**

All 6 memory tool handlers have zero test coverage:

- `search_workspace_memory` — hybrid search with embedding fallback
- `search_global_knowledge` — cross-workspace search
- `record_memory_event` — event recording with dedup
- `consolidate_memory` — episode creation
- `search_event_memory` — event table search
- `upsert_memory_event` — semantic dedup upsert

Add inline tests for each:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn setup_test_db() -> String {
        // Create temp DB with test data
    }

    #[test]
    fn test_record_memory_event_creates_event() {
        // Record an event and verify it exists
    }

    #[test]
    fn test_record_memory_event_dedup() {
        // Record same event twice, verify dedup
    }

    #[test]
    fn test_search_workspace_memory_returns_results() {
        // Record events, then search
    }

    #[test]
    fn test_search_workspace_memory_no_results() {
        // Search with no matching events
    }

    #[test]
    fn test_consolidate_memory_creates_episodes() {
        // Record events, consolidate, verify episodes
    }

    #[test]
    fn test_consolidate_memory_dry_run() {
        // Dry run doesn't create episodes
    }

    #[test]
    fn test_search_event_memory_filters_by_type() {
        // Filter by event_type
    }

    #[test]
    fn test_upsert_memory_event_dedup() {
        // Upsert with semantic similarity dedup
    }

    #[test]
    fn test_search_global_knowledge_cross_workspace() {
        // Search across workspaces
    }
}
```

**Acceptance Criteria:**

- Each of the 6 memory tools has at least 2 tests
- Tests use a temporary test database
- Tests cover: create, search, consolidate, dedup, no results
- All new tests pass

---

### UX-4803: Add Tests for MCP File Tools

**Priority:** P1
**Type:** Test
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs` (add `#[cfg(test)] mod tests`)

**Description:**

All 7 file tool handlers have zero test coverage:

- `read_file` — file reading with offset/limit
- `write_file` — file writing with protected path checks
- `apply_patch` — unified diff application
- `preview_patch` — staging tree with diff stats
- `replace_ast_node` — AST node replacement
- `insert_class_method` — method insertion
- `run_health_checks` — multi-language health checks

Add inline tests for each:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_file_returns_content() {
        // Create temp file, read it, verify content
    }

    #[test]
    fn test_read_file_with_offset_limit() {
        // Test offset/limit pagination
    }

    #[test]
    fn test_read_file_not_found() {
        // Non-existent file returns error
    }

    #[test]
    fn test_write_file_creates_new() {
        // Write to new file
    }

    #[test]
    fn test_write_file_protected_path_rejected() {
        // Protected path is rejected
    }

    #[test]
    fn test_apply_patch_unified_diff() {
        // Apply a real unified diff
    }

    #[test]
    fn test_apply_patch_malformed_diff() {
        // Malformed diff returns error
    }

    #[test]
    fn test_preview_patch_returns_staging_id() {
        // Preview returns staging_id and diff stats
    }

    #[test]
    fn test_replace_ast_node_replaces_function() {
        // Replace a function node
    }

    #[test]
    fn test_insert_class_method_at_end() {
        // Insert method at end of class
    }

    #[test]
    fn test_run_health_checks_cargo() {
        // Run cargo check in test workspace
    }
}
```

**Acceptance Criteria:**

- Each of the 7 file tools has at least 2 tests
- Tests use temporary files and directories
- Tests cover: valid input, invalid input, edge cases
- All new tests pass

---

### UX-4804: Add Tests for MCP Audit, Backup & Git Tools

**Priority:** P1
**Type:** Test
**Files:**

- `crates/brainiak-mcp/src/tools/audit.rs` (add tests)
- `crates/brainiak-mcp/src/tools/backup.rs` (add tests)
- `crates/brainiak-mcp/src/tools/git.rs` (add tests)
- `crates/brainiak-mcp/src/tools/context.rs` (add tests)
- `crates/brainiak-mcp/src/tools/skeletonize.rs` (add tests)

**Description:**

All audit, backup, git, context, and skeletonize tools have zero test coverage:

- `run_doctor` — 6 health checks
- `search_audit_log` — audit log search
- `list_subagents` — profile listing
- `configure_subagent` — profile CRUD
- `run_backup` — encrypted backup creation
- `list_backups` — backup listing (fixed in UX-4506)
- `git_status` — git state with memory recording
- `prepare_context_pack` — ranked context extraction
- `outline_module` — AST skeleton extraction

Add inline tests for each:

```rust
// audit.rs tests
#[test]
fn test_run_doctor_returns_6_checks() { ... }
#[test]
fn test_search_audit_log_returns_entries() { ... }
#[test]
fn test_list_subagents_returns_profiles() { ... }
#[test]
fn test_configure_subagent_creates_profile() { ... }

// backup.rs tests
#[test]
fn test_run_backup_creates_backup() { ... }
#[test]
fn test_list_backups_returns_backups() { ... }

// git.rs tests
#[test]
fn test_git_status_returns_state() { ... }

// context.rs tests
#[test]
fn test_prepare_context_pack_returns_snippets() { ... }

// skeletonize.rs tests
#[test]
fn test_outline_module_returns_skeleton() { ... }
#[test]
fn test_outline_module_with_max_depth() { ... }
```

**Acceptance Criteria:**

- Each tool has at least 1 test
- Tests use temporary databases and files
- All new tests pass

---

### UX-4805: Create MCP Integration Test Directory

**Priority:** P1
**Type:** Test
**Files:**

- `crates/brainiak-mcp/tests/integration_test.rs` (new)
- `crates/brainiak-mcp/tests/common/mod.rs` (new)

**Description:**

The `crates/brainiak-mcp/tests/` directory doesn't exist. Create integration tests that build the registry and dispatch tools end-to-end:

```rust
// crates/brainiak-mcp/tests/integration_test.rs
use brainiak_mcp::build_registry;
use brainiak_core::ToolRequest;

mod common;

#[tokio::test]
async fn test_registry_has_31_handlers() {
    let registry = build_registry();
    assert_eq!(registry.handler_count(), 31);
}

#[tokio::test]
async fn test_manifest_has_22_public_tools() {
    let registry = build_registry();
    let manifest = registry.manifest();
    let tools = manifest.as_array().unwrap();
    assert_eq!(tools.len(), 22); // After UX-4503 hides 9 internal + 1 orphan
}

#[tokio::test]
async fn test_dispatch_known_tool() {
    let registry = build_registry();
    let request = ToolRequest::from_json(json!({
        "workspace_id": "test",
        "query": "test"
    })).unwrap();
    let result = registry.dispatch("search_workspace", request, ...).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_dispatch_unknown_tool_returns_error() {
    let registry = build_registry();
    let result = registry.dispatch("nonexistent_tool", ...).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_dispatch_internal_tool_works() {
    // Internal tools should still be dispatchable even if not in manifest
    let registry = build_registry();
    let result = registry.dispatch("run_doctor", ...).await;
    assert!(result.is_ok());
}
```

```rust
// crates/brainiak-mcp/tests/common/mod.rs
pub fn setup_test_workspace() -> TempDir { ... }
pub fn make_test_index() -> IndexOutput { ... }
pub fn setup_test_db() -> String { ... }
```

**Acceptance Criteria:**

- `crates/brainiak-mcp/tests/` directory exists
- At least 5 integration tests pass
- Tests cover: registry size, manifest filtering, known/unknown dispatch, internal tool dispatch
- `cargo test -p brainiak-mcp --test integration_test` succeeds

---

### UX-4806: Fix Remaining Bugs (BUG-5 through BUG-10)

**Priority:** P2
**Type:** Bug
**Files:**

- `crates/brainiak-mcp/src/lib.rs` (BUG-5, BUG-10)
- `crates/brainiak-gateway/src/tools/executor.rs` (BUG-6, BUG-7, BUG-8)

**Description:**

Fix remaining low-severity bugs:

**BUG-5: Proxy mode sends every request twice**

- File: `crates/brainiak-mcp/src/lib.rs` (~line 1080)
- The proxy sends the request body once (discarding response to check if primary is alive), then constructs a second request with auth headers.
- Fix: Send the request once with full auth headers. Use a HEAD request or connection check instead of a full POST probe.

**BUG-6: `grep_search` searches single file, not "files"**

- File: `crates/brainiak-gateway/src/tools/executor.rs:323-347`
- Description says "Search for a pattern in files" (plural) but only searches one file.
- Fix: Update description to "Search for a pattern in a file" OR add directory search support.

**BUG-7: `grep_search` fails silently on binary files**

- File: `crates/brainiak-gateway/src/tools/executor.rs:323-347`
- `read_to_string` fails on binary content with opaque error.
- Fix: Detect binary content and return a clear "binary file, skipping" message.

**BUG-8: `list_dir` has no sorting or hidden-file control**

- File: `crates/brainiak-gateway/src/tools/executor.rs:380-401`
- Entries are unsorted, hidden files shown, no symlink handling.
- Fix: Sort alphabetically, add `show_hidden` parameter, mark symlinks.

**BUG-10: `_dead_code_eliminated()` is empty leftover**

- File: `crates/brainiak-mcp/src/lib.rs:920`
- Fix: Remove the function entirely.

**Acceptance Criteria:**

- BUG-5: Proxy sends request once, not twice
- BUG-6: `grep_search` description is accurate (or supports multi-file)
- BUG-7: Binary files return clear message, not opaque error
- BUG-8: `list_dir` sorts alphabetically, supports `show_hidden` param
- BUG-10: `_dead_code_eliminated()` removed
- New tests for each fix
- Existing tests pass

---

### UX-4807: Clean Up Dead Code

**Priority:** P2
**Type:** Refactor
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/src/registry.rs`

**Description:**

Clean up all dead code identified in the audit:

1. **Gateway executor.rs**:
   - Remove `ExecutionError::Timeout` if unused after UX-4501 (it should now be used)
   - Remove `ExecutionError::ValidationFailed` if never constructed
   - Remove `#[allow(dead_code)]` on `ToolExecutor::new()`, `with_policy()`, `policy` field if unused
   - If used, remove the `#[allow(dead_code)]` attribute

2. **MCP lib.rs**:
   - Remove `detect_workspace_from_cwd` (marked `#[allow(dead_code)]`)
   - Remove `_dead_code_eliminated()` (BUG-10, if not done in UX-4806)

3. **MCP registry.rs**:
   - Fix `ToolMeta.name` field (already done in UX-4503, verify)

4. **General**:
   - Run `cargo clippy --workspace -- -W clippy::all` and fix all warnings
   - Remove unused imports
   - Remove unused dependencies from Cargo.toml

**Acceptance Criteria:**

- No `#[allow(dead_code)]` attributes remain (unless justified with comment)
- `cargo clippy --workspace -- -D warnings` passes
- No unused imports
- No unused dependencies
- All tests pass

---

### UX-4808: Add BM25 Cache and Symbol Hash Index

**Priority:** P2
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/tools/search.rs`
- `crates/brainiak-indexer/src/lib.rs`

**Description:**

Two performance issues remain:

- P-6: BM25 document vectors are rebuilt on every `search_workspace` call
- P-12: `find_symbol` does O(n) linear scan, no hash index

**BM25 Cache:**
Cache tokenized document vectors alongside `IndexOutput`:

```rust
// In IndexOutput or a wrapper
pub struct SearchIndex {
    pub index: IndexOutput,
    pub bm25_cache: OnceLock<Bm25Cache>,
}

impl SearchIndex {
    pub fn bm25(&self) -> &Bm25Cache {
        self.bm25_cache.get_or_init(|| Bm25Cache::build(&self.index))
    }
}
```

**Symbol Hash Index:**
Add a `HashMap<String, Vec<usize>>` mapping symbol names to index positions:

```rust
// In IndexOutput
pub struct IndexOutput {
    // ... existing fields ...
    pub symbol_index: HashMap<String, Vec<usize>>,  // NEW: O(1) lookup
}
```

Build the hash index during indexing, not during search.

**Acceptance Criteria:**

- BM25 tokenized corpus is cached, not rebuilt per search
- `find_symbol` uses O(1) hash lookup instead of O(n) scan
- Search performance is measurably improved (benchmark before/after)
- New test: repeated searches use cache (verify via timing or mock)
- New test: symbol lookup is O(1)
- Existing tests pass

---

## 4. Acceptance Criteria

```
All 31 MCP tools have at least 1 test.
MCP integration test directory exists with 5+ tests.
BUG-5 through BUG-10 are fixed.
No dead code or #[allow(dead_code)] remains.
cargo clippy --workspace -- -D warnings passes.
BM25 corpus is cached, not rebuilt per search.
Symbol lookup uses O(1) hash index.
All 1000+ existing tests still pass.
Health check: 7/7 gates pass.
```

---

## 5. Definition of Done

- [ ] UX-4801: Tests for 5 MCP search tools
- [ ] UX-4802: Tests for 6 MCP memory tools
- [ ] UX-4803: Tests for 7 MCP file tools
- [ ] UX-4804: Tests for audit/backup/git/context/skeletonize tools
- [ ] UX-4805: MCP integration test directory created
- [ ] UX-4806: BUG-5 through BUG-10 fixed
- [ ] UX-4807: Dead code cleaned up, clippy passes
- [ ] UX-4808: BM25 cache and symbol hash index
- [ ] All tests pass
- [ ] Health check: 7/7 gates pass
