# Sprint 56: Architecture Cleanup &amp; Beta Gate

> **Date:** 2026-07-03
> **Sprint:** 56
> **Theme:** Remove deprecated code, consolidate tool registries, and pass final beta gate
> **Duration:** 1 week
> **Dependencies:** Sprint 55 (Documentation Completeness)
> **Status:** ✅ Complete — commit `676012a` (follow-up `5005a13`)
> **Audit Reference:** Pre-Beta Audit 2026-07-03 — Architecture &amp; Cleanup Findings

---

## 1. Executive Summary

The final sprint before beta removes all deprecated code (`brainiak-tools-deprecated` crate, `run_task`/`list_allowed_tasks` tools, `denied_commands` field), consolidates the two tool registries into a shared definition, introduces an L3 application service crate to fix layering violations, adds a root error boundary and routing to the dashboard, and runs a final comprehensive beta gate with all previous sprints' acceptance criteria.

---

## 2. Goals &amp; Objectives

| #   | Goal                          | KPI                           | Audit Gap Addressed |
| --- | ----------------------------- | ----------------------------- | ------------------- |
| G1  | Zero deprecated code          | All deprecated items removed  | Dead code cleanup   |
| G2  | Single tool definition source | Shared `ToolSchema` crate     | DRY violation       |
| G3  | L3 application layer          | `brainiak-app-service` crate  | Layering violation  |
| G4  | Dashboard production-ready    | Error boundary + routing      | Dashboard gaps      |
| G5  | Beta gate passed              | All acceptance criteria green | Beta readiness      |

---

## 3. Tickets

### UX-5601: Delete `brainiak-tools-deprecated` Crate

**Priority:** P0
**Type:** Refactor
**Files:**

- `crates/brainiak-tools-deprecated/` (delete entire directory)
- `Cargo.toml` (workspace root — remove from members)
- Any `Cargo.toml` that references it as a dependency

**Description:**

The `crates/brainiak-tools-deprecated/` directory is a placeholder with an empty `lib.rs` and a `Cargo.toml` that says "directory can be safely deleted." Remove it.

Steps:

1. Remove `crates/brainiak-tools-deprecated/` directory entirely
2. Remove from workspace `Cargo.toml` `members` list
3. Search for any references to `brainiak-tools-deprecated` in other crates and remove them
4. Verify `cargo check --workspace` still passes

**Acceptance Criteria:**

- `crates/brainiak-tools-deprecated/` directory deleted
- No references to `brainiak-tools-deprecated` in any `Cargo.toml` or source file
- `cargo check --workspace` passes
- All existing tests pass

---

### UX-5602: Remove `run_task` and `list_allowed_tasks` MCP Tools

**Priority:** P0
**Type:** Refactor
**Files:**

- `crates/brainiak-mcp/src/lib.rs`
- `crates/brainiak-mcp/src/tools/` (remove any task-related tool files)
- `crates/brainiak-subagents/src/lib.rs` (update prompts)
- `crates/brainiak-agents/src/lib.rs` (update references)

**Description:**

`run_task` and `list_allowed_tasks` were marked deprecated in Sprint 50 (UX-5006) but are still registered and referenced in subagent prompts. Remove them entirely.

Steps:

1. Remove `register_sync("run_task", ...)` and `meta("run_task", ...)` from `build_registry()`
2. Remove `register_sync("list_allowed_tasks", ...)` and `meta("list_allowed_tasks", ...)` from `build_registry()`
3. Remove any handler functions for these tools
4. Update subagent prompt templates in `brainiak-subagents` to reference `terminal_run` and `terminal_list` instead
5. Update `brainiak-agents` dispatch code to use terminal tools
6. Update test assertion from 27 to 25 public tools
7. Update `docs/mcp-tools.md` to remove deprecated tools

**Acceptance Criteria:**

- `run_task` and `list_allowed_tasks` no longer registered
- No references to `run_task` or `list_allowed_tasks` in source code
- Subagent prompts reference `terminal_run` / `terminal_list`
- Test count assertion updated (27 → 25 public tools)
- `docs/mcp-tools.md` updated
- All existing tests pass

---

### UX-5603: Remove Deprecated `denied_commands` from `brainiak-policy`

**Priority:** P1
**Type:** Refactor
**Files:**

- `crates/brainiak-policy/src/lib.rs`
- `crates/brainiak-policy/tests/` (update tests)

**Description:**

The `denied_commands` field in `WorkspacePolicy` is marked `#[deprecated]` and tests use `#[allow(deprecated)]`. Remove it.

Steps:

1. Remove `denied_commands` field from `WorkspacePolicy` struct
2. Remove any code that reads or writes `denied_commands`
3. Remove `#[allow(deprecated)]` from tests
4. Update any YAML config parsing that reads `denied_commands`
5. Update `docs/` if `denied_commands` is documented

**Acceptance Criteria:**

- `denied_commands` field removed from `WorkspacePolicy`
- No `#[allow(deprecated)]` in policy tests
- No references to `denied_commands` in source or config
- All existing tests pass

---

### UX-5604: Create Shared Tool Schema Crate

