# Sprint 45: Critical Security & Bug Fixes

> **Date:** 2026-06-21
> **Sprint:** 45
> **Theme:** Fix 3 critical security vulnerabilities and 5 confirmed bugs from tool audit
> **Duration:** 1 week
> **Dependencies:** Sprint 44 (Storage Hardening)
> **Status:** ✅ Complete — commit `d4cf51b`
> **Audit Reference:** Tool Audit Report — C-1, C-2, C-3, BUG-1 through BUG-12

---

## 1. Executive Summary

The comprehensive tool audit identified 3 critical security vulnerabilities and 12 confirmed bugs across the Gateway and MCP tool layers. This sprint addresses all P0 (critical) findings: `run_command` has no timeout enforcement, gateway `apply_patch` silently overwrites files instead of applying diffs, the `ToolMeta.public` field is dead code exposing all internal tools to LLMs, and several tools are broken or missing metadata.

---

## 2. Goals & Objectives

| #   | Goal                                             | KPI                                   | Audit Gap Addressed |
| --- | ------------------------------------------------ | ------------------------------------- | ------------------- |
| G1  | Add timeout enforcement to gateway `run_command` | Process killed after timeout_ms       | C-1, BUG-2          |
| G2  | Fix gateway `apply_patch` to parse unified diffs | Real diff parsing, not file overwrite | C-2, BUG-1          |
| G3  | Wire `ToolMeta.public` field for MCP visibility  | 9 internal tools hidden from manifest | C-3                 |
| G4  | Fix `search_conversations` orphan                | Handler exists or meta removed        | BUG-3, A-5          |
| G5  | Fix `preview_patch` traversal check              | Check runs on populated list          | BUG-4               |
| G6  | Fix `list_backups` stub                          | Returns real backup data              | BUG-9               |
| G7  | Add `list_subagents` meta entry                  | Tool visible in manifest              | BUG-12              |
| G8  | Remove gateway stubs                             | 5 dead stubs removed                  | A-3                 |

---

## 3. Tickets

### UX-4501: Add Timeout Enforcement to Gateway `run_command`

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`

**Description:**

`exec_run_command()` calls `std::process::Command.output()` which blocks indefinitely. `ExecutionPolicy.timeout_ms` (default 30s) is never consulted. `ExecutionError::Timeout` variant exists but is never constructed.

Implement timeout enforcement:

```rust
fn exec_run_command(&self, args: &Value) -> Result<ToolResult, ExecutionError> {
    let command = args.get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ExecutionError::ExecutionError("missing 'command'".into()))?;

    let parts: Vec<&str> = command.split_whitespace().collect();
    if parts.is_empty() {
        return Err(ExecutionError::ExecutionError("empty command".into()));
    }

    let mut child = std::process::Command::new(parts[0])
        .args(&parts[1..])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| ExecutionError::ExecutionError(format!("spawn failed: {e}")))?;

    let timeout = Duration::from_millis(self.policy.timeout_ms);
    match child.wait_timeout(timeout) {
        Ok(Some(status)) => {
            // Process completed within timeout
            let output = child.wait_with_output();
            // ... format output
        }
        Ok(None) => {
            // Timeout — kill the process
            let _ = child.kill();
            let _ = child.wait();
            return Err(ExecutionError::Timeout(self.policy.timeout_ms));
        }
        Err(e) => return Err(ExecutionError::ExecutionError(format!("wait failed: {e}"))),
    }
}
```

Use the `wait-timeout` crate or `tokio::process::Command` with `.timeout()`.

**Acceptance Criteria:**

- `run_command` kills the process after `timeout_ms`
- `ExecutionError::Timeout` is returned on timeout
- Existing tests still pass
- New test: command that sleeps longer than timeout returns `Timeout` error
- New test: command that completes within timeout returns normal output

---

### UX-4502: Fix Gateway `apply_patch` — Port Unified Diff Parser

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/diff_parser.rs` (new)

**Description:**

