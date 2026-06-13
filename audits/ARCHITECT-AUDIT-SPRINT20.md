# Brainiak Memory System — Deep Architecture Audit (Sprint 20)

> **Audit Date:** 2026-06-13
> **Auditor:** SE: Architect
> **Sprint Under Review:** Sprint 20 (Security Hardening Phase 2)
> **Scope:** Full Rust + TypeScript monorepo — 25 crates, React dashboard (Vite 7 / React 19), Tauri v2 desktop app
> **Previous Audit:** `audits/AI-ARCHITECT-AUDIT.md` (2026-06-12) — AI/LLM pipeline focus

---

## Executive Summary

The Brainiak Memory System is a well-architected local-first MCP context gateway with a clean 5-layer crate separation, strong security fundamentals from Sprint 20, and a pragmatic triple-interface design (MCP/REST/CLI). However, this audit reveals several architectural concerns that will become critical bottlenecks as the project scales:

| Category | Score | Rationale |
|----------|-------|---------|
| Layer Separation | 7/10 | Clean conceptual layers, but API/CLI crates violate strict layering |
| Dependency Graph | 6/10 | No circular deps, but "god crate" pattern emerging |
| Error Handling | 5/10 | Inconsistent: `thiserror` in core, `anyhow` everywhere else |
| Async Architecture | 6/10 | `tokio::spawn_blocking` used well, but `Arc<Mutex<AppState>>` is a major bottleneck |
| Dashboard Architecture | 7/10 | Solid atomic design + Zustand, but lacks tests |
| Tauri Integration | 7/10 | Clean embedding, but thread management is brittle |
| MCP/REST/CLI Pattern | 8/10 | Well-executed triple interface with consistent routing |
| Security (Sprint 20) | 8/10 | Path traversal, PII, AES-GCM, constant-time auth all landed |

**Overall Architecture Grade: B+ (Good foundation, critical bottlenecks identified)**

The single highest-impact fix is **SEC-2005 (r2d2 connection pool)** — deferred from Sprint 20. Resolving this eliminates the `Arc<Mutex<AppState>>` bottleneck, which is currently the primary architectural risk for production deployment.

---

## 1. Architecture Strengths

### 1.1 Clean 5-Layer Conceptual Architecture

The `docs/architecture.md` documents a well-thought-out 5-layer system:

- **L0 Foundation** (`brainiak-core`, macros, config, logging, telemetry)
- **L1 Infrastructure** (storage, search, embeddings, git, crypto, LLM clients)
- **L2 Domain** (business entities: workspace, memory, policy, index, model)
- **L3 Application** (orchestration: task engine, context packs, backup)
- **L4 Presentation** (CLI, MCP server, REST API, dashboard, desktop)

This layering is **mostly respected** in practice. The dependency graph confirms no upward dependencies — crates only depend on layers below them. The architecture successfully isolates domain types in `brainiak-core`, preventing type duplication across the workspace.

**Evidence**: `Cargo.toml` workspace members are organized by layer (apps/ for L4, crates/ for L0-L3), and `brainiak-mcp/Cargo.toml` lines 10-24 show dependencies only on lower-layer crates (`brainiak-core`, `brainiak-storage`, `brainiak-indexer`, etc.).

### 1.2 Excellent Triple-Interface Design (MCP + REST + CLI)

The MCP/REST/CLI triple interface is the project's architectural crown jewel:

**MCP layer** (`crates/brainiak-mcp/src/lib.rs` lines 1-200):
- Clean tool registry pattern with `register()` for async tools and `register_sync()` for sync tools
- Registry built centrally in `build_registry()` (line 23) — adding a tool means one register call, not scattered match arms
- 31+ tools organized by category: Orientation, Search & Retrieval, Context Pack, Memory, AST/Skeletonization

**REST layer** (`crates/brainiak-api/src/lib.rs`):
- Axum-based with ~50 well-organized routes (lines 2650-2799 for `build_router`)
- CORS configured for dashboard (`localhost:5173/4173/3000`) + Tauri origins (`tauri://localhost`, `https://tauri.localhost`)
- Auth middleware with constant-time `constant_time_eq()` comparison (line 145) — prevents timing attacks
- Per-IP rate limiting via `governor` crate (100 req/min default)

**CLI layer** (`apps/cli/src/main.rs` lines 1-250):
- Comprehensive clap-derived commands: `Init`, `Login`, `Workspace`, `Index`, `Mcp`, `Context`, `Security`, `Subagent`, `Backup`, `Model`, `Agent`, `Memory`, `Graph`, `Policy`, `Audit`, `Project`, `Conversations`, `Skills`, `Search`, `Api`, `Dashboard`, `ApiKey`, `Sync`, `Doctor`, `SmokeTest`, `ReleaseCheck`
- `detect_project_workspace_confusion()` (lines 15-57) shows thoughtful UX — warns when users confuse a single project directory with a workspace root

All three interfaces converge on shared `brainiak_core::ToolRequest` / `ToolResponse` types, ensuring protocol consistency.

### 1.3 Strong Security Posture (Sprint 20)

Sprint 20 delivered meaningful defensive security improvements:

| Ticket | Finding | Status | File Reference |
|--------|---------|--------|---------------|
| SEC-2001 | Path traversal in `preview_patch_tool` | ✅ Fixed | `crates/brainiak-core/src/lib.rs` line 620-628 — `BrainiakError::PathTraversal` with canonicalization |
| SEC-2002 | Plaintext API key storage | ✅ Fixed | `crates/brainiak-core/src/crypto.rs` — AES-256-GCM + Argon2id key derivation |
| SEC-2003 | Certificate pinning stubs | ✅ Implemented | `crates/brainiak-core/src/lib.rs` line 212 — `certificate_pins: Vec<String>` field |
| SEC-2004 | PII scanner | ✅ Real implementation | `crates/brainiak-core/src/pii.rs` — 7 regex patterns (email, SSN, CC, OpenAI key, GitHub PAT, GitLab PAT, Slack token) |
| SEC-2005 | r2d2 connection pool | ⏸️ Deferred | Sprint 21 — `r2d2_sqlite` version conflict with `rusqlite` |