**Priority:** P1
**Type:** Refactor
**Files:**

- `crates/brainiak-tool-schema/` (new crate)
- `crates/brainiak-tool-schema/Cargo.toml` (new)
- `crates/brainiak-tool-schema/src/lib.rs` (new)
- `crates/brainiak-mcp/src/lib.rs` (update to use shared schema)
- `crates/brainiak-gateway/src/tools/production_registry.rs` (update to use shared schema)
- `Cargo.toml` (workspace root — add new member)

**Description:**

The MCP and Gateway have separate tool definitions with the same names but potentially divergent schemas. Create a shared crate.

```rust
// crates/brainiak-tool-schema/src/lib.rs

pub struct ToolSchema {
    pub name: &amp;'static str,
    pub description: &amp;'static str,
    pub category: ToolCategory,
    pub requires_approval: bool,
    pub destructive: bool,
    pub input_schema: serde_json::Value,
}

pub enum ToolCategory {
    Filesystem,
    Search,
    Memory,
    Terminal,
    Git,
    Audit,
    Backup,
    Health,
}

pub const TOOL_DEFINITIONS: &amp;[ToolSchema] = &amp;[
    ToolSchema {
        name: "read_file",
        description: "Read a file from the workspace",
        category: ToolCategory::Filesystem,
        requires_approval: false,
        destructive: false,
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            },
            "required": ["path"]
        }),
    },
    // ... all tool definitions
];
```

Both MCP `build_registry()` and Gateway `production_registry.rs` reference `TOOL_DEFINITIONS` for schema consistency.

**Acceptance Criteria:**

- `brainiak-tool-schema` crate created
- All shared tool schemas defined in one place
- MCP and Gateway reference the shared schemas
- No schema divergence between registries
- All existing tests pass

---

### UX-5605: Create `brainiak-app-service` L3 Crate

**Priority:** P1
**Type:** Refactor
**Files:**

- `crates/brainiak-app-service/` (new crate)
- `crates/brainiak-app-service/Cargo.toml` (new)
- `crates/brainiak-app-service/src/lib.rs` (new)
- `crates/brainiak-api/src/lib.rs` (refactor — delegate to app-service)
- `Cargo.toml` (workspace root — add new member)

**Description:**

The `brainiak-api` crate is a "god crate" depending on 14 internal crates. Introduce an L3 application service layer.

Move these operations from `brainiak-api` to `brainiak-app-service`:

1. Workspace management (create, list, delete, switch)
2. Project management
3. Indexing orchestration (start, stop, status)
4. Memory operations (episodes, facts, search)
5. Context pack generation
6. Backup/restore orchestration

```rust
// crates/brainiak-app-service/src/lib.rs

pub struct AppService {
    pool: r2d2::Pool&lt;r2d2_sqlite::SqliteConnectionManager&gt;,
}

impl AppService {
    pub fn new(pool: r2d2::Pool&lt;r2d2_sqlite::SqliteConnectionManager&gt;) -&gt; Self {
        Self { pool }
    }

    pub async fn create_workspace(&amp;self, name: &amp;str, root_path: &amp;str) -&gt; Result&lt;Workspace&gt; {
        let conn = self.pool.get()?;
        // ... business logic
    }

    pub async fn generate_context_pack(&amp;self, workspace_id: &amp;str, query: &amp;str) -&gt; Result&lt;ContextPack&gt; {
        let conn = self.pool.get()?;
        // ... orchestrate retrieval, memory, graph
    }
}
```

`brainiak-api` handlers become thin: parse request → call `AppService` → format response.

**Acceptance Criteria:**

- `brainiak-app-service` crate created
- Workspace, project, indexing, memory, context pack, backup operations moved
- `brainiak-api` depends on `brainiak-app-service` (not directly on 14 crates)
- `brainiak-api` handlers are thin (&lt; 20 lines each)
- All existing tests pass

---

### UX-5606: Add Root Error Boundary and Routing to Dashboard

**Priority:** P1
**Type:** Feature
**Files:**

- `apps/dashboard/src/App.tsx` (update)
- `apps/dashboard/src/ErrorBoundary.tsx` (new)
- `apps/dashboard/package.json` (add `react-router-dom`)

**Description:**

The dashboard lacks a root error boundary and uses a simple switch statement for navigation instead of proper routing.

1. Add `react-error-boundary` usage:

   ```tsx
   // App.tsx
   import { ErrorBoundary } from 'react-error-boundary';

   function App() {
     return (
       &lt;ErrorBoundary FallbackComponent={ErrorFallback}&gt;
         &lt;Router&gt;
           &lt;Routes&gt;
             &lt;Route path="/" element={&lt;DashboardPage /&gt;} /&gt;
             &lt;Route path="/workspaces" element={&lt;WorkspacesPage /&gt;} /&gt;
             {/* ... */}
           &lt;/Routes&gt;
         &lt;/Router&gt;
       &lt;/ErrorBoundary&gt;
     );
   }
   ```