The gateway `apply_patch` calls `std::fs::write(&resolved, patch)` — it overwrites the entire file with the raw patch string. The MCP version correctly implements unified diff parsing. Port the MCP's `apply_unified_diff()` to the gateway.

Extract the diff parsing logic into a shared module:

```rust
// crates/brainiak-gateway/src/tools/diff_parser.rs
pub fn apply_unified_diff(original: &str, patch: &str) -> Result<String, DiffError> {
    // Parse @@ hunks, apply context/insertion/deletion lines
    // Return the patched file content
}
```

Then update `exec_apply_patch`:

```rust
fn exec_apply_patch(&self, args: &Value, workspace_root: &Path) -> Result<ToolResult, ExecutionError> {
    let path = args.get("path")...;
    let patch = args.get("patch")...;
    let resolved = self.resolve_workspace_path(path, workspace_root)?;

    let original = std::fs::read_to_string(&resolved)
        .map_err(|e| ExecutionError::ExecutionError(format!("read failed: {e}")))?;
    let patched = diff_parser::apply_unified_diff(&original, patch)
        .map_err(|e| ExecutionError::ExecutionError(format!("diff parse: {e}")))?;
    std::fs::write(&resolved, patched)
        .map_err(|e| ExecutionError::ExecutionError(format!("write failed: {e}")))?;

    Ok(ToolResult::success("patch applied"))
}
```

**Acceptance Criteria:**

- Gateway `apply_patch` parses unified diff format (not file overwrite)
- Shared diff parser module extracted
- Existing MCP diff tests pass against the shared parser
- New test: apply a real unified diff patch and verify content
- New test: reject malformed diff with clear error message
- New test: apply diff to non-existent file returns error

---

### UX-4503: Wire `ToolMeta.public` Field for MCP Visibility

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/registry.rs`
- `crates/brainiak-mcp/src/lib.rs`

**Description:**

`ToolMeta.public` field exists but `meta()` always sets it to `true` and `manifest()` ignores it entirely. All 9 tools marked "(internal)" are fully visible and callable by any LLM.

Changes:

1. Add `public: bool` parameter to `meta()` method:

```rust
pub fn meta(&mut self, name: &str, description: &str, input_schema: Value) {
    self.meta_internal(name, description, input_schema, true);
}

pub fn meta_internal(&mut self, name: &str, description: &str, input_schema: Value) {
    self.meta_with_visibility(name, description, input_schema, false);
}

pub fn meta_with_visibility(&mut self, name: &str, description: &str, input_schema: Value, public: bool) {
    self.meta.insert(name.to_string(), ToolMeta {
        name: name.to_string(),  // Also fix BUG-11: name was String::new()
        description: description.to_string(),
        input_schema,
        public,
    });
}
```

2. Filter `manifest()` by `public == true`:

```rust
pub fn manifest(&self) -> Value {
    let mut arr = vec![];
    for (name, meta) in &self.meta {
        if !meta.public { continue; }  // Skip internal tools
        arr.push(json!({
            "name": name,
            "description": meta.description,
            "inputSchema": meta.input_schema,
        }));
    }
    json!(arr)
}
```

3. Change all 9 internal tool `meta()` calls to `meta_internal()`:
   - `search_event_memory`, `upsert_memory_event`, `run_doctor`, `search_audit_log`
   - `run_backup`, `list_backups`, `git_status`, `search_conversations`, `configure_subagent`

4. Also fix `ToolMeta.name` field (BUG-11) — initialize with `name.to_string()` instead of `String::new()`.

**Acceptance Criteria:**

- `manifest()` returns only 22 public tools (not 32)
- 9 internal tools are NOT in the manifest
- Internal tools are still callable via JSON-RPC (dispatch works)
- `ToolMeta.name` field is correctly populated
- New test: manifest does not contain internal tool names
- New test: dispatching an internal tool still works
- Existing tests pass

---

### UX-4504: Fix `search_conversations` Orphan

**Priority:** P0
**Type:** Bug
**Files:**

- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/src/tools/conversations.rs` (new)