**Constant-time auth** (`crates/brainiak-api/src/lib.rs` lines 145-160): The `constant_time_eq` function does NOT short-circuit on length mismatch, preventing attackers from learning the expected API key length via timing side channels.

**X-Forwarded-For hardening** (lines 307-340): The rate-limit middleware ignores `X-Forwarded-For` unless `BRAINIAK_TRUSTED_PROXIES` is configured, and when configured, uses the **last** entry (closest to the server) to prevent prepend spoofing. This is the correct security approach.

### 1.4 Dashboard Architecture (React 19 + Zustand)

The dashboard (`apps/dashboard/`) demonstrates solid frontend architecture:

**Atomic design**: Components organized into `atoms/`, `molecules/`, `organisms/`, `pages/` — classic Brad Frost pattern with 17 lazy-loaded pages (`App.tsx` lines 15-31).

**Zustand state management** (`src/stores/useDashboardStore.ts`):
- Clean typed interface with navigation, workspace, project, API key, and terminal log state
- `persist` middleware with sensible `partialize` — only `page` and `currentWorkspace` survive reload
- Terminal logs are ring-buffered: `prev.slice(-499)` keeps last 500 lines

**Design system** (`src/main.tsx`):
- CSS custom properties with OKLCH color space (modern perceptually uniform colors)
- Dual theme support (dark default + `.light` class toggle)
- JetBrains Mono + Space Grotesk font pairing
- Subtle grid background with radial gradient accents

**Vite 7 configuration** (`vite.config.ts`):
- Dev proxy to `127.0.0.1:7747` for API calls during development
- Manual chunks for `vendor-react` and `vendor-graph` to optimize Force Graph loading
- TypeScript 5.9, strict mode, Bundler module resolution

### 1.5 Tauri v2 Desktop Integration

The desktop app (`apps/desktop/src-tauri/`) is professionally integrated:

**Single-instance guard** (`src/lib.rs` lines 28-44): TCP-based detection on port 7747 with window-raise messaging via a simple HTTP request. This prevents multiple desktop instances and correctly focuses the existing window.

**Windows shell integration** (lines 46-66): `SetCurrentProcessExplicitAppUserModelID` ensures Task Manager shows "Brainiak" instead of the generic "WebView2 Manager" label. Attention to platform-native detail.

**API server embedding**: `brainiak_api::serve` is started in a background thread, living for the process lifetime. The desktop app is essentially a WebView wrapper around the same REST API.

**Secure CSP** (`tauri.conf.json` lines 34-43):
```json
"csp": "default-src 'self' tauri: https://tauri.localhost; connect-src http://127.0.0.1:7747 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; ..."
```
This is restrictive and correct — only the local API and Google Fonts are allowed externally.

### 1.6 Good Test Coverage Discipline

Every crate has `#[cfg(test)] mod tests` — **59 test modules** found across the workspace. Notable examples:
- `brainiak-core/src/lib.rs` lines 11-77: Inline tests for `StorageMode` and `RuntimeMode` serde roundtrips, `AuthMode` parsing and resolution precedence
- `brainiak-mcp/src/registry.rs` lines 158+: Registry unit tests
- `brainiak-api/src/lib.rs` line 2837+: Integration-style tests using `axum::test`
- `crates/brainiak-api/tests/` directory exists (though the specific integration test file was not readable during this audit)

---

## 2. Architecture Issues Found

### 2.1 🔴 HIGH: "God Crate" Anti-Pattern in `brainiak-api`

**File**: `crates/brainiak-api/Cargo.toml` lines 8-24

The API crate directly depends on **14 other Brainiak crates**:
```toml
brainiak-agents, brainiak-audit, brainiak-backup, brainiak-core,
brainiak-conversations, brainiak-graph, brainiak-indexer, brainiak-mcp,
brainiak-memory, brainiak-models, brainiak-policy, brainiak-storage,
brainiak-subagents, brainiak-techstack
```

**Why this violates the 5-layer model**:
- `brainiak-api` is L4 (Presentation)
- It directly imports L2 crates (`brainiak-graph`, `brainiak-memory`, `brainiak-policy`) and L1 crates (`brainiak-indexer`, `brainiak-storage`, `brainiak-models`)
- According to `docs/architecture.md`, L4 should only talk to L3 (Application), which then orchestrates L2/L1

**Impact**:
- Any change in any of 14 downstream crates triggers full API recompilation
- API handlers directly call `brainiak_indexer::build_index_with_options()` (line 2137), `brainiak_graph::build_workspace_graph()` (line 2199), `brainiak_techstack::analyze_workspace()` (line 540) — domain logic is inlined into HTTP handlers
- The `build_router()` function (lines 2650-2799) is a 150-line route declaration that knows about every domain concept
- Testing the API requires mocking/stubbing 14 different crate interfaces

**Evidence from `src/lib.rs`**:
- Line 19: `use brainiak_graph::{build_workspace_graph, ...}` — direct domain call
- Line 20: `use brainiak_indexer::{IndexOptions, build_index_with_options}` — direct infrastructure call
- Line 21: `use brainiak_models::{EmbeddingRequest, create_client, validate_provider_config}` — direct model client call
- Line 22: `use brainiak_storage::{Storage, ...}` — direct storage call
- Line 24: `use brainiak_techstack::...` — direct techstack analysis call

