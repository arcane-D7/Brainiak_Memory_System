# Sprint 49: Documentation, Polish & Final Hardening

> **Date:** 2026-06-21
> **Sprint:** 49
> **Theme:** Fix misleading descriptions, unify error model, add missing tools, document architecture
> **Duration:** 2 weeks
> **Dependencies:** Sprint 48 (Test Coverage & Code Quality)
> **Status:** ✅ Complete — commit `d4cf51b`
> **Audit Reference:** Tool Audit Report — §9 Documentation, §10 Missing Tools, P-9, P-13, P-14, P-15, P-17, P-19, P-20

---

## 1. Executive Summary

This final sprint addresses all remaining audit findings: misleading tool descriptions, inconsistent error models, missing gateway tools, remaining performance optimizations, and architecture documentation. After this sprint, the tool audit scorecard should reach 9.5+/10 across all dimensions.

---

## 2. Goals & Objectives

| #   | Goal                                             | KPI                       | Audit Gap Addressed |
| --- | ------------------------------------------------ | ------------------------- | ------------------- |
| G1  | Fix all misleading tool descriptions             | 0 misleading descriptions | §9                  |
| G2  | Unify error model between gateway and MCP        | Single error type         | §3 Code Quality     |
| G3  | Add missing gateway tools (test runner, git ops) | 14 gateway tools total    | §10                 |
| G4  | Optimize remaining performance issues            | All P2/P3 resolved        | P-9, P-13..20       |
| G5  | Document two-registry architecture               | Architecture doc exists   | §6 Recommendations  |
| G6  | Add staging directory permissions                | 0700 perms on staging     | Security L-3        |
| G7  | Add pattern length limits                        | 10KB max pattern          | Security M-6        |

---

## 3. Tickets

### UX-4901: Fix All Misleading Tool Descriptions

**Priority:** P1
**Type:** Documentation
**Files:**

- `crates/brainiak-gateway/src/tools/production_registry.rs`
- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/src/tools/backup.rs`

**Description:**

Several tool descriptions are misleading or inaccurate:

1. **Gateway `apply_patch`** — After UX-4502 fixes the implementation, update the description to accurately reflect unified diff parsing:

   ```
   "Apply a unified diff patch to a file within the workspace. Requires approval."
   ```

2. **Gateway `grep_search`** — Clarify it's substring matching in a single file:

   ```
   "Search for a substring pattern in a single file using case-sensitive matching."
   ```

3. **MCP `list_backups`** — After UX-4506 fixes the implementation, remove any stub disclaimers:

   ```
   "List available workspace backups with metadata (size, file count, encryption status)."
   ```

4. **Gateway `run_command`** — Add security context:

   ```
   "Execute a shell command in the workspace. Only allowlisted commands are permitted. Process is killed after timeout_ms. Requires approval."
   ```

5. **MCP `search_conversations`** — After UX-4504 implements the handler, update description:

   ```
   "Search conversation messages for a workspace. Returns matching messages with context."
   ```

6. **All internal tools** — Ensure "(internal)" prefix is consistent:
   - `search_event_memory`, `upsert_memory_event`, `run_doctor`, `search_audit_log`
   - `run_backup`, `list_backups`, `git_status`, `search_conversations`, `configure_subagent`

7. **Add doc comments** to handler functions that lack them:
   - `write_file_tool`, `list_backups_tool`, `search_audit_log_tool`

**Acceptance Criteria:**

- All tool descriptions accurately reflect their implementation
- No description claims behavior the code doesn't deliver
- All internal tools have consistent "(internal)" prefix
- All handler functions have doc comments
- New test: description audit — verify each description matches behavior

---

### UX-4902: Unify Error Model Between Gateway and MCP

**Priority:** P2
**Type:** Refactor
**Files:**

- `crates/brainiak-core/src/errors.rs` (new or extend)
- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/validation.rs`
- `crates/brainiak-mcp/src/tools/*.rs`

**Description:**

The gateway uses typed `ExecutionError`/`ValidationError` enums, while MCP returns `anyhow::Result<ToolResponse>` with inline JSON error payloads. This makes unified error handling impossible.

Create a unified error type in `brainiak-core`:

```rust
// crates/brainiak-core/src/errors.rs
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("tool '{0}' not found")]
    NotFound(String),

    #[error("invalid arguments: {0}")]
    InvalidArgs(String),

    #[error("path '{0}' escapes workspace boundary")]
    PathEscape(String),

    #[error("path '{0}' contains unsafe traversal")]
    PathTraversal(String),

    #[error("access to '{0}' is blocked by secret policy")]
    SecretPolicy(String),

    #[error("destructive action '{0}' requires approval")]
    ApprovalRequired(String),

    #[error("command '{0}' is not in the allowlist")]
    CommandBlocked(String),

    #[error("execution timed out after {0}ms")]
    Timeout(u64),

    #[error("execution failed: {0}")]
    Execution(String),

    #[error("internal error: {0}")]
    Internal(String),
}
```

Both gateway and MCP convert to this type. Tool responses use a consistent format:

```rust
pub struct ToolResponse {
    pub ok: bool,
    pub data: serde_json::Value,
    pub error: Option<ToolError>,
    pub metadata: ResponseMetadata,
}
```

**Acceptance Criteria:**

- Single `ToolError` type in `brainiak-core`
- Gateway executor converts `ExecutionError` → `ToolError`
- MCP tools convert `anyhow::Error` → `ToolError`
- Tool responses use consistent format across both registries
- Existing tests pass (with updated error types)

---

### UX-4903: Add Missing Gateway Tools

**Priority:** P2
**Type:** Feature
**Files:**

- `crates/brainiak-gateway/src/tools/production_registry.rs`
- `crates/brainiak-gateway/src/tools/executor.rs`

**Description:**

After UX-4706 bridges 7 MCP tools, the gateway has 12 tools. Add the remaining missing tools:

1. **`git_commit`** — Stage and commit changes:

   ```
   "Stage and commit changes with a Conventional Commits message."
   ```

2. **`git_diff`** — Show unstaged changes:

   ```
   "Show unstaged changes in the workspace."
   ```

3. **`run_tests`** — Run the project test suite:

   ```
   "Run the project test suite (cargo test, vitest, etc.) and return results."
   ```

4. **`list_files`** — List all files matching a pattern:
   ```
   "List all files in the workspace matching a glob pattern."
   ```

These tools delegate to MCP handlers or implement directly in the gateway executor.

**Acceptance Criteria:**

- 4 new gateway tools registered and functional
- Gateway has 16 total tools (12 existing + 4 new)
- Each new tool has at least 2 tests
- New tools follow existing patterns (approval, validation, redaction)
- Existing tests pass

---

### UX-4904: Optimize Remaining Performance Issues

**Priority:** P2
**Type:** Performance
**Files:**

- `crates/brainiak-mcp/src/tools/git.rs` (P-9, P-16)
- `crates/brainiak-mcp/src/tools/memory.rs` (P-17)
- `crates/brainiak-gateway/src/tools/executor.rs` (P-13, P-19, P-20)
- `crates/brainiak-gateway/src/tools/registry.rs` (P-15)

**Description:**

Fix remaining P2/P3 performance issues:

**P-9: Gate `git_status` event recording**

- Add `record_event: bool` parameter (default: false)
- Only record to event DB when explicitly requested

**P-13: Gateway `grep_search` reads entire file into memory**

- Use `BufReader::read_line` for streaming
- Add file size limit (default: 10MB)

**P-15: `schemas_for_profile` clones JSON Value**

- Return `Vec<(&str, &Value)>` instead of cloning

**P-16: `git_status` records to DB on every call**

- Already addressed in P-9

**P-17: `consolidate_memory` loads entire graph**

- Add pagination: process events in batches of 1000
- Use `LIMIT` and `OFFSET` in SQL queries

**P-19: Gateway `read_file` reads entire file**

- Already fixed in UX-4607 (offset/limit support)

**P-20: Gateway `list_dir` eagerly collects entries**

- Use streaming iterator instead of collecting to Vec

**Acceptance Criteria:**

- `git_status` doesn't record to DB by default
- `grep_search` streams large files instead of reading all
- `schemas_for_profile` returns references, not clones
- `consolidate_memory` processes in batches
- `list_dir` uses streaming
- New tests for each optimization
- Existing tests pass

---

### UX-4905: Document Two-Registry Architecture

**Priority:** P2
**Type:** Documentation
**Files:**

- `docs/architecture/tool-architecture.md` (new)
- `AGENTS.md` (update)

**Description:**