**Description:**

`search_conversations` has a `meta()` entry but no handler. When called, dispatch returns `UnknownTool`. Implement the handler:

```rust
// crates/brainiak-mcp/src/tools/conversations.rs
pub fn search_conversations_tool(
    request: &ToolRequest,
    db_path: &str,
) -> ToolResponse {
    let workspace_id = request.get_string("workspace_id")
        .ok_or_else(|| anyhow!("missing workspace_id"))?;
    let query = request.get_string("query")
        .ok_or_else(|| anyhow!("missing query"))?;
    let limit = request.get_u32("limit").unwrap_or(20) as usize;

    let storage = Storage::open(db_path)?;
    let results = storage.search_conversation_messages(&workspace_id, &query, limit)?;

    ToolResponse::ok(json!({
        "results": results,
        "count": results.len(),
    }))
}
```

Register the handler in `build_registry()`:

```rust
registry.register_sync(
    "search_conversations",
    |request, _index, resolved_project_id, db_path| {
        crate::tools::conversations::search_conversations_tool(&request, db_path.as_str())
    },
);
```

Add `search_conversation_messages()` to `brainiak-storage` if it doesn't exist.

**Acceptance Criteria:**

- `search_conversations` has a registered handler
- Calling it returns conversation search results (not `UnknownTool`)
- Storage method `search_conversation_messages()` exists
- New test: dispatch `search_conversations` returns `ok: true`
- New test: search with no results returns empty array

---

### UX-4505: Fix `preview_patch` Traversal Check

**Priority:** P0
**Type:** Bug
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs`

**Description:**

The path traversal check in `preview_patch_tool` iterates over `files_in_patch` which is an empty `Vec` at that point — the parsing loop that populates it runs AFTER the check. The traversal check is dead code.

Fix: Move the `files_in_patch` population loop BEFORE the traversal validation:

```rust
pub fn preview_patch_tool(request: &ToolRequest) -> ToolResponse {
    // ... extract patch ...

    // 1. Parse patch to extract file paths FIRST
    let mut files_in_patch: Vec<String> = Vec::new();
    for line in patch.lines() {
        if line.starts_with("+++ ") || line.starts_with("--- ") {
            if let Some(path) = line.strip_prefix("+++ ").or_else(|| line.strip_prefix("--- ")) {
                let path = path.strip_prefix("b/").or_else(|| path.strip_prefix("a/")).unwrap_or(path);
                if path != "/dev/null" {
                    files_in_patch.push(path.to_string());
                }
            }
        }
    }

    // 2. THEN validate paths for traversal
    for file_path in &files_in_patch {
        if file_path.contains("..") || file_path.starts_with('/') {
            return ToolResponse::error(format!("path '{}' escapes workspace boundary", file_path));
        }
    }

    // 3. Continue with staging...
}
```

**Acceptance Criteria:**

- Path traversal check runs on populated list
- Patch with `../` in file path is rejected
- Patch with valid paths works normally
- New test: patch containing `../../../etc/passwd` is rejected
- New test: patch with valid relative paths is accepted
- Existing tests pass

---

### UX-4506: Fix `list_backups` Stub

**Priority:** P1
**Type:** Bug
**Files:**

- `crates/brainiak-mcp/src/tools/backup.rs`

**Description:**

`list_backups_tool` opens a storage connection but then declares `let manifests: Vec<serde_json::Value> = vec![];` — never queries for actual backups. Always returns `count: 0`.

Implement actual backup listing:

```rust
pub fn list_backups_tool(request: &ToolRequest, db_path: &str) -> ToolResponse {
    let workspace_id = request.get_string("workspace_id")
        .unwrap_or_default();

    let storage = Storage::open(db_path)?;
    let backups = storage.list_backup_manifests(&workspace_id)?;

    let manifests: Vec<serde_json::Value> = backups.iter().map(|b| json!({
        "id": b.id,
        "created_at": b.created_at,
        "size_bytes": b.size_bytes,
        "file_count": b.file_count,
        "encrypted": b.encrypted,
    })).collect();

    ToolResponse::ok(json!({
        "backups": manifests,
        "count": manifests.len(),
    }))
}
```

Add `list_backup_manifests()` to `brainiak-storage` if it doesn't exist. Backups are stored in a `backups` table or scanned from the backup directory.

**Acceptance Criteria:**

- `list_backups` returns real backup data (not empty array)
- Backups created by `run_backup` are listed
- New test: create backup, then list_backups returns it
- New test: list_backups with no backups returns count: 0
- Existing tests pass

---

### UX-4507: Add `list_subagents` Meta Entry

**Priority:** P1
**Type:** Bug
**Files:**

- `crates/brainiak-mcp/src/lib.rs`

**Description:**

`list_subagents` has a registered handler but no `meta()` call — it's invisible in the `tools/list` manifest. LLMs cannot discover it.

Add the meta entry:

```rust
registry.meta(
    "list_subagents",
    "Lists all configured subagent profiles for the workspace, including their provider kind and capabilities.",
    serde_json::json!({
        "type": "object",
        "properties": {
            "workspace_id": {"type": "string"}
        },
        "required": ["workspace_id"]
    }),
);
```

**Acceptance Criteria:**

- `list_subagents` appears in `tools/list` manifest
- Description is clear and accurate
- Parameter schema is correct
- New test: manifest contains `list_subagents`
- Existing tests pass

---

### UX-4508: Remove Gateway Executor Stubs

**Priority:** P1
**Type:** Refactor
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/registry.rs`