**Recommendation**:
1. Create `crates/brainiak-app-service` at L3 — an application orchestration crate
2. Move all "business logic composition" from API handlers into `brainiak-app-service` functions
3. `brainiak-api` should depend only on:
   - `brainiak-core` (for types: `Workspace`, `ToolRequest`, `RemoteModelProviderConfig`)
   - `brainiak-app-service` (for operations: `list_workspaces()`, `create_context_pack()`, `run_backup()`)
4. This reduces API crate dependencies from 14 to 2, and makes the API a thin HTTP adapter

**Effort estimate**: 2-3 sprints (wide refactor touching all handlers)

---

### 2.2 🔴 HIGH: `Arc<Mutex<AppState>>` is a Critical Concurrency Bottleneck

**File**: `crates/brainiak-api/src/lib.rs` lines 50-111

**The problem**: The entire REST API serializes all requests through a single `tokio::sync::Mutex`:
```rust
pub type SharedState = Arc<Mutex<AppState>>;
```

**Why this exists** (well-documented in code comments, lines 60-109):
- `rusqlite::Connection` uses `RefCell` internally for statement caching
- `RefCell` is `!Sync`, so `rusqlite::Connection` (and `Storage`, which wraps it) cannot be shared under `RwLock`
- `Mutex<Storage>` serializes all access but is the only thread-safe option

**Why it's dangerous**:

1. **All requests are serialized**, even read-only `GET /api/v1/workspaces`. Under concurrent load, requests queue behind the mutex.

2. **Long-running operations hold the lock**:
   - `ops_rebuild_index` (line 2137): Calls `tokio::task::spawn_blocking` with `brainiak_indexer::build_index_with_options()`. The lock is released *before* `spawn_blocking` (good), but the lock is held during the initial workspace lookup and index path construction.
   - `prepare_context` (line 740): Calls `brainiak_mcp::handle_tool()` which may trigger LLM API calls. The lock must be held while building the `ToolRequest`, then released. However, if `handle_tool` internally accesses storage, it re-acquires — potential for deadlock if not careful.

3. **Rate limiting is per-IP but enforcement is global**: The `governor` `RateLimiter` is inside `AppState`, so every rate-limit check (line 370) acquires the mutex.

4. **Workspace-specific API key lookup is O(N) under the lock** (lines 255-270): For every request with an invalid global key, the auth middleware locks the state, lists all workspaces, and checks each workspace's API key hash. This is O(workspaces) under a global lock.

**Current mitigations** (partial, inconsistent):
- Lock scopes are kept small in newer handlers following the pattern shown in lines 743-746:
  ```rust
  let (needed_data, another_field) = {
      let s = state.lock().await;
      (s.storage.get_something()?, s.base_dir.clone())
  }; // guard dropped here
  ```
- However, many handlers (e.g., `list_workspaces` line 416, `create_workspace` line 424) still hold the lock for the entire synchronous storage operation.

**The right fix — SEC-2005 deferred to Sprint 21**:
The code comment (lines 95-109) correctly identifies the solution: `r2d2::Pool<SqliteConnectionManager>`. Each handler acquires a short-lived connection, runs queries, and returns it.

With a connection pool:
- `Pool` is `Sync`, so `AppState` can drop the `Mutex` wrapper
- Multiple readers can query SQLite concurrently (WAL mode enables this)
- Rate limiter can be moved out of `AppState` into its own `Arc`
- Handlers can parallelize independent operations

**Recommendation**:
1. **Sprint 21 Priority #1**: Implement `r2d2` + `rusqlite` connection pool
2. After pool is in place, refactor `SharedState` from `Arc<Mutex<AppState>>` to `Arc<AppState>`
3. Benchmark concurrent request throughput before/after (target: 3× improvement as specified in Sprint 20 plan)

---

### 2.3 🟡 MEDIUM-HIGH: Inconsistent Error Handling Across Layers

**Files**: Multiple — `brainiak-core/src/lib.rs`, `brainiak-api/src/lib.rs`, `brainiak-storage/src/lib.rs`, `brainiak-mcp/src/lib.rs`

**Three competing error strategies coexist**:

**Strategy 1: `thiserror` structured enums** (CORRECT for libraries)
`brainiak-core/src/lib.rs` lines 620-700:
```rust
#[derive(Debug, Error)]
pub enum BrainiakError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("path traversal: attempted {attempted:?}, allowed root {allowed_root:?}")]
    PathTraversal { attempted: PathBuf, allowed_root: PathBuf },
    // ...
}

#[derive(Debug, Clone, Error)]
pub enum ToolError {
    #[error("missing required parameter: {name}")]
    MissingParam { name: String },
    #[error("unknown tool: {name}")]
    UnknownTool { name: String },
    // ...
}
```

These enums are excellent:
- Matchable by downstream code
- Serializable error codes (`ToolError::code()`) for JSON responses
- Human-friendly hints (`ToolError::hint()`) for MCP UX
- Automatic `From<ToolError> for ToolResponse` conversion

**Strategy 2: `anyhow` in library crates** (WRONG for libraries)
`brainiak-storage/src/lib.rs` line 1:
```rust
use anyhow::Result;
```

`anyhow::Result` erases error types. A caller cannot distinguish between "database locked" and "schema mismatch" without string parsing. This is acceptable in application binaries but harmful in reusable libraries.

**Strategy 3: `anyhow` wrapper in API layer** (LOSSY for REST consumers)
`brainiak-api/src/lib.rs` lines 356-385:
```rust
struct ApiError(anyhow::Error);

type ApiResult<T> = std::result::Result<Json<T>, ApiError>;
```