2. Add `react-router-dom` for client-side routing:
   - Replace `NavPage` switch with `<Routes>` and `<Route>`
   - Support browser history (back/forward buttons)
   - Support deep links (`/workspaces`, `/providers`, etc.)

3. Remove unused `_setPage` variable

**Acceptance Criteria:**

- `react-router-dom` added to dependencies
- Root `ErrorBoundary` wraps the app
- All pages have routes (`/`, `/workspaces`, `/providers`, `/memory`, etc.)
- Browser back/forward works
- Deep links work (`/providers` opens providers page directly)
- `_setPage` unused variable removed
- All existing dashboard tests pass

---

### UX-5607: Fix Desktop Single-Instance Guard

**Priority:** P1
**Type:** Bug Fix
**Files:**

- `apps/desktop/src-tauri/src/main.rs`

**Description:**

The desktop single-instance guard probes TCP port 7747, which conflicts with the CLI API server. Replace with a named mutex (Windows) or local socket (Unix):

```rust
fn ensure_single_instance() -&gt; Result&lt;()&gt; {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::CreateMutexW;

        let mutex_name = "Global\\BrainiakDesktopSingleInstance";
        let mutex = unsafe { CreateMutexW(None, false, windows::core::w!(mutex_name)) };
        if mutex.is_err() {
            return Err(anyhow!("Another instance is already running"));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixListener;
        let socket_path = std::env::temp_dir().join("brainiak-desktop.lock");
        match UnixListener::bind(&amp;socket_path) {
            Ok(_) =&gt; {},
            Err(_) =&gt; return Err(anyhow!("Another instance is already running")),
        }
    }
    Ok(())
}
```

**Acceptance Criteria:**

- Named mutex used on Windows (not port probing)
- Unix socket used on Linux/macOS
- No conflict with CLI API server on port 7747
- Second instance detects first and exits gracefully
- All existing tests pass

---

### UX-5608: Final Beta Gate — Comprehensive Validation

**Priority:** P0
**Type:** Test
**Files:**

- `scripts/beta-gate.ps1` (new)

**Description:**

Create a comprehensive beta gate script that validates ALL acceptance criteria from sprints 51-56:

```powershell
# scripts/beta-gate.ps1
# Runs ALL validation gates for beta readiness

# 1. Standard health check
pwsh -File scripts/health-check.ps1
if ($LASTEXITCODE -ne 0) { exit 1 }

# 2. Security validation
# - No shell invocation in exec_run_command
# - BRAINIAK_MCP_TOKEN required
# - No block_in_place in codebase
# - No todo!() or unimplemented!()

# 3. Stub validation
# - No zero-vector embeddings
# - HNSW index functional
# - tree-sitter integrated
# - CLI profiles loading works

# 4. Performance validation
# - API handles 100 concurrent RPS
# - Index cache hit ratio &gt; 90%
# - No Mutex&lt;AppState&gt;

# 5. DevOps validation
# - Docker image builds
# - Dashboard tests pass
# - Versions aligned

# 6. Documentation validation
# - All docs exist
# - No Portuguese in public docs
# - Tool counts match

# 7. Cleanup validation
# - No deprecated code
# - No brainiak-tools-deprecated
# - App-service crate exists
```

**Acceptance Criteria:**

- `scripts/beta-gate.ps1` created
- Script runs all 7 validation categories
- Exit code 0 = beta ready
- Exit code 1 = not ready (with specific failure messages)
- All previous sprint acceptance criteria verified

---

## 4. Cleanup Scorecard

| Metric                  | Before           | Target              |
| ----------------------- | ---------------- | ------------------- |
| Deprecated crates       | 1                | 0                   |
| Deprecated tools        | 2                | 0                   |
| Deprecated fields       | 1                | 0                   |
| Tool schema sources     | 2 (divergent)    | 1 (shared)          |
| API direct dependencies | 14               | 3 (via app-service) |
| Dashboard routing       | Switch statement | react-router-dom    |
| Error boundary          | None             | Root level          |
| Single-instance guard   | Port probe       | Named mutex         |

---

## 5. Acceptance Criteria

- [ ] UX-5601: brainiak-tools-deprecated deleted
- [ ] UX-5602: run_task/list_allowed_tasks removed
- [ ] UX-5603: denied_commands removed
- [ ] UX-5604: Shared tool schema crate created
- [ ] UX-5605: brainiak-app-service L3 crate created
- [ ] UX-5606: Dashboard error boundary + routing
- [ ] UX-5607: Desktop single-instance guard fixed
- [ ] UX-5608: Beta gate script passes
- [ ] All existing tests pass
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] `pwsh -File scripts/health-check.ps1` exits 0
- [ ] `pwsh -File scripts/beta-gate.ps1` exits 0

---

## 6. Definition of Done

- [ ] UX-5601: Delete deprecated crate
- [ ] UX-5602: Remove deprecated tools
- [ ] UX-5603: Remove deprecated field
- [ ] UX-5604: Shared tool schema
- [ ] UX-5605: L3 app-service crate
- [ ] UX-5606: Dashboard error boundary + routing
- [ ] UX-5607: Desktop single-instance fix
- [ ] UX-5608: Beta gate passes