**Description:**

The gateway executor has 5 stub implementations that are unreachable (not in production registry) and return hardcoded fake data:

- `get_logs` — returns hardcoded log lines
- `browser_open` — returns `"Browser opened at about:blank"`
- `browser_click` — returns `"Clicked element #submit"`
- `browser_screenshot` — returns `"Screenshot captured (base64 placeholder)"`
- `deploy` — returns `"Deploy executed (stub)"`

Also remove the `WebDebug` profile that references `browser_*` tools, and the `Troubleshooter` profile's reference to `get_logs`.

Remove:

1. All 5 stub match arms from `run_tool()`
2. `WebDebug` variant from `ToolProfile` enum
3. `get_logs` from `Troubleshooter::allowed_tools()`

If browser automation is needed in the future, it should be a separate crate with real implementation.

**Acceptance Criteria:**

- 5 stub match arms removed from `run_tool()`
- `WebDebug` profile removed
- `get_logs` removed from `Troubleshooter` profile
- `_ =>` catch-all returns clear "tool not found" error
- All tests pass
- `cargo clippy` passes with no warnings

---

## 4. Acceptance Criteria

```
run_command enforces timeout_ms and kills process on timeout.
Gateway apply_patch parses unified diffs (not file overwrite).
ToolMeta.public field filters 9 internal tools from manifest.
search_conversations has a working handler.
preview_patch traversal check runs on populated list.
list_backups returns real backup data.
list_subagents appears in tools/list manifest.
5 gateway stubs and WebDebug profile removed.
All 1000+ existing tests still pass.
Health check: 7/7 gates pass.
```

---

## 5. Definition of Done

- [ ] UX-4501: Timeout enforcement in `run_command`
- [ ] UX-4502: Unified diff parser in gateway `apply_patch`
- [ ] UX-4503: `ToolMeta.public` wired, 9 internal tools hidden
- [ ] UX-4504: `search_conversations` handler implemented
- [ ] UX-4505: `preview_patch` traversal check fixed
- [ ] UX-4506: `list_backups` returns real data
- [ ] UX-4507: `list_subagents` meta entry added
- [ ] UX-4508: Gateway stubs and WebDebug profile removed
- [ ] All tests pass
- [ ] Health check: 7/7 gates pass