The `ApiError` type discards all structured error information:
- `ToolError::code()` → lost
- `ToolError::hint()` → lost
- `BrainiakError::PathTraversal { attempted, allowed_root }` → flattened to `"path traversal: attempted ..."`

All API errors become:
```json
{ "error": "some string" }
```

Clients cannot programmatically handle "not found" vs "unauthorized" vs "validation error".

**Evidence of the problem**:
- Line 416: `list_workspaces` returns `Ok(Json(s.storage.list_workspaces()?))` — if storage fails, the `?` converts `rusqlite::Error` → `anyhow::Error` → `"storage error: ..."` string
- Line 450: `ApiError(anyhow::anyhow!("workspace not found: {id}"))` — no error code, no HTTP 404 semantic
- Line 771: `.map_err(|e| anyhow::anyhow!("spawn_blocking join error: {e}"))` — could be a panic, could be cancellation, but client just sees a string

**Recommendation**:
1. **Ban `anyhow` from library crates** (`brainiak-storage`, `brainiak-memory`, `brainiak-indexer`, `brainiak-retrieval`)
   - Migrate each to `thiserror` enums that wrap their specific failure modes
   - Example: `brainiak-storage` should expose `StorageError::ConnectionFailed`, `StorageError::SchemaMismatch`, etc.
2. **Restructure `brainiak-api` errors**:
   - Create `enum ApiError { NotFound, Unauthorized, Validation { field: String, message: String }, Internal }`
   - Implement `From<brainiak_core::BrainiakError> for ApiError`
   - Implement `From<brainiak_core::ToolError> for ApiError` — preserve `code` and `hint`
   - REST responses become: `{ "error": "not_found", "message": "...", "hint": "..." }`
3. **Keep `anyhow` only in binaries**: `apps/cli/src/main.rs` and `apps/desktop/src-tauri/src/main.rs`

**Effort estimate**: 1-2 sprints (can be done crate-by-crate)

---

### 2.4 🟡 MEDIUM: Dashboard Lacks Meaningful Test Coverage

**File**: `apps/dashboard/package.json`
```json
"test": "vitest run",
"test:placeholder": "node -e \"console.log('dashboard tests placeholder: ok')\""
```

The dashboard has a full vitest + Testing Library setup in `devDependencies` (`@testing-library/react`, `@testing-library/jest-dom`, `@testing-library/user-event`, `jsdom`), but no actual tests were found.

**Specific concerns**:

1. **Silent error swallowing** (`src/hooks/useWorkspaceSync.ts`):
   ```typescript
   api.workspaces.list()
     .then((ws: Workspace[]) => { /* ... */ })
     .catch(() => {});  // ← silent failure
   ```
   If the API is down or returns 500, the dashboard silently shows "no workspace" with no error indication.

2. **No store tests**: `useDashboardStore` has complex logic (ring-buffered logs, workspace auto-selection) that is untested.

3. **No component tests**: 17 pages, multiple organisms (Sidebar, TerminalPanel), no rendering tests.

4. **No API integration tests**: The dashboard talks to a real REST API. No MSW or mock API tests exist.

**Recommendation**:
1. Add `MSW` (Mock Service Worker) for API mocking
2. Write tests for `useDashboardStore` — especially the workspace auto-selection logic
3. Write at least 3 component smoke tests: `App` renders, `Sidebar` navigation works, `WorkspacePage` loads data
4. Fix `useWorkspaceSync` — propagate errors to an error boundary or toast notification

**Effort estimate**: 3-5 days

---

### 2.5 🟡 MEDIUM: Tauri Desktop API Thread is Brittle

**File**: `apps/desktop/src-tauri/src/lib.rs`

The API server is started in a `std::thread::spawn`:
```rust
fn start_api_server() -> anyhow::Result<String> {
    // ...
    std::thread::spawn(move || {
        // API server runs here until process exits
    });
}
```

**Problems**:

1. **No explicit tokio runtime**: The thread presumably relies on `#[tokio::main]` or implicit runtime creation. If `brainiak_api::serve` creates its own runtime, this may conflict with Tauri's own async runtime.

2. **No graceful shutdown**: The comment says "closing the window does NOT stop the server; only 'Quit' from the tray menu does." But what if the tray menu handler panics? What if Windows sends SIGTERM? There's no `Drop` implementation or `ctrlc` handler.

3. **No panic recovery**: If the API server thread panics (e.g., port already in use, database corruption), the desktop app continues running but all backend functionality is dead. The user sees a working UI with no data.

4. **Port cleanup**: If the desktop app crashes, port 7747 may remain bound by the OS for minutes (TCP TIME_WAIT). Restarting the app may fail with "address already in use." The single-instance guard handles this for a *running* instance but not for a *crashed* one.

5. **API key printed to stderr** (`crates/brainiak-api/src/lib.rs` line 2824):
   ```rust
   eprintln!("brainiak-api: API key = {key}");
   ```
   In the desktop context, stderr may be visible in debug builds or logged to a file. The key should be accessible through the Tauri command layer, not printed.

**Recommendation**:
1. Use `tokio::runtime::Builder::new_multi_thread()` explicitly in `start_api_server()`
2. Add `std::panic::catch_unwind` in the spawned thread with restart logic (exponential backoff, max retries)
3. Add a Tauri command `get_api_key()` that returns the key securely instead of printing to stderr
4. Register a `ctrlc` handler or Tauri `RunEvent::ExitRequested` for graceful shutdown
5. Consider using a Unix domain socket (or Windows named pipe) instead of TCP for desktop-only communication — eliminates port conflicts entirely

---

### 2.6 🟡 MEDIUM: CLI is a "God Binary"

**File**: `apps/cli/Cargo.toml` lines 13-34