Document the two-registry architecture so future developers understand why there are separate registries and how they interact:

```markdown
# Tool Architecture

## Two-Registry Design

Brainiak has two independent tool registries:

### Gateway Registry (`crates/brainiak-gateway/src/tools/production_registry.rs`)

- **Caller**: LLM via provider tool-calling (OpenAI function calling format)
- **Purpose**: Tools available during the gateway pipeline's tool loop
- **Tools**: 16 (5 original + 7 bridged from MCP + 4 new)
- **Profiles**: Readonly, Coder, Troubleshooter (YAML-configurable)

### MCP Registry (`crates/brainiak-mcp/src/lib.rs`)

- **Caller**: MCP clients via JSON-RPC (stdio/HTTP transport)
- **Purpose**: Tools available to MCP-compatible AI assistants
- **Tools**: 31 handlers (22 public + 9 internal)
- **Visibility**: `ToolMeta.public` field controls manifest visibility

### Interaction

- Gateway can bridge to MCP tools via delegation (UX-4706)
- Both registries share the unified `ToolError` type (UX-4902)
- File path resolution uses shared `resolve_file_path()` logic
- Unified diff parsing uses shared `diff_parser` module (UX-4502)

### Adding a New Tool

1. Implement the handler in `crates/brainiak-mcp/src/tools/`
2. Register in `build_registry()` with `register_sync()` or `register()`
3. Add `meta()` entry with description and schema
4. If model-visible, use `meta()`. If internal-only, use `meta_internal()`
5. If the tool should be available via the gateway, also register in `build_production_registry()`
6. Add tests in the tool module
7. Add integration test in `tests/integration_test.rs`
```

Also update `AGENTS.md` with a brief reference to the tool architecture.

**Acceptance Criteria:**

- `docs/architecture/tool-architecture.md` exists and is comprehensive
- Document explains two-registry design, interaction, and how to add tools
- `AGENTS.md` references the architecture doc
- Code examples in docs are accurate and tested

---

### UX-4906: Add Staging Directory Permissions

**Priority:** P2
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/src/tools/files.rs`

**Description:**

Staging files are written to the system temp directory (`/tmp/brainiak-staging/` or `%TEMP%/brainiak-staging/`). On multi-tenant systems, other users could read staged file content.

Use a per-workspace staging directory with restricted permissions:

```rust
fn staging_dir(workspace_id: &str) -> PathBuf {
    let base = std::env::temp_dir().join("brainiak-staging").join(workspace_id);
    if !base.exists() {
        std::fs::create_dir_all(&base).ok();
        // Set permissions to 0700 on Unix
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&base).unwrap().permissions();
            perms.set_mode(0o700);
            std::fs::set_permissions(&base, perms).ok();
        }
    }
    base
}
```

On Windows, ensure the directory ACL restricts access to the current user only.

**Acceptance Criteria:**

- Staging directory is per-workspace (not shared)
- Unix: directory has 0700 permissions
- Windows: directory ACL restricts to current user
- New test: staging dir is workspace-specific
- Existing tests pass

---

### UX-4907: Add Pattern Length Limits and File Size Guards

**Priority:** P2
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/validation.rs`

**Description:**

Add input size limits to prevent DoS:

1. **`grep_search` pattern length limit**:

```rust
const MAX_PATTERN_LEN: usize = 10_000; // 10KB

let pattern = args.get("pattern")
    .and_then(|v| v.as_str())
    .ok_or_else(|| ExecutionError::ExecutionError("missing 'pattern'".into()))?;

if pattern.len() > MAX_PATTERN_LEN {
    return Err(ExecutionError::ExecutionError(
        format!("pattern exceeds max length of {} bytes", MAX_PATTERN_LEN)
    ));
}
```

2. **`read_file` file size limit**:

```rust
const MAX_FILE_SIZE: u64 = 10_485_760; // 10MB

let metadata = std::fs::metadata(&resolved)?;
if metadata.len() > MAX_FILE_SIZE {
    return Err(ExecutionError::ExecutionError(
        format!("file size {} exceeds max of {} bytes", metadata.len(), MAX_FILE_SIZE)
    ));
}
```

3. **`run_command` output size limit**:

```rust
const MAX_OUTPUT_SIZE: usize = 1_048_576; // 1MB
// Truncate output if exceeds limit
```