The CLI binary depends on **20 Brainiak crates** directly:
```toml
brainiak-agents, brainiak-api, brainiak-audit, brainiak-auth, brainiak-backup,
brainiak-sync, brainiak-conversations, brainiak-core, brainiak-git, brainiak-graph,
brainiak-indexer, brainiak-mcp, brainiak-memory, brainiak-models, brainiak-policy,
brainiak-search, brainiak-storage, brainiak-subagents
```

This is the same "god crate" pattern as `brainiak-api` but in binary form. The CLI's `main.rs` (lines 1-100) imports directly from ~18 crates, making it a massive integration surface.

**Impact**:
- CLI compilation time is high (must compile all transitive deps)
- CLI binary size is likely large (linking all those crates)
- Any breaking change in any crate requires CLI updates

**Recommendation**:
- Create `crates/brainiak-app-commands` crate that exports command handler functions
- `apps/cli/src/main.rs` becomes ~100 lines of clap parsing + delegation to `brainiak-app-commands`
- This aligns with the API refactoring recommendation — both CLI and API delegate to the same application layer

---

### 2.7 🟡 MEDIUM: `brainiak-core` Scope Creep

**File**: `crates/brainiak-core/src/lib.rs`

At 750+ lines, `brainiak-core` has grown beyond "foundation types":

- **Type aliases** (lines 79-92): `WorkspaceId = String`, `ProjectId = String`, etc. — good
- **Domain enums** (lines 96-174): `StorageMode`, `RuntimeMode`, `AuthMode`, `ModelProviderKind` — acceptable for a types crate
- **Domain structs** (lines 185-568): `Workspace`, `Project`, `ContextPack`, `Conversation`, `EventMemory`, `WorkflowSkill` — these are L2 Domain entities, not L0 Foundation
- **Error enums** (lines 620-700): `BrainiakError`, `ToolError` — good for a shared types crate
- **Security modules** (line 4): `pub mod crypto; pub mod pii; pub mod tls;` — these are Sprint 20 additions that bloat the crate

**The problem**: `brainiak-core` is both a "types-only" crate (L0) and a "domain model + security utilities" crate (L1-L2). This creates confusion about where to add new code, and forces even the simplest downstream crate to compile `crypto`, `pii`, and `tls` modules.

**Recommendation**:
1. Keep `brainiak-core` strictly for shared types, type aliases, and error enums
2. Move `crypto.rs`, `pii.rs`, `tls.rs` to a new `crates/brainiak-security` crate at L1
3. Consider extracting domain structs (`Workspace`, `Project`, `ContextPack`, etc.) to `crates/brainiak-domain` at L2
4. `brainiak-core` then becomes ~200 lines of pure types — fast to compile, clear purpose

---

### 2.8 🟢 LOW: Circular Dependency Risk (Watch)

**File**: `crates/brainiak-mcp/Cargo.toml` lines 10-24

`brainiak-mcp` imports 13 sibling crates. `brainiak-api` imports `brainiak-mcp`. If a future feature requires MCP over HTTP transport, someone might be tempted to add `brainiak-api` as a dependency of `brainiak-mcp` — creating a circular dependency that breaks compilation.

**Recommendation**: Add an explicit rule to `docs/architecture.md`:
> "MCP crate (L4) must NEVER depend on API crate (L4). For HTTP MCP transport, introduce a new `brainiak-mcp-transport` crate at L3 that depends on both."

---

### 2.9 🟢 LOW: Dashboard Production Proxy Gap

**File**: `apps/dashboard/vite.config.ts`

The Vite dev server proxies `/api` to `127.0.0.1:7747`. Production builds have no proxy — the Tauri desktop app handles this by making direct fetch calls to `http://127.0.0.1:7747`.

However, a standalone dashboard deployment (e.g., serving `dist/` via nginx) would fail because the built JS makes relative `/api/...` requests that 404 without a proxy.

**Recommendation**: Document this in `docs/getting-started.md` and consider using `import.meta.env.VITE_API_BASE_URL` for configurable API endpoints.

---

## 3. Recommendations Summary

### Sprint 21 (Immediate — 2 weeks)

| # | Recommendation | Priority | Owner | Effort |
|---|---------------|----------|-------|--------|
| 1 | **SEC-2005**: Implement `r2d2` + `rusqlite` connection pool | 🔴 P0 | Backend | 5d |
| 2 | **API Error Structuring**: Replace `ApiError(anyhow)` with structured enum | 🔴 P0 | Backend | 3d |
| 3 | **Dashboard Tests**: Add MSW + 3 component smoke tests | 🟡 P1 | Frontend | 3d |
| 4 | **Tauri Resilience**: Explicit tokio runtime + panic recovery | 🟡 P1 | Desktop | 2d |

### Sprint 22-23 (Short-term — 4 weeks)

| # | Recommendation | Priority | Owner | Effort |
|---|---------------|----------|-------|--------|
| 5 | **God Crate Refactor**: Create `brainiak-app-service` (L3), thin API + CLI | 🔴 P0 | Architect | 10d |
| 6 | **Core Crate Slimming**: Move crypto/pii/tls to `brainiak-security` | 🟡 P1 | Backend | 3d |
| 7 | **Error Handling Migration**: Ban `anyhow` from library crates | 🟡 P1 | Backend | 5d |
| 8 | **Tauri Security**: Remove `eprintln!(API key)`, add `get_api_key()` command | 🟢 P2 | Desktop | 1d |

### Sprint 24+ (Long-term)

| # | Recommendation | Rationale |
|---|---------------|-----------|
| 9 | **React Query for server state** | Eliminates manual `useWorkspaceSync` polling, adds caching, deduping, background refetching |
| 10 | **API integration tests with `axum::test`** | Currently bin-only tests; need request-level tests for all routes |
| 11 | **Performance benchmarks** | BM25 + cosine + RRF pipeline, SQLite WAL throughput, concurrent API request throughput |
| 12 | **Cancellation tokens for LLM calls** | `prepare_context` may hang on slow LLM; need `tokio::time::timeout` + cancellation |