4. **`configure_subagent` profile size limit**:

```rust
const MAX_PROFILE_SIZE: usize = 65_536; // 64KB
```

**Acceptance Criteria:**

- `grep_search` rejects patterns > 10KB
- `read_file` rejects files > 10MB
- `run_command` truncates output > 1MB
- `configure_subagent` rejects profiles > 64KB
- New tests for each limit
- Existing tests pass

---

### UX-4908: Update Sprint Planning README

**Priority:** P2
**Type:** Documentation
**Files:**

- `sprint-planning/README.md`

**Description:**

Update the sprint planning README to include sprints 45-49:

```markdown
| 45 | [Critical Security & Bug Fixes](./sprint-45/plan.md) | ⏳ Planned | Sprint 44 | 1 week |
| 46 | [Performance Critical Fixes](./sprint-46/plan.md) | ⏳ Planned | Sprint 45 | 2 weeks |
| 47 | [Security Hardening & Architecture](./sprint-47/plan.md) | ⏳ Planned | Sprint 46 | 2 weeks |
| 48 | [Test Coverage & Code Quality](./sprint-48/plan.md) | ⏳ Planned | Sprint 47 | 2 weeks |
| 49 | [Documentation, Polish & Final Hardening](./sprint-49/plan.md) | ⏳ Planned | Sprint 48 | 2 weeks |
```

Also add a section documenting the tool audit:

```markdown
## Sprints 45-49: Tool Audit Remediation (2026-06-21)

A comprehensive tool audit identified 3 critical security vulnerabilities, 5 architecture issues,
12 confirmed bugs, and 20 performance bottlenecks across 36 tools. Sprints 45-49 address all
findings in priority order.

**Source audit:** [`audits/deprecated/tool-audit-report.md`](../audits/deprecated/tool-audit-report.md)

| Sprint | Theme                                   | Tickets | Priority |
| ------ | --------------------------------------- | ------- | -------- |
| **45** | Critical Security & Bug Fixes           | 8       | P0       |
| **46** | Performance Critical Fixes              | 7       | P0-P1    |
| **47** | Security Hardening & Architecture       | 7       | P1-P2    |
| **48** | Test Coverage & Code Quality            | 8       | P1-P2    |
| **49** | Documentation, Polish & Final Hardening | 8       | P1-P2    |
```

**Acceptance Criteria:**

- README includes sprints 45-49 in the table
- Tool audit section is added
- Links to sprint plans are correct
- Audit report is referenced

---

## 4. Final Scorecard Target

| Area                       | Sprint 44 Score | Target after Sprint 49 |
| -------------------------- | :-------------: | :--------------------: |
| Tool Security              |     5.0/10      |       **9.5/10**       |
| Tool Architecture          |     6.0/10      |       **9.0/10**       |
| Tool Performance           |     4.0/10      |       **9.0/10**       |
| Tool Test Coverage         |     2.0/10      |       **9.0/10**       |
| Tool Documentation         |     6.0/10      |       **9.5/10**       |
| MCP Visibility Separation  |     1.0/10      |       **10/10**        |
| Gateway-MCP Integration    |     3.0/10      |       **9.0/10**       |
| **Overall Tool Readiness** |   **4.5/10**    |       **9.3/10**       |

---

## 5. Acceptance Criteria

```
All tool descriptions are accurate and non-misleading.
Unified ToolError type used across gateway and MCP.
Gateway has 16 tools (5 + 7 bridged + 4 new).
All P2/P3 performance issues resolved.
Two-registry architecture is documented.
Staging directories have restricted permissions.
Input size limits prevent DoS.
Sprint planning README is updated.
All 1000+ existing tests still pass.
Health check: 7/7 gates pass.
Overall tool readiness: 9.3+/10.
```

---

## 6. Definition of Done

- [ ] UX-4901: All misleading descriptions fixed
- [ ] UX-4902: Unified error model implemented
- [ ] UX-4903: 4 missing gateway tools added
- [ ] UX-4904: Remaining performance issues optimized
- [ ] UX-4905: Architecture documentation written
- [ ] UX-4906: Staging directory permissions set
- [ ] UX-4907: Pattern length and file size limits added
- [ ] UX-4908: Sprint planning README updated
- [ ] All tests pass
- [ ] Health check: 7/7 gates pass
- [ ] Tool audit scorecard: 9.3+/10