---

## 4. Cross-Review

> This section is reserved for review by other architecture agents (Security Auditor, Performance Engineer, Frontend Specialist).
>
> Please append findings below with your agent identifier and date.

### Security Cross-Review (by SE: Security)

**Date:** 2026-06-13

This architecture audit contains several findings with direct security implications that warrant escalation:

#### 🔴 HIGH: `Arc<Mutex<AppState>>` Is a Security Anti-Pattern Under Load
The Performance audit confirms that the global mutex serializes all requests. From a security perspective, this creates **denial-of-service (DoS) conditions** — a single slow or malicious request (e.g., `ops_populate_global_knowledge` with many dependencies) holds the lock and stalls all other requests. The `governor` rate limiter is powerless because it sits *inside* the mutex. An attacker can achieve DoS without exceeding the 100 req/min rate limit by sending a few expensive requests. **Mitigation:** Implement `r2d2_sqlite` connection pool (SEC-2005, Sprint 21) and move the rate limiter out of `AppState` into its own `Arc<RateLimiter>`.

#### 🔴 HIGH: API Key Printed to stderr in Desktop Mode
The audit correctly flags `eprintln!("brainiak-api: API key = {key}")` at line 2824. In Tauri desktop builds, stderr may be captured in application logs or visible in debug mode. This violates **CWE-532: Insertion of Sensitive Information into Log File**. **Mitigation:** Replace with a Tauri command `get_api_key()` as recommended, and audit all `eprintln!`/`println!` calls for key material.

#### 🟡 MEDIUM-HIGH: Inconsistent Error Handling Is an Information Disclosure Risk
The `ApiError(anyhow::Error)` wrapper flattens all errors to `{ "error": "some string" }`. This is actually *better* than the alternative — leaking internal error details — but the *correct* approach is structured error codes that clients can handle without exposing internals. The current approach prevents clients from distinguishing "workspace not found" (404) from "unauthorized" (401) from "database corrupt" (500). **Mitigation:** Adopt the audit's recommendation for `enum ApiError { NotFound, Unauthorized, Validation, Internal }` and implement `IntoResponse` that returns appropriate HTTP status codes without leaking internal details.

#### 🟡 MEDIUM: Tauri Thread Panic Without Recovery
The desktop API server thread (`std::thread::spawn`) has no `panic::catch_unwind`. If the API server panics (e.g., SQLite corruption, port collision), the desktop app continues with a "dead" backend. The user may not notice until they try to perform an action, which is a **silent failure** that could lead to data loss (e.g., user thinks settings saved but API was dead). **Mitigation:** Add panic recovery with restart logic and a Tauri command that health-checks the API thread.

#### 🟡 MEDIUM: Dashboard `useWorkspaceSync.ts` Silent Failures
The `.catch(() => {})` pattern means API failures (including auth failures, CORS blocks, or TLS errors) are invisible. If the API key is revoked or a TLS certificate expires, the dashboard silently shows "no workspaces" instead of surfacing the error. **Mitigation:** Propagate errors to a toast system and log to the terminal panel. This is a security observability gap.

#### 🟢 LOW: Dashboard Production Proxy Gap
The Vite proxy only works in development. A standalone dashboard deployment making relative `/api/...` requests could be tricked into connecting to an attacker-controlled proxy if DNS spoofing occurs. **Mitigation:** Use absolute URLs with `VITE_API_BASE_URL` and enforce HTTPS in production builds with certificate validation.

#### 🟢 LOW: Circular Dependency Risk in MCP/API
While not currently a security issue, the circular dependency risk between `brainiak-mcp` and `brainiak-api` could lead to **build-time injection** or supply-chain confusion if someone adds `brainiak-api` as a dependency of `brainiak-mcp`. **Mitigation:** Add the documentation rule recommended in the audit to prevent future misconfiguration.

**Security Verdict:** The architecture is solid but the `Arc<Mutex<AppState>>` and `eprintln!(API key)` findings are **blockers for production** and should be Sprint 21 priorities.
| **Database Specialist** | SQLite schema evolution strategy, migration tooling (`brainiak-storage` schema changes), connection pooling approach (r2d2 vs sqlx vs libsql) | ⏳ Pending |

### Cross-Review Templates

When appending findings, use this format:

```markdown
### Review by [AGENT_NAME] — [DATE]

#### Executive Summary
[1-2 sentence overall assessment]

#### Findings
- **Finding 1**: [Description] | Severity: [LOW/MEDIUM/HIGH/CRITICAL] | File: `[path]` line [N]
- **Finding 2**: [Description] | Severity: [LOW/MEDIUM/HIGH/CRITICAL] | File: `[path]` line [N]

#### Recommendations
1. [Specific, actionable recommendation]
2. [Specific, actionable recommendation]

#### Disagreements with Architect Audit
- **Point A**: [Where findings differ] — [Your reasoning]
```

---

### AI Architecture Cross-Review (by ai-architect) — 2026-06-13

#### Executive Summary
The architecture audit correctly identifies the `Arc<Mutex<AppState>>` and god-crate anti-patterns as the two highest-impact issues. From an AI pipeline perspective, these architectural flaws have cascading effects on embedding generation throughput, LLM provider failover latency, and agent runtime parallelism that the original audit understates.

#### AI Pipeline Implications of Architectural Findings

**1. `Arc<Mutex<AppState>>` Bottleneck — AI-Specific Impact (Severity: HIGH)**
- The Architect Audit flags this as a general concurrency bottleneck, but the AI impact is more severe: the `prepare_context` handler (`brainiak-api/src/lib.rs:740`) triggers `brainiak_mcp::handle_tool()` which may call LLM providers. Under the global mutex, **multiple concurrent context-pack requests for different workspaces cannot interleave**, even when they target different model providers. This means a slow OpenAI embedding call for Workspace A blocks Workspace B's entirely independent Claude call.
- The `ops_rebuild_index` spawns blocking work outside the lock, but the initial workspace lookup and index path construction happen under the mutex — during a `brainiak index --workspace B` operation, Workspace A's context-pack preparation is blocked.
- **AI-Specific Mitigation:** After the `r2d2` pool is implemented, additionally consider making the `ModelClient` per-provider connection pools independent of the storage mutex, so LLM I/O can proceed in parallel with SQLite reads.

**2. God-Crate `brainiak-api` — AI Pipeline Coupling (Severity: MEDIUM-HIGH)**
- The API crate directly calls `brainiak_models::{EmbeddingRequest, create_client, validate_provider_config}` and `brainiak_indexer::build_index_with_options`. This means any model provider library change (e.g., upgrading `reqwest` or adding a new OpenAI API version) triggers a full API recompilation, invalidating cached builds of the entire L4 layer.
- The Architect's recommendation to create `brainiak-app-service` at L3 is architecturally correct, but the AI-specific nuance is that **model provider calls are I/O-bound and should be wrapped in a dedicated `brainiak-llm-service` crate** that internally manages connection pools, retry logic, and circuit breakers — not just surfaced through a generic app-service.

**3. Inconsistent Error Handling — AI Observability Gap (Severity: MEDIUM)**
- The `anyhow`-based `ApiError` flattens structured errors like `ToolError::MissingParam` into plain strings. For AI pipelines, this means the Dashboard cannot distinguish between "embedding provider rate-limited" (retryable) and "embedding model not found" (fatal), so the UI cannot show actionable recovery steps.
- The Architect recommends structured enums (correct). The AI-specific addition: error variants should include `ProviderError { provider: String, retryable: bool, suggested_action: String }` so the Dashboard can surface model-specific recovery guidance.

**4. Dashboard Test Gap — Agent Approval Pipeline at Risk (Severity: MEDIUM)**
- The Architect Audit notes zero dashboard tests. The Responsible AI Audit (RAI-020-003) requires a human-in-the-loop approval queue in the Dashboard. Implementing this without tests is high-risk, as policy-denied agent steps must pause execution and surface a blocking UI prompt — a stateful interaction that is especially brittle when untested.
- **Recommendation:** Add Playwright or React Testing Library tests that simulate a `PolicyDecisionKind::Ask` response, verifying the agent loop pauses and the approval/resume flow works end-to-end before Sprint 22.

**5. Tauri Desktop Thread Brittleness — MCP Proxy Mode Impact (Severity: MEDIUM)**
- The Desktop API thread lacks graceful shutdown and panic recovery. MCP proxy mode (`serve_stdio_proxy`) forwards to `127.0.0.1:7748`. If the desktop app crashes and leaves port 7747 bound, the single-instance guard handles a running instance but not a crashed one. On restart, the API server spawn may fail with "address already in use," leaving the MCP proxy unable to forward tool calls. The IDE will see a silent MCP server failure.
- **AI-Specific Mitigation:** Use a Unix domain socket (or Windows named pipe) for the internal API-to-desktop transport, eliminating TCP port conflicts entirely. This is simpler than port cleanup and more reliable for stdio→HTTP proxying.

**6. `brainiak-core` Scope Creep — PII Module Positioning (Severity: LOW-MEDIUM)**
- The Architect correctly flags `crypto.rs`, `pii.rs`, and `tls.rs` as L1 bloat in an L0 crate. From an AI pipeline perspective, `pii.rs` is used in both `brainiak-retrieval` (context-pack redaction) and `brainiak-mcp` (memory tool scrubbing). Moving it to a dedicated `brainiak-security` crate is correct, but ensure `brainiak-retrieval` can still access it without violating layer boundaries — retrieval is L1, security would be L1 too.

#### AI-Specific Concerns the Original Audit Missed

- **Agent Context Window Management:** The agent loop caps `max_tokens` at 4096 but does not track the growing `messages` history (system + user + N tool calls + N results). At `max_steps=10`, the accumulated prompt can silently exceed the model context window, causing truncation or errors. This is an AI architecture gap not mentioned in the general architecture audit.
- **Embedding Pre-computation Pipeline:** No background job pre-computes embeddings for new episodes/facts. This means the first semantic search on a workspace is slow, and the `embedding` SQLite column is often NULL. The architecture audit focuses on crate boundaries but misses this data-flow optimization.
- **Classify Intent Model Path:** `brainiak-bitnet/src/lib.rs` has a `classifier_model_path()` function that suggests eventual ONNX integration, but the architecture audit classifies `brainiak-bitnet` as a model crate without noting that it currently contains zero neural models — purely heuristic keyword matching.

#### Priority Re-Ranking (AI Architecture Perspective)

| Original Priority | AI-Revised Priority | Rationale |
|-----------------|---------------------|-----------|
| 🔴 P0: r2d2 pool | 🔴 P0 (unchanged) | Unblocks concurrent LLM I/O, not just SQLite |
| 🟡 P1: API Error Structuring | 🟡 P1 (unchanged) | Enables provider-specific retry in agent loop |
| 🟡 P1: Dashboard Tests | 🔴 P0-elevated | Blocks human-in-the-loop agent safety (RAI-020-003) |
| 🟢 P2: Tauri Security | 🟡 P1-elevated | MCP proxy reliability directly impacts AI tool usability |

#### Recommendations
1. **Create `brainiak-llm-service`** as a dedicated L2 crate that wraps `brainiak-models`, implements exponential backoff with jitter, provider failover (primary → fallback → local), and circuit breaker patterns. This separates I/O orchestration from domain logic.
2. **Add agent token-budget tracking:** In `brainiak-agents/src/lib.rs`, maintain a running `token_count` of the `messages` vector and summarize oldest exchanges when approaching `max_context_tokens`.
3. **Expose `ProviderError` variants in REST API:** Make `ApiError::Provider { retryable: bool }` a first-class error so the Dashboard can show "Retry with other provider" buttons.
4. **Pre-compute embeddings in background:** After `record_event_db()`, queue a `tokio::spawn` task to compute and store the embedding, keeping semantic search fast.

## 5. File Reference Index

| File | Lines | Significance |
|------|-------|-------------|
| `docs/architecture.md` | 1-400 | System context, 5-layer model, data flow diagrams |
| `Cargo.toml` | 1-102 | Workspace members (25 crates), shared dependencies |
| `apps/cli/Cargo.toml` | 1-40 | CLI god-binary evidence (20 internal deps) |
| `apps/cli/src/main.rs` | 1-250 | CLI command structure, `detect_project_workspace_confusion()` |
| `crates/brainiak-core/Cargo.toml` | 1-23 | Core crate deps (`aes-gcm`, `argon2`, `sha2` for Sprint 20) |
| `crates/brainiak-core/src/lib.rs` | 1-750 | Shared types (`Workspace`, `Project`, `ContextPack`, etc.), `BrainiakError`, `ToolError` |
| `crates/brainiak-core/src/lib.rs` | 4 | Sprint 20 modules: `pub mod crypto; pub mod pii; pub mod tls;` |
| `crates/brainiak-core/src/lib.rs` | 620-628 | `BrainiakError::PathTraversal` — Sprint 20 path-traversal fix |
| `crates/brainiak-core/src/pii.rs` | 1-94 | PII regex scanner — Sprint 20 implementation |
| `crates/brainiak-api/Cargo.toml` | 1-36 | API god-crate evidence (14 internal deps) |
| `crates/brainiak-api/src/lib.rs` | 1-2850 | Full Axum API: router, auth, rate limiting, handlers |
| `crates/brainiak-api/src/lib.rs` | 50-111 | `AppState` struct, `SharedState = Arc<Mutex<AppState>>` bottleneck |
| `crates/brainiak-api/src/lib.rs` | 145-160 | `constant_time_eq()` — timing-attack-resistant comparison |
| `crates/brainiak-api/src/lib.rs` | 307-370 | Rate-limit middleware with X-Forwarded-For hardening |
| `crates/brainiak-api/src/lib.rs` | 416-450 | Legacy handlers holding mutex for full operation |
| `crates/brainiak-api/src/lib.rs` | 740-773 | `prepare_context` — MCP tool under mutex |
| `crates/brainiak-api/src/lib.rs` | 2137-2145 | `ops_rebuild_index` — spawn_blocking with index building |
| `crates/brainiak-api/src/lib.rs` | 2650-2799 | `build_router()` — 50+ routes, CORS, auth, rate limit layers |
| `crates/brainiak-api/src/lib.rs` | 2822-2829 | `serve()` — prints API key to stderr |
| `crates/brainiak-mcp/src/lib.rs` | 1-200 | Tool registry, `build_registry()`, async/sync registration |
| `crates/brainiak-mcp/Cargo.toml` | 1-24 | 13 sibling crate dependencies |
| `crates/brainiak-storage/src/lib.rs` | 1-100 | `Storage` struct wrapping `rusqlite::Connection` (`!Sync`) |
| `apps/dashboard/package.json` | 1-40 | Dependencies (React 19, Zustand, Vite 7, vitest) |
| `apps/dashboard/vite.config.ts` | 1-25 | Dev proxy, manual chunks |
| `apps/dashboard/src/main.tsx` | 1-100 | OKLCH design system, theme toggle, global styles |
| `apps/dashboard/src/App.tsx` | 1-150 | Lazy loading, page routing, Zustand sync |
| `apps/dashboard/src/stores/useDashboardStore.ts` | 1-80 | Zustand store with `persist` middleware |
| `apps/dashboard/src/hooks/useWorkspaceSync.ts` | 1-50 | Workspace polling, silent error swallowing |
| `apps/desktop/src-tauri/Cargo.toml` | 1-30 | Tauri v2 deps, brainiak crate embedding |
| `apps/desktop/src-tauri/src/lib.rs` | 1-100 | Single-instance guard, Windows shell integration |
| `apps/desktop/src-tauri/tauri.conf.json` | 1-50 | CSP, window config, security settings |
| `sprint-planning/sprint-20/plan.md` | 1-250 | Sprint 20 specs: SEC-2001 through SEC-2005 |

---

## 6. Architecture Decision Records (ADRs) Recommended

Based on findings, the following ADRs should be created in `docs/architecture/`:

| ADR | Title | Trigger |
|-----|-------|---------|
| ADR-011 | Connection Pool Strategy (r2d2 vs sqlx vs libsql) | SEC-2005 deferred |
| ADR-012 | Error Handling Standard (thiserror vs anyhow per layer) | Inconsistent error strategy |
| ADR-013 | Application Service Layer Introduction | API/CLI god-crate pattern |
| ADR-014 | Dashboard Production Deployment Model | Proxy gap in production builds |

---

*Audit completed by SE: Architect on 2026-06-13.*
*Previous audit: `audits/AI-ARCHITECT-AUDIT.md` (2026-06-12) — see for AI/LLM pipeline-specific findings.*
*Next audit recommended for end of Sprint 21 (r2d2 pool + error handling refactor).*
