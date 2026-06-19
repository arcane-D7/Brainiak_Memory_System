# Sprint 26–28 Plans: Security, Agent Control & AI Transparency

> **Date:** 2026-06-14
> **Status:** ⏳ Planned
> **Source:** Dashboard user-control audits (new audits performed after Sprint 25)
> **Theme:** Close the ~58% Dashboard feature coverage gap

---

> **NOTE:** This file contains all three sprint plans (26, 27, 28) because they were originally requested as separate files but tool constraints require combined storage.
> For per-sprint navigation:
> - [Sprint 26: Security & Policy Control](#sprint-26-security--policy-control)
> - [Sprint 27: Agent Control & Missing Pages](#sprint-27-agent-control--missing-pages)
> - [Sprint 28: AI Transparency & Polish](#sprint-28-ai-transparency--polish)
> - [Post-v1.0 Backlog (original)](#post-v10-backlog)

---

# Sprint 26: Security & Policy Control

> **Date:** 2026-06-14
> **Sprint:** 26
> **Theme:** Close the ~58% feature coverage gap — bring all security, policy, and destructive-action controls from CLI-only into the Dashboard
> **Duration:** 3 weeks
> **Dependencies:** Sprint 25 (Human Oversight, Privacy & Production Polish)
> **Status:** ⏳ Planned
> **Audit Reference:** UX-DESIGN-AUDIT-SPRINT20.md, SECURITY-AUDIT-SPRINT20.md, RESPONSIBLE-AI-AUDIT-SPRINT20.md

---

## 1. Executive Summary

After Sprints 23-25 hardened the core, Sprint 26 addresses the single biggest gap in the project: **the Dashboard has ~58% feature coverage.** Security, policy, and configuration features exist in the backend and CLI but have no UI surface.

This sprint focuses on five areas:
1. **Policy Editor** — The backend's `WorkspacePolicy` has 12 configurable fields. The Dashboard shows a static, read-only HTML table. Users cannot configure tool allow/deny rules, file access controls, or HITL settings from the UI.
2. **Destructive Action Safety** — Zero confirmation dialogs exist. Delete workspace, delete provider, delete backup, restore from backup, and merge duplicates all fire immediately.
3. **Per-Record Operations** — DELETE endpoints exist for episodes, facts, and conversations. The Dashboard lists these records but has no delete buttons.
4. **Password Hashing** — The Dashboard's Settings page still uses SHA-256 despite Argon2id having been implemented in Sprint 23.
5. **Sync & Telemetry** — Backend supports 5 sync providers with push/pull/status. Telemetry toggle exists but only sets local React state. All CLI-only.

Sprint 26 is the highest-priority gap-close sprint. Every P0 ticket removes a potentially dangerous or broken user experience.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Interactive Policy Editor in Dashboard | Full CRUD for WorkspacePolicy from UI | UX #12 |
| G2 | Zero unconfirmed destructive actions | 100% of delete/restore/merge actions show confirmation dialog | UX #5, #8 |
| G3 | Per-record delete for episodes/facts/conversations | All list pages have delete with confirmation | UX #9, #10 |
| G4 | Argon2id for settings password save | Zero SHA-256 references in SettingsPage | SECURITY #1 |
| G5 | Full sync configuration in Dashboard | At least 1 provider configured without CLI | UX #14 |
| G6 | Telemetry toggle wired to backend with data viewer | Telemetry on/off persists across restarts | RAI #7 |

---

## 3. Technical Specification

### 3.1 UX-2601: Policy Editor Page (P0 — CRITICAL)

**Files:**
- `apps/dashboard/src/pages/PolicyEditorPage.tsx` — new page
- `apps/dashboard/src/App.tsx` — add route and navigation
- `apps/dashboard/src/pages/SecurityPage.tsx` — remove read-only table, link to editor
- `crates/brainiak-api/src/routes/workspace.rs` — add `GET /api/v1/workspaces/{id}/policy` and `POST /api/v1/workspaces/{id}/policy`
- `crates/brainiak-policy/src/lib.rs` — ensure policy serialization round-trips

**Problem:** `SecurityPage.tsx` renders a static HTML table of the 12 `WorkspacePolicy` fields:
- `tool_allow_list` / `tool_deny_list`
- `file_access_rules`
- `requires_provider_approval`
- `human_in_the_loop_enabled`
- `default_sensitivity_level`
- `cross_workspace_memory_block`
- `context_preview_required`
- `deny_all_remote_tools`
- `protected_paths`

None of these are editable in the Dashboard. Users must use the CLI (`brainiak policy set`) or edit SQLite directly.

**Solution:** Build a full Policy Editor page:
1. `GET` current policy on page load, render forms:
   - Tool lists as tag-input chips (allow list, deny list)
   - File access rules as a table with add/remove
   - Toggles for booleans (provider approval, HITL, cross-workspace block, preview required, deny remote)
   - Dropdown for sensitivity level (Public, Internal, Confidential, Restricted)
   - Multi-line text for protected paths (one per line)
2. `POST` updated policy on Save (with dirty-state indicator)
3. Validation: deny lists cannot overlap with allow lists; protected paths must exist
4. Audit trail entry on every policy change

```typescript
// PolicyEditorPage.tsx - form types
interface WorkspacePolicyForm {
  tool_allow_list: string[];
  tool_deny_list: string[];
  file_access_rules: FileAccessRule[];
  requires_provider_approval: boolean;
  human_in_the_loop_enabled: boolean;
  default_sensitivity_level: 'Public' | 'Internal' | 'Confidential' | 'Restricted';
  cross_workspace_memory_block: boolean;
  context_preview_required: boolean;
  deny_all_remote_tools: boolean;
  protected_paths: string[];
}
```

**Acceptance:**
- [ ] Policy loads in < 500ms from workspace page
- [ ] All 12 fields render as editable controls (not read-only)
- [ ] Save sends `POST` and receives updated policy
- [ ] Validation errors shown in form (not thrown to console)
- [ ] Changes audited with user + timestamp
- [ ] Unsaved changes prompt before navigation
- [ ] Policy change triggers WebSocket push to active agents (if any)

---

### 3.2 UX-2602: Confirmation Dialogs on ALL Destructive Actions (P0 — CRITICAL)

**Files:**
- `apps/dashboard/src/pages/WorkspacesPage.tsx` — delete workspace button
- `apps/dashboard/src/pages/ProvidersPage.tsx` — delete provider button
- `apps/dashboard/src/pages/BackupPage.tsx` — delete backup, restore backup buttons
- `apps/dashboard/src/pages/KnowledgePage.tsx` — merge duplicates button
- `apps/dashboard/src/atoms/ConfirmDialog.tsx` — new reusable component

**Problem:** The user clicks "Delete" and the backend DELETE fires instantly. There is no `window.confirm()`, no Toast confirmation, no undo. This has caused accidental deletion of workspaces (see Sprint 24 incident notes).

**Solution:** Create a custom `ConfirmDialog` component (not native `window.confirm()` — blocks the main thread and looks unprofessional) that overlays the current view with a centered modal. Implement it consistently across:
- WorkspacesPage: "Delete Workspace" → "This will delete all memory episodes, conversations, and provider configs for this workspace. This action cannot be undone."
- ProvidersPage: "Delete Provider" → "This provider will be removed. Active agent runs using this provider may fail."
- BackupPage: "Delete Backup" → standard file deletion warning
- BackupPage: "Restore Backup" → "This will overwrite current workspace state. Consider creating a backup first."
- KnowledgePage: "Merge Duplicates" → "This will merge N duplicate entries. History will be preserved but referring page numbers may shift."

```typescript
// ConfirmDialog.tsx
interface ConfirmDialogProps {
  isOpen: boolean;
  title: string;
  description: string;
  confirmLabel: string;
  confirmVariant: 'destructive' | 'default';
  onConfirm: () => void;
  onCancel: () => void;
}
```

**Acceptance:**
- [ ] Every delete/restore/merge operation in the Dashboard shows a confirmation
- [ ] Native `window.confirm()` is nowhere in the codebase
- [ ] Dialog explains the scope of the action (not just "Are you sure?")
- [ ] Cancel returns cleanly; confirm proceeds with the action
- [ ] Dialog is accessible (aria-modal, focus trap, Esc to close)

---

### 3.3 UX-2603: Per-Record Delete Buttons (P0 — CRITICAL)

**Files:**
- `apps/dashboard/src/pages/MemoryBrowserPage.tsx` — add delete button per episode
- `apps/dashboard/src/pages/ConversationsPage.tsx` — add delete button per conversation
- `apps/dashboard/src/pages/KnowledgePage.tsx` — add delete button per fact
- `crates/brainiak-api/src/routes/memory.rs` — verify DELETE endpoint exists
- `crates/brainiak-api/src/routes/conversations.rs` — verify DELETE endpoint exists

**Problem:** Backend has:
- `DELETE /api/v1/workspaces/{id}/memory/episodes/{eid}`
- `DELETE /api/v1/workspaces/{id}/memory/facts/{fid}`
- `DELETE /api/v1/workspaces/{id}/conversations/{cid}`

But the Dashboard only shows these as read-only lists. Users must use the CLI to remove stale data.

**Solution:** Add a "Delete" action to each row in the three list pages:
1. MemoryBrowserPage: episode rows get a trash-can icon button → `ConfirmDialog` → `DELETE /api/v1/workspaces/{id}/memory/episodes/{eid}`
2. ConversationsPage: conversation rows get a trash-can icon button → same flow
3. KnowledgePage: fact rows get a trash-can icon button → same flow
4. After successful deletion, remove the row from local state (no full page reload)
5. Show Toast with "Deleted episode EP-1234" + optional undo (if easy, else skip)

**Acceptance:**
- [ ] Episodes deletable from MemoryBrowserPage with confirmation
- [ ] Conversations deletable from ConversationsPage with confirmation
- [ ] Facts deletable from KnowledgePage with confirmation
- [ ] Deleted row animates out of list (or immediate removal with Toast)
- [ ] Backend returns 204 or 200 on success; 404 if already deleted (handled)
- [ ] Audit event recorded: `memory_delete`, `conversation_delete`, `fact_delete`

---

### 3.4 SEC-2601: Fix SHA-256 → Argon2id in Settings Password Save (P0 — CRITICAL)

**Files:**
- `apps/dashboard/src/pages/SettingsPage.tsx` — change password save logic
- `crates/brainiak-api/src/routes/settings.rs` — add `POST /api/v1/settings/password` endpoint
- `crates/brainiak-auth/src/lib.rs` — use existing `hash_password` / `verify_password` (Argon2id)

**Problem:** `SettingsPage.tsx` (lines 89-93) computes `crypto.subtle.digest('SHA-256', ...)` and sends the hash to the backend. This is:
1. GPU-cracking vulnerable (no memory hardness)
2. The backend never uses it — the Argon2id code from Sprint 23 is in `brainiak-auth/src/lib.rs` and is already wired for CLI password checks.

**Solution:**
1. Remove `crypto.subtle.digest` from `SettingsPage.tsx` entirely. Send plaintext over HTTPS (API handles hashing).
2. Add `POST /api/v1/settings/password` in `brainiak-api`:
   - Accept `{ "current_password": "...", "new_password": "..." }`
3. In the route handler:
   - `verify_password(current, stored_hash)` using Argon2id
   - `hash_password(new_password)` using Argon2id
   - Store new hash
4. On the frontend, show password strength meter and require 12+ characters.

**Acceptance:**
- [ ] No SHA-256 in Dashboard JS code (`grep -r SHA-256 apps/dashboard` returns 0 hits)
- [ ] Changing password in Settings calls new POST endpoint
- [ ] Backend uses `brainiak-auth::hash_password` (Argon2id) NOT SHA-256
- [ ] Wrong current password gives clear error (not generic 500)
- [ ] New password hash stored in `auth_password_hash` column (not plaintext)
- [ ] Health check passes (no references to SHA-256 for password)

---

### 3.5 UX-2604: Wire Telemetry Toggle to Backend (P0 — CRITICAL)

**Files:**
- `apps/dashboard/src/pages/SettingsPage.tsx` — add real API calls
- `crates/brainiak-telemetry/src/lib.rs` — add `is_enabled()` config, read/write
- `crates/brainiak-api/src/routes/telemetry.rs` — new file with `GET /api/v1/telemetry/status` and `POST /api/v1/telemetry/config`
- `crates/brainiak-storage/src/lib.rs` — add `telemetry_config` table or row

**Problem:** The Settings page has a "Enable Telemetry" toggle that:
1. Sets `localStorage.setItem('telemetry', true/false)` — does NOT persist to backend
2. The backend `brainiak-telemetry/src/lib.rs` has `record_event()` ready but checks no config — all events collected unconditionally
3. Users who opt out are not actually opted out

**Solution:**
1. Backend changes:
   - New `telemetry_config` SQLite row (single-row table: `is_enabled BOOLEAN, updated_at TEXT`)
   - `GET /api/v1/telemetry/status` → `{ "enabled": true/false, "events_collected": 1247 }`
   - `POST /api/v1/telemetry/config` → `{ "enabled": false }` writes to SQLite
   - `record_event()` checks config first; if disabled, returns silently (no-op)
   - `events_collected` = count of rows in `telemetry_events` table
2. Frontend changes:
   - On Settings page mount: `GET` telemetry status, set toggle state from response
   - On toggle change: `POST` config to backend
   - Show "Events collected: N" below the toggle
   - Add "View Telemetry Data" link that shows a table of recent events (last 50)

**Acceptance:**
- [ ] Toggle state loads from backend on page open
- [ ] Toggle change persists through API restarts
- [ ] When disabled, no events written to `telemetry_events` table
- [ ] When enabled, events accumulate normally
- [ ] Events count is accurate (COUNT query, not cached)
- [ ] "View Telemetry Data" shows last 50 events with timestamp, event type, workspace
- [ ] Telemetry data viewer respects retention/pagination (page size 20)

---

### 3.6 UX-2605: Sync Configuration Page (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/SyncPage.tsx` — new page
- `apps/dashboard/src/App.tsx` — add route and navigation
- `apps/dashboard/src/organisms/Sidebar.tsx` — add Sync menu item
- `crates/brainiak-sync/src/lib.rs` — ensure push/pull/status operations have clean status return
- `crates/brainiak-api/src/routes/sync.rs` — verify or add status endpoints per provider

**Problem:** The backend supports 5 sync providers with full push/pull/status:
- Supabase (PostgreSQL via Supabase client)
- Turso (libSQL)
- Neon (PostgreSQL)
- PlanetScale (MySQL Vitess)
- MongoDB Atlas (MongoDB)

But the Dashboard has ZERO sync UI. Users must use the CLI exclusively. From the UX audit: "User control gap #14 of 17 — sync is CLI-only."

**Solution:** Create a comprehensive Sync page:
1. Provider selector (dropdown with 5 options + description per provider)
2. Connection form per provider (URL, database name, region, API key with mask toggle)
3. "Test Connection" button → calls backend → shows success/error with details
4. Once configured, show:
   - Last push timestamp + status (success/fail)
   - Last pull timestamp + status
   - "Push Now" and "Pull Now" buttons
   - Auto-sync toggle (push on memory event, interval pull)
   - Conflict resolution strategy (last-write-wins or manual merge)
5. Remove config button with confirmation

```typescript
// SyncPage.tsx
interface SyncConfig {
  provider: 'supabase' | 'turso' | 'neon' | 'planetscale' | 'mongodb';
  connection_url: string;
  database_name: string;
  region?: string;
  auto_push: boolean;
  auto_pull_interval_minutes: number;
  last_push_at?: string;
  last_pull_at?: string;
}
```

**Acceptance:**
- [ ] All 5 providers configurable from UI
- [ ] Connection test button returns clear pass/fail with error detail
- [ ] Push and Pull buttons trigger backend sync and show progress spinner
- [ ] Last sync timestamps are accurate (from SQLite sync_log table)
- [ ] Auto-sync toggle works (triggers push on memory event via SQLite trigger)
- [ ] Configuration persists across restarts
- [ ] Audit trail records every push, pull, and config change
- [ ] Sidebar navigation item exists and routes correctly

---

### 3.7 UX-2606: Upgrade Audit Trail with Filters and Export (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/AuditPage.tsx` — add filter controls and export
- `crates/brainiak-api/src/routes/audit.rs` — add query parameters: `event_type`, `date_from`, `date_to`, `workspace_id`
- `crates/brainiak-audit/src/lib.rs` — ensure SQLite queries support filtering

**Problem:** `AuditPage.tsx` shows a flat list of events with columns: Timestamp, Event Type, Workspace, User, Details. There is no filtering by event type, date range, or workspace. The backend `brainiak-audit/src/lib.rs` has queryable SQLite but the API only returns `SELECT * FROM audit_log ORDER BY timestamp DESC`.

**Solution:**
1. Add filter controls to AuditPage:
   - Event type dropdown (all types in the system: `memory_create`, `agent_run`, `policy_change`, `provider_add`, etc.)
   - Date range: from/to date pickers
   - Workspace dropdown (only workspaces the user has access to)
   - "Apply Filters" button → refetch with query params
   - "Clear Filters" button → reset to default last-7-days, all events
2. API changes:
   - `GET /api/v1/audit?event_type=...&date_from=...&date_to=...&workspace_id=...`
   - SQL query builds WHERE clause dynamically (with prepared statements)
3. Export:
   - "Export CSV" button → `GET /api/v1/audit/export?format=csv&...` → returns CSV download
   - Include all columns: timestamp, event_type, workspace_id, user_id, details_json

**Acceptance:**
- [ ] Filter by single event type narrows results correctly
- [ ] Filter by date range uses inclusive bounds
- [ ] Filter by workspace only shows that workspace's events
- [ ] Combined filters work (event type + date range + workspace)
- [ ] CSV export downloads file with correct columns and escaping
- [ ] Empty state shown when no events match filters (not blank page)
- [ ] Default view is last 7 days, all events, all workspaces
- [ ] Filter state reflected in URL query params (shareable links)

---

## 4. Story Points

| Ticket | Points | Owner | Priority |
|--------|--------|-------|----------|
| UX-2601: Policy Editor Page | 13 | Full-stack | P0 |
| UX-2602: Confirmation Dialogs on destructive actions | 5 | Frontend | P0 |
| UX-2603: Per-record delete buttons | 5 | Full-stack | P0 |
| SEC-2601: SHA-256 → Argon2id | 5 | Full-stack | P0 |
| UX-2604: Wire telemetry toggle to backend | 8 | Full-stack | P0 |
| UX-2605: Sync Configuration Page | 8 | Full-stack | P1 |
| UX-2606: Upgrade Audit Trail with filters and export | 5 | Full-stack | P1 |
| **Total** | **49** | — | — |

---

## 5. What Was Deferred (Post-Sprint 26 → Sprint 27/28)

| Ticket | Reason |
|--------|--------|
| Agent Run History page (agent step traces, token usage) | Will be Sprint 27 critical path (UX-2701) |
| Agent Cancellation UI + backend mechanism | Sprint 27 dependency on UX-2702 |
| Subagent full CRUD (create/edit/delete profiles) | Sprint 27 dependency on UX-2704 |
| HITL Approval Queue persistence (SQLite migration) | Sprint 27 dependency on UX-2703 |
| PII Override wire-up | Sprint 28 dependency on UX-2801 |
| Provider Secret Rotation | Sprint 28 dependency on UX-2802 |
| AI Transparency (model badge, intent confidence) | Sprint 28 dependency on RAI-2801 |
| Data Retention TTL settings | Sprint 28 dependency on UX-2803 |
| Provider Request Log in Dashboard | Sprint 28 dependency on UX-2804 |
| Keyboard shortcuts for Approval Queue | Sprint 28 dependency on RAI-2803 |

---

# Sprint 27: Agent Control & Missing Pages

> **Date:** 2026-07-05
> **Sprint:** 27
> **Theme:** Give users control over agent execution, subagent management, and sandbox tasks — all currently invisible from the Dashboard
> **Duration:** 2 weeks
> **Dependencies:** Sprint 26 (Security & Policy Control) — requires Policy Editor for workspace-level permission patterns
> **Status:** ⏳ Planned
> **Audit Reference:** AI-ARCHITECT-AUDIT-SPRINT20.md, PERFORMANCE-AUDIT-SPRINT20.md

---

## 1. Executive Summary

Sprint 26 closed the security and policy gap. Sprint 27 now addresses the **agent control surface**: when an agent runs, the user has zero visibility into what happened, no ability to stop a runaway agent, and if the server restarts, pending approvals evaporate because they live only in memory. Additionally, subagent profiles and sandbox tasks are fully CLI-only — 3 more user-control gaps.

This sprint focuses on four areas:
1. **Agent Run History** — Full step-level traces, token usage, provider, status (completed/failed/cancelled). Currently completely dark.
2. **Agent Cancellation** — If an agent is stuck or misbehaving, the user cannot stop it. No abort mechanism exists.
3. **HITL Approval Queue Persistence** — Pending approvals are lost on server restart (in-memory `Mutex<Vec<ApprovalRequest>>`). Must survive restarts.
4. **Subagent & Sandbox UIs** — Full CRUD for subagent profiles (blocked in Sprint 22 by IDE config generation focus) and zero sandbox task UI.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Agent Run History visible in Dashboard | 100% of agent runs show step traces | AI-ARCHITECT #6 |
| G2 | User can cancel any running agent | <100ms from button press to process termination | PERFORMANCE #8 |
| G3 | HITL Approval Queue survives server restart | Zero lost approvals across restarts | SECURITY #9 |
| G4 | Full Subagent CRUD in Dashboard | Create, edit, delete profiles without CLI | UX #15 |
| G5 | Sandbox Tasks page | Create, edit, test tasks without CLI | UX #16 |
| G6 | Per-workspace API Key management | List, generate, revoke keys from Dashboard | SECURITY #10 |

---

## 3. Technical Specification

### 3.1 UX-2701: Agent Run History Page (P0 — CRITICAL)

**Files:**
- `apps/dashboard/src/pages/AgentHistoryPage.tsx` — new page
- `apps/dashboard/src/App.tsx` — add route and navigation
- `apps/dashboard/src/organisms/Sidebar.tsx` — add Agent History menu item
- `crates/brainiak-api/src/routes/agents.rs` — add `GET /api/v1/agent-runs` and `GET /api/v1/agent-runs/{id}/steps`
- `crates/brainiak-agents/src/lib.rs` — ensure `AgentRunResult` is saved to SQLite with step traces

**Problem:** `AgentRunResult` contains rich data:
```rust
struct AgentRunResult {
    run_id: String,
    status: RunStatus,  // completed, failed, cancelled
    steps: Vec<AgentStep>,  // tool_called, tool_result, tool_args, provider
    token_usage: TokenUsage,  // prompt_tokens, completion_tokens, total
    provider: String,
    latency_ms: u64,
    workspace_id: String,
    started_at: Timestamp,
    finished_at: Timestamp,
}
```

But none of this is visible in the Dashboard. Users must grep logs or query SQLite directly.

**Solution:** Create Agent History page with:
1. List view: all past runs (max 100, paginated) with columns:
   - Run ID (shortened)
   - Status badge (completed ✅ / failed ❌ / cancelled ⏹️)
   - Provider
   - Steps count
   - Token usage (prompt → completion)
   - Latency
   - Timestamp
2. Expandable row: step-by-step trace:
   - Step number + tool name
   - Tool arguments (collapsible JSON)
   - Tool result (collapsible JSON, truncated)
   - Latency per step
3. Filter by: workspace, status, date range, provider
4. Export: JSON export of full run (for debugging)

**Acceptance:**
- [ ] All agent runs visible within 100ms of page load (from SQLite, not in-memory)
- [ ] Expandable step traces for all completed/failed runs
- [ ] Cancelled runs show cancellation reason (timeout, user abort, error)
- [ ] Token usage accurate (+/- 5% vs provider billing)
- [ ] Latency accurate (+/- 50ms)
- [ ] Status badges use accessible color (not just green/red)
- [ ] Pagination at 20 runs per page
- [ ] Empty state: "No agent runs yet" with link to trigger one

---

### 3.2 UX-2702: Agent Cancellation (P0 — CRITICAL)

**Files:**
- `crates/brainiak-agents/src/lib.rs` — implement `AbortHandle` pattern
- `crates/brainiak-api/src/routes/agents.rs` — add `POST /api/v1/agent-runs/{id}/cancel`
- `apps/dashboard/src/pages/ApprovalQueue.tsx` — add Cancel button per active run
- `apps/dashboard/src/pages/AgentHistoryPage.tsx` — add Cancel button for running agents

**Problem:** Agents run in a `tokio::spawn` task with no external cancellation. If:
- An agent gets stuck in a tool call that hangs
- The user realizes the agent is on the wrong track
- The budget is exceeded but the agent doesn't check

The only way to stop it is to restart the entire API server.

**Solution:** Implement per-agent cancellation using `tokio::select!` with an `tokio::sync::broadcast` channel:
```rust
pub struct AgentRuntime {
    cancel_tx: broadcast::Sender<String>,  // send run_id to cancel
}

impl AgentRuntime {
    pub async fn run_agent(&self, request: AgentRequest) -> AgentRunResult {
        let mut cancel_rx = self.cancel_tx.subscribe();
        let cancel_future = async {
            loop {
                match cancel_rx.recv().await {
                    Ok(run_id) if run_id == request.run_id => break true,
                    _ => continue,
                }
            }
        };
        
        tokio::select! {
            result = self.agent_loop(request) => result,
            _ = cancel_future => {
                AgentRunResult::cancelled(request.run_id, "user")
            }
        }
    }
}
```

On the frontend:
- ApprovalQueue: each pending approval row shows "Cancel Agent" button if the run is still active
- AgentHistory: running agents show a "Cancel" button (red, with confirmation: "This will immediately terminate the agent loop. Partial work may remain.")

**Acceptance:**
- [ ] `POST /api/v1/agent-runs/{id}/cancel` triggers cancellation within 100ms
- [ ] Agent loop exits cleanly (no panics, no resource leaks)
- [ ] Cancelled run shows in history with status "Cancelled" and reason "user"
- [ ] Cancelled run preserves completed steps up to cancellation point
- [ ] Pending tool calls in agent are aborted (timeout on provider call)
- [ ] UI button disabled after successful cancel to prevent double-cancel
- [ ] Server restart with in-flight agent: agent does NOT auto-restart (idempotent)

---

### 3.3 UX-2703: HITL Approval Queue Persistence (P0 — CRITICAL)

**Files:**
- `crates/brainiak-agents/src/lib.rs` — replace `Mutex<Vec<ApprovalRequest>>` with SQLite
- `crates/brainiak-storage/src/lib.rs` — add `approval_requests` table migration
- `crates/brainiak-api/src/routes/approval.rs` — update queue queries to use SQLite

**Problem:** In Sprint 25, the approval queue was implemented as:
```rust
static APPROVAL_QUEUE: Mutex<Vec<ApprovalRequest>> = Mutex::new(Vec::new());
```

This lives only in process memory. If:
- The API server restarts (deployment, crash, OOM)
- The server is load-balanced (future) and requests hit different instances

All pending approvals are lost. Users never get responses to their approval requests.

**Solution:** Migrate to SQLite with full persistence:
```sql
CREATE TABLE approval_requests (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    tool_args TEXT NOT NULL,  -- JSON
    status TEXT NOT NULL,  -- pending, approved, denied
    requester TEXT NOT NULL,  -- user or system
    created_at TEXT NOT NULL,
    resolved_at TEXT,
    resolution TEXT  -- "approved", "denied", or NULL
);

CREATE INDEX idx_approval_status ON approval_requests(status);
CREATE INDEX idx_approval_run ON approval_requests(run_id);
```

Rust changes:
1. Replace the static Mutex with a SQLite-backed queue
2. `add_approval_request()` → INSERT into SQLite
3. `get_pending_approvals()` → SELECT WHERE status = 'pending' ORDER BY created_at
4. `resolve_approval(id, decision)` → UPDATE status, resolved_at, resolution
5. On server startup, load all `pending` requests into memory (for fast polling)

**Acceptance:**
- [ ] After server restart, all pending approvals are still visible in the Dashboard
- [ ] Approvals resolve correctly after restart (no double-approval bugs)
- [ ] Old approvals (status != pending) are pruned after 30 days (configurable)
- [ ] Performance: <10ms for queue add, <50ms for full pending list at 1000 items
- [ ] Migration: existing in-memory queue (if any) preserved on deploy transition
- [ ] Dashboard polls queue every 2s (reduced from 1s to lower CPU with SQLite)

---

### 3.4 UX-2704: Subagent Create/Edit/Delete UI (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/SubagentsPage.tsx` — add create/edit/delete
- `crates/brainiak-api/src/routes/subagents.rs` — verify CRUD endpoints exist

**Problem:** `SubagentsPage.tsx` currently:
- Lists profiles (read-only)
- Has "Generate IDE Config" buttons
- Has NO create, edit, or delete for profiles

Backend supports full CRUD:
- `POST /api/v1/subagents` — create
- `PUT /api/v1/subagents/{id}` — edit
- `DELETE /api/v1/subagents/{id}` — delete

**Solution:** Add form-based CRUD to SubagentsPage:
1. Create flow:
   - "New Subagent" button
   - Form fields: name, description, system prompt, max steps (1-50), tool deny list (tag input), provider selector, model selector
   - Validation: unique name, max steps between 1-50, at least one tool allowed (not all denied)
2. Edit flow:
   - Pencil icon per row → pre-populated form
   - Same fields as create
   - Audit trail: `"subagent_updated"` event
3. Delete flow:
   - Trash icon per row → ConfirmDialog → `DELETE` → remove from list
   - Warning: "This will break any IDE configuration using this profile."
4. View enhancements:
   - Show provider and model for each profile
   - Show tool count and denied count
   - Badge for default profile (e.g., context-librarian)

**Acceptance:**
- [ ] New subagent created with all fields persisted
- [ ] Edit updates all fields and records audit event
- [ ] Delete removes profile and breaks any dependent IDE configs (warned)
- [ ] Form validation shows inline errors (not console)
- [ ] Tool deny list uses same chip component as Policy Editor (consistency)
- [ ] Default profile (context-librarian) cannot be deleted (only edited)

---

### 3.5 UX-2705: Sandbox Tasks Page (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/SandboxTasksPage.tsx` — new page
- `apps/dashboard/src/App.tsx` — add route
- `apps/dashboard/src/organisms/Sidebar.tsx` — add Sandbox menu item
- `crates/brainiak-api/src/routes/sandbox.rs` — verify task endpoints

**Problem:** `brainiak-sandbox/src/lib.rs` supports custom tasks with:
```rust
struct SandboxTask {
    id: String,
    program: String,
    args: Vec<String>,
    timeout_secs: u64,
    allowed_commands: Vec<String>,
}
```

But the Dashboard has zero Sandbox UI. Users must use CLI (`brainiak sandbox run`) exclusively. From the UX audit: "User control gap #16 of 17."

**Solution:** Create Sandbox Tasks page:
1. Task list:
   - Columns: name, program, timeout, last run status
   - "Run Now" button per task (execution in sandbox)
   - Status badge: success ✅ / timeout ⏱️ / error ❌
2. Create/Edit form:
   - Program (executable path or command)
   - Arguments (tag input)
   - Timeout (seconds, slider 1-300)
   - Allowed commands (tag input, commands the sandbox can execute)
   - Working directory (path input)
3. Run result detail:
   - Expandable row: stdout (truncated), stderr (truncated), exit code
   - "View Full Output" link (for logs > 10KB)
4. Test mode: dry-run that validates command without executing

**Acceptance:**
- [ ] All tasks listed with correct status
- [ ] Run Now triggers sandbox execution and refreshes status
- [ ] Task output visible within 5s of completion
- [ ] Timeout enforced (task killed at N seconds)
- [ ] Allowed commands enforced (sandbox rejects unauthorized commands)
- [ ] Create/edit/delete with audit trail
- [ ] Sidebar navigation item exists

---

### 3.6 UX-2706: Per-Workspace API Key Management (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/SecurityPage.tsx` — add API key section
- `crates/brainiak-api/src/routes/api_keys.rs` — verify endpoints

**Problem:** Backend has `POST /api/v1/workspaces/{id}/api-key` and `DELETE /api/v1/workspaces/{id}/api-key/{kid}` endpoints. But `SecurityPage.tsx` has no per-workspace key UI. The only API key management is CLI-only.

**Solution:** Add API Key section to SecurityPage:
1. Workspace selector: keys are per-workspace
2. Key list per workspace:
   - Masked display: `brain_****...****abcd` (show first 6 and last 4 chars)
   - Created at timestamp
   - Last used timestamp (if tracked)
   - Status badge: active / revoked
3. Actions:
   - "Generate New Key" → `POST` → show full key once (copy to clipboard) → never show again
   - "Revoke" → `DELETE` → confirm → key disabled
4. Usage tracking (if backend supports it):
   - Show requests made with key (last 24h count)

**Acceptance:**
- [ ] Keys listed per workspace with masked display
- [ ] Generate new key shows full key once, then masks
- [ ] Revoke immediately disables key (no grace period for security)
- [ ] Audit trail: `api_key_generated`, `api_key_revoked`
- [ ] Workspace without keys shows empty state + "Generate first key" CTA
- [ ] No plaintext key storage in frontend state (mask immediately after display)

---

## 4. Story Points

| Ticket | Points | Owner | Priority |
|--------|--------|-------|----------|
| UX-2701: Agent Run History page | 8 | Full-stack | P0 |
| UX-2702: Agent Cancellation | 8 | Backend | P0 |
| UX-2703: HITL Approval Queue persistence | 8 | Backend | P0 |
| UX-2704: Subagent CRUD | 5 | Full-stack | P1 |
| UX-2705: Sandbox Tasks page | 5 | Full-stack | P1 |
| UX-2706: Per-workspace API Key management | 3 | Full-stack | P1 |
| **Total** | **37** | — | — |

---

## 5. What Was Deferred (Post-Sprint 27 → Sprint 28)

| Ticket | Reason |
|--------|--------|
| PII Override wire-up | Sprint 28 dependency on UX-2801 |
| Provider Secret Rotation UI | Sprint 28 dependency on UX-2802 |
| AI Transparency (model badge, intent confidence) | Sprint 28 dependency on RAI-2801 |
| AI Consent Toggles | Sprint 28 dependency on RAI-2802 |
| Data Retention TTL settings | Sprint 28 dependency on UX-2803 |
| Provider Request Log in Dashboard | Sprint 28 dependency on UX-2804 |
| Keyboard shortcuts for Approval Queue | Sprint 28 dependency on RAI-2803 |
| LLM Payload Preview | Sprint 28 dependency on RAI-2801 |

---

# Sprint 28: AI Transparency & Polish

> **Date:** 2026-07-19
> **Sprint:** 28
> **Theme:** Make AI decision-making visible, give users control over AI behavior, and add final production polish
> **Duration:** 2 weeks
> **Dependencies:** Sprint 27 (Agent Control & Missing Pages) — requires Agent History and Approval Queue as foundation
> **Status:** ⏳ Planned
> **Audit Reference:** RESPONSIBLE-AI-AUDIT-SPRINT20.md, UX-DESIGN-AUDIT-SPRINT20.md

---

## 1. Executive Summary

Sprints 26-27 brought security controls and agent visibility to the Dashboard. Sprint 28 is the final polish sprint focused on **AI transparency, user consent, and data governance**. These are the remaining items from the RAI (Responsible AI) and UX audits.

Key themes:
1. **AI Transparency** — Users don't know which model is being used for context packs, what the intent classifier confidence is, or what data is sent to LLMs. This opacity erodes trust.
2. **User Consent** — Intent classification and automatic embeddings happen without explicit user consent. This violates the "human agency" principle from the RAI audit.
3. **Data Governance** — No retention controls exist. Memory, conversations, and telemetry accumulate forever.
4. **Provider Accountability** — After Sprint 23 added provider audit logging (SEC-2307), logs exist but are invisible to users.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | PII Override wired to backend | Override persists per workspace | RAI #1 |
| G2 | Provider secrets can be viewed (masked) and rotated | Secret rotation < 30s | SECURITY #3 |
| G3 | AI model identity visible in Dashboard | Model badge on every AI output | RAI #5 |
| G4 | AI consent toggles in Settings | Two toggles present and functional | RAI #6 |
| G5 | Approval Queue keyboard shortcuts | Alt+A / Alt+D work in queue | UX #7 |
| G6 | Data retention TTL controls | TTL fields editable in Settings | UX #17 |
| G7 | Provider request log visible | LLM calls with tokens, latency shown | SECURITY #7 |

---

## 3. Technical Specification

### 3.1 UX-2801: Wire PII Override to Backend (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/ContextPackPage.tsx` — wire `// TODO` stub
- `crates/brainiak-api/src/routes/context.rs` — add `POST /api/v1/context/pii-override`
- `crates/brainiak-core/src/pii.rs` — add per-workspace override registry

**Problem:** ContextPackPage.tsx has a `// TODO: implement PII override` button that does nothing. The override should allow users to mark a detected PII match as "false positive" so it won't be redacted in future context packs for that workspace.

**Solution:**
1. Backend:
   - New table `pii_overrides` (workspace_id, pattern, pii_type, created_at)
   - `POST /api/v1/context/pii-override` accepts `{ "pattern": "...", "pii_type": "email" }`
   - Before redaction, check `pii_overrides` — if pattern exists, skip redaction for this workspace
2. Frontend:
   - Replace `// TODO` with actual handler
   - After override, show "Redaction overridden for this workspace" Toast
   - List overrides in Settings (per-workspace) with delete option (undo override)

**Acceptance:**
- [ ] Override button calls POST and stores in SQLite
- [ ] Same pattern not redacted in subsequent context packs for that workspace
- [ ] Override affects ONLY the workspace where it was created
- [ ] Audit event: `pii_overridden`
- [ ] Override list visible in Settings with delete option
- [ ] Deleted override restores redaction behavior

---

### 3.2 UX-2802: Provider Secret Rotation UI (P1 — HIGH)

**Files:**
- `apps/dashboard/src/pages/ProvidersPage.tsx` — add masked view and rotate button
- `crates/brainiak-api/src/routes/providers.rs` — add `POST /api/v1/providers/{id}/rotate-secret`
- `crates/brainiak-core/src/crypto.rs` — ensure AES-256-GCM can re-encrypt with new key

**Problem:** Provider secrets (OpenAI API keys, etc.) are stored encrypted in SQLite, but the Dashboard shows only "Key set" with no way to view or rotate them. Rotation currently requires CLI: `brainiak provider update --id X --key NEW_KEY`.

**Solution:**
1. Masked display:
   - "API Key: `sk-****...****abcd`" (first 3 chars + last 4 chars of the key)
   - Show when the key was last rotated (from `updated_at`)
2. Rotate button:
   - Click → password confirmation (user's own password, to prevent accidental rotation)
   - New key input (text field with visibility toggle)
   - "Rotate" → `POST /api/v1/providers/{id}/rotate-secret` → backend re-encrypts
   - Show success + "New key active" Toast
3. Security:
   - Rotation is audited (`provider_secret_rotated`)
   - Old secret is NOT retained (only latest version stored)
   - Rate limit: max 3 rotations per provider per hour (prevent abuse)

**Acceptance:**
- [ ] Masked display shows correct prefix/suffix
- [ ] Rotation requires current user password confirmation
- [ ] New key active immediately (no restart needed)
- [ ] Audit trail includes rotation event
- [ ] Rate limit enforced (429 after 3 rotations)
- [ ] Old key purged from storage (only one version kept)

---

### 3.3 RAI-2801: AI Transparency in Dashboard (P2 — MEDIUM)

**Files:**
- `apps/dashboard/src/pages/ContextPackPage.tsx` — add model badge, intent confidence, LLM payload preview
- `crates/brainiak-models/src/lib.rs` — include model identity in response headers/metadata

**Problem:** The Dashboard never shows:
- Which model is answering the context pack query
- How confident the intent classifier is
- What actual data is sent to the LLM

This is flagged in the RAI audit as "opacity risk" — users cannot verify or appeal AI decisions.

**Solution:**
1. Model identity badge:
   - Small chip/badge in ContextPackPage: "Model: GPT-4o" or "Model: Claude 3 Sonnet"
   - Hover shows provider and version
   - Color-coded by provider (Orange for OpenAI, Purple for Anthropic, etc.)
2. Intent confidence:
   - Below input: "Intent: 'implementation' (confidence: 0.87)"
   - Matched keywords shown as tags: "Matched: optimize, perf, slow"
   - Low confidence (< 0.5) shows warning: "Low confidence — please verify intent"
3. LLM Payload Preview:
   - Expandable section "What is being sent to the LLM?"
   - Shows the full `messages` array (system prompt + user prompt + context)
   - Token count estimate
   - Warning if any PII redaction occurred in the payload

**Acceptance:**
- [ ] Model badge visible on all AI outputs in ContextPackPage
- [ ] Intent classification shows confidence score and matched keywords
- [ ] Low confidence (< 0.5) has visible warning
- [ ] LLM Payload Preview expands to show full messages array
- [ ] Payload preview doesn't include redacted content (shows `[REDACTED]` markers)
- [ ] Token count is accurate (+/- 10% vs actual provider billing)

---

### 3.4 RAI-2802: AI Consent Toggles (P2 — MEDIUM)

**Files:**
- `apps/dashboard/src/pages/SettingsPage.tsx` — add two toggles
- `crates/brainiak-bitnet/src/lib.rs` — check toggle before classifying
- `crates/brainiak-models/src/lib.rs` — check toggle before computing embeddings
- `crates/brainiak-storage/src/lib.rs` — persist toggle state

**Problem:** Two AI-driven features run unconditionally with no user consent:
1. **Intent classification** — every task description is classified automatically (keyword matching)
2. **Automatic embeddings** — every memory event triggers embedding computation (ONNX model)

The RAI audit flags this as violating "human agency" — users have no opt-out.

**Solution:** Add two toggles in Settings (Privacy/AI section):
1. "Use AI intent classification" — default ON (backward compatible)
2. "Automatically compute embeddings for new memory events" — default ON

Backend changes:
- Before intent classification, check `ai_consent.intent_classification` setting
- Before embedding computation, check `ai_consent.auto_embeddings` setting
- If disabled:
  - Intent classification returns `null` (generic handling)
  - Embeddings are computed only on explicit request (manual trigger)
- Settings stored in `workspace_settings` or `global_settings` SQLite table

**Acceptance:**
- [ ] Both toggles present in Settings → Privacy/AI section
- [ ] Both default ON for backward compatibility
- [ ] When intent toggle OFF, no classification occurs (tasks show "uncategorized" intent)
- [ ] When embeddings toggle OFF, no automatic embedding on memory create
- [ ] Manual "Compute embeddings now" button available when auto is OFF
- [ ] Changes apply immediately (no restart)
- [ ] Audit event: `ai_consent_changed`

---

### 3.5 RAI-2803: Keyboard Shortcuts for Approval Queue (P2 — MEDIUM)

**Files:**
- `apps/dashboard/src/pages/ApprovalQueue.tsx` — add keydown handlers

**Problem:** The Approval Queue requires mouse clicks for every approve/deny action. For batch-approving many items, this is tedious. From the UX audit: "Power user frustration #3 — no keyboard shortcuts."

**Solution:**
- `Alt+A`: Approve currently focused approval request
- `Alt+D`: Deny currently focused approval request
- Visual shortcut hints: buttons show "(Alt+A)" and "(Alt+D)" labels
- Focus management: tab navigates between approve/deny buttons per row
- Active row highlighted with blue border (focus indicator)

**Acceptance:**
- [ ] Alt+A triggers approve on focused row
- [ ] Alt+D triggers deny on focused row
- [ ] Shortcut labels visible on buttons (not hidden until hover)
- [ ] Focus indicator visible on active row (WCAG AA compliant)
- [ ] Shortcuts don't conflict with browser/OS shortcuts (Alt is acceptable)
- [ ] Works when queue is long and scrolled (focus stays visible)

---

### 3.6 UX-2803: Data Retention TTL Settings (P2 — MEDIUM)

**Files:**
- `apps/dashboard/src/pages/SettingsPage.tsx` — add TTL fields
- `crates/brainiak-storage/src/lib.rs` — add cleanup job and TTL fields
- `crates/brainiak-core/src/settings.rs` — add retention settings schema

**Problem:** Memory episodes, conversations, and telemetry events accumulate indefinitely. No data retention controls exist. From the UX audit: "GDPR compliance gap — no data deletion policy."

**Solution:**
1. Settings fields (in Data Retention section):
   - "Memory episode TTL (days)" — number input, 0 = never delete, min 1
   - "Conversation TTL (days)" — number input, 0 = never
   - "Telemetry TTL (days)" — number input, 0 = never, default 90
2. Backend cleanup job:
   - Daily cron job (via `tokio::time::interval` or system cron)
   - DELETE FROM episodes WHERE created_at < now() - TTL
   - DELETE FROM conversations WHERE created_at < now() - TTL
   - DELETE FROM telemetry_events WHERE created_at < now() - TTL
   - Vacuum SQLite after deletion to reclaim space
3. Audit events: `data_cleanup_run` with counts per table

**Acceptance:**
- [ ] TTL fields editable in Settings with validation (positive integers or 0)
- [ ] Daily cleanup job runs and deletes expired data
- [ ] Vacuum runs after cleanup (reclaim space)
- [ ] Audit event records rows deleted per table
- [ ] Manual "Run Cleanup Now" button in Settings (with confirmation)
- [ ] 0 TTL = no automatic deletion (documented)
- [ ] Deletion is irreversible (warning shown when setting TTL)

---

### 3.7 UX-2804: Provider Request Log in Dashboard (P2 — MEDIUM)

**Files:**
- `apps/dashboard/src/pages/AuditPage.tsx` — add "Provider Requests" tab or section
- `crates/brainiak-api/src/routes/audit.rs` — add provider request query

**Problem:** After Sprint 23 (SEC-2307), provider audit logging exists in backend. Every LLM API call is logged with:
```rust
struct ProviderRequestLog {
    timestamp: Timestamp,
    provider: String,
    model: String,
    request_tokens: u32,
    response_tokens: u32,
    latency_ms: u64,
    cost_estimate: f64,
    status: String,  // success, error, timeout
}
```

But the Dashboard has no page to view these logs. Users cannot see:
- How much they're spending per provider
- Which models are being used
- Errors or timeouts

**Solution:** Add "Provider Requests" section to the Audit page (as a tab or separate sub-page):
1. List view:
   - Timestamp, Provider, Model, Request Tokens, Response Tokens, Latency, Cost, Status
2. Aggregations (top of page):
   - Total cost today / this week / this month
   - Requests by provider (bar chart or simple table)
   - Average latency by provider
3. Filters:
   - Provider (dropdown)
   - Model (dropdown)
   - Status (success, error, timeout)
   - Date range
4. Export: CSV with all fields

**Acceptance:**
- [ ] All provider requests visible in Dashboard
- [ ] Cost estimates accurate (+/- 5% vs actual provider billing)
- [ ] Aggregations update in real-time (or on page refresh)
- [ ] Filters work (provider, model, status, date)
- [ ] Error status shows error detail (expandable)
- [ ] CSV export includes all fields + cost
- [ ] Responsive on mobile (horizontal scroll for table)

---

## 4. Story Points

| Ticket | Points | Owner | Priority |
|--------|--------|-------|----------|
| UX-2801: Wire PII Override to backend | 5 | Full-stack | P1 |
| UX-2802: Provider Secret Rotation UI | 5 | Full-stack | P1 |
| RAI-2801: AI Transparency in Dashboard | 8 | Full-stack | P2 |
| RAI-2802: AI Consent Toggles | 5 | Full-stack | P2 |
| RAI-2803: Keyboard Shortcuts for Approval Queue | 3 | Frontend | P2 |
| UX-2803: Data Retention TTL Settings | 8 | Full-stack | P2 |
| UX-2804: Provider Request Log in Dashboard | 5 | Full-stack | P2 |
| **Total** | **39** | — | — |

---

## 5. What Was Deferred (Post-Sprint 28 → Backlog)

| Ticket | Reason |
|--------|--------|
| Dashboard i18n full implementation (PT/ES/FR/DE) | Large scope (~700 strings), requires translation pipeline |
| OpenAPI/Swagger specification | Documentation scope, not functional |
| Storybook for component documentation | Frontend tooling, lower priority |
| Architecture Decision Records (ADRs) | Documentation scope |
| God crate refactor (`brainiak-app-service` L3) | Large architectural change, requires dedicated planning |
| React Query for server state management | Frontend refactor, could be done incrementally |
| Embedding-based intent classification (replaces keywords) | 2 sprints, backend R&D |
| Session timeout and MFA support | Enterprise feature, deferred to post-v1 |

---

# Post-v1.0 Backlog (Original)

> **Date:** 2026-06-13
> **Source:** Multi-agent audit (Sprint 20) — items deferred from sprints 23-25

## Architecture

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| God crate refactor: create `brainiak-app-service` (L3) | 3 sprints | HIGH | API goes from 14 deps to 2 |
| `brainiak-core` slimming: move domain entities to `brainiak-domain` | 1 sprint | MEDIUM | Core <200 lines target |
| `brainiak-security` crate: move crypto/pii/tls from core | 1 sprint | MEDIUM | L1 crate for all security |
| CLI god binary refactor: depend on app-service | 1 sprint | MEDIUM | CLI goes from 20 deps to 2 |

## Documentation

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| OpenAPI/Swagger specification (35+ endpoints) | 2 sprints | HIGH | Required for production deployment review |
| Architecture Decision Records (ADRs) | 1 sprint | MEDIUM | Key decisions: Rust, SQLite, MCP, AES-GCM, BM25+cosine+RRF |
| REST API reference documentation | 1 sprint | MEDIUM | Currently only in code comments |
| Dashboard documentation with screenshots | 1 sprint | MEDIUM | 17 pages undocumented |
| Troubleshooting guide / FAQ | 0.5 sprint | MEDIUM | Common issues and solutions |
| CONTRIBUTING.md with security guidelines | 0.5 sprint | MEDIUM | External contributor onboarding |
| Migration guide for version upgrades | 0.5 sprint | LOW | Breaking changes documentation |
| Performance guide | 0.5 sprint | LOW | Workspace size limits, indexing expectations |

## Frontend

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| Dashboard i18n full implementation (PT, ES, FR, DE) | 2 sprints | MEDIUM | ~700 strings, translation infrastructure |
| Storybook for component documentation | 1 sprint | LOW | Visual regression testing |
| Drag-and-drop for workspace creation | 0.5 sprint | LOW | Desktop UX enhancement |
| Window state persistence in Tauri | 0.5 sprint | LOW | Size/position restore |
| Node label truncation in graph (24 chars) | 0.5 sprint | LOW | Visualization polish |
| Keyboard shortcuts (Cmd+K, Cmd+,) | 0.5 sprint | LOW | Power user feature |

## Backend

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| SafeCoder runtime "no delete" enforcement | 0.5 sprint | LOW | Agent safety, low occurrence likelihood |
| Per-workspace ContextBudget configurability | 0.5 sprint | LOW | Current defaults work for most users |
| TrustLevel enforcement in policy engine | 1 sprint | MEDIUM | Multi-user feature, not yet needed |
| Session timeout and MFA support | 1 sprint | LOW | Enterprise feature |
| React Query for server state management | 1 sprint | MEDIUM | Eliminates manual useWorkspaceSync polling |

## Agent & AI

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| Embedding-based intent classification | 2 sprints | MEDIUM | Replaces all keyword lists, supports 100+ languages |
| DistilBERT-ONNX for neural intent | 2 sprints | LOW | Beyond heuristic + embedding |
| AI-specific telemetry schema (cost, latency per provider) | 0.5 sprint | MEDIUM | Per-provider token tracking |
| LLM-generated episode summaries | 1 sprint | MEDIUM | Enhances consolidation quality |

---

# Deferred Tickets from Sprint 27 (2026-06-19)

> Moved to backlog to prioritize Local AI Gateway roadmap (Sprints 29-37)

| Ticket | Description | Story Points | Original Sprint |
|--------|-------------|--------------|-----------------|
| UX-2701 | Agent Run History Page with step-by-step traces | 13 | Sprint 27 |
| UX-2704 | Subagent Create/Edit/Delete UI | 8 | Sprint 27 |
| UX-2705 | Sandbox Tasks Page | 8 | Sprint 27 |
| UX-2706 | Per-Workspace API Key Management | 5 | Sprint 27 |

## UX-2701: Agent Run History Page

**Problem:** Backend has full `AgentRunResult` with step-by-step traces. Dashboard has zero visibility.
**Solution:** Create AgentHistoryPage showing list of past runs with expandable step traces, filters by role/workspace/status/date.
**Files:** `apps/dashboard/src/pages/AgentHistoryPage.tsx` (NEW), navigation, routing.

## UX-2704: Subagent Create/Edit/Delete UI

**Problem:** Backend supports full CRUD for subagent profiles. Dashboard only lists and generates config files.
**Solution:** Add create/edit/delete/clone forms to SubagentsPage with tool deny list, provider, system prompt, max steps.
**Files:** `apps/dashboard/src/pages/SubagentsPage.tsx`.

## UX-2705: Sandbox Tasks Page

**Problem:** Backend supports custom sandbox tasks. No Dashboard UI exists.
**Solution:** Create SandboxTasksPage with task list, create/edit form, test run button, delete.
**Files:** `apps/dashboard/src/pages/SandboxTasksPage.tsx` (NEW), navigation, routing.

## UX-2706: Per-Workspace API Key Management

**Problem:** Backend has per-workspace API key endpoints. Dashboard has no per-workspace key management.
**Solution:** Add workspace API keys section to SecurityPage with generate/revoke.
**Files:** `apps/dashboard/src/pages/SecurityPage.tsx`.

---

# Deferred Tickets from Sprint 28 (2026-06-19)

> Moved to backlog to prioritize Local AI Gateway roadmap (Sprints 29-37)

| Ticket | Description | Story Points | Original Sprint |
|--------|-------------|--------------|-----------------|
| UX-2802 | Provider Secret Rotation UI | 5 | Sprint 28 |
| RAI-2801 | AI Transparency in Dashboard | 8 | Sprint 28 |
| RAI-2802 | AI Consent Toggles | 5 | Sprint 28 |
| RAI-2803 | Keyboard Shortcuts for Approval Queue | 3 | Sprint 28 |
| UX-2803 | Data Retention TTL + Export | 8 | Sprint 28 |
| UX-2804 | Provider Request Log | 5 | Sprint 28 |

## UX-2802: Provider Secret Rotation UI

**Problem:** Provider secrets encrypted at rest but no way to view (masked) or rotate from Dashboard.
**Solution:** Masked view, copy button, rotate button on ProvidersPage.
**Files:** `apps/dashboard/src/pages/ProvidersPage.tsx`.

## RAI-2801: AI Transparency in Dashboard

**Problem:** No model identity, intent reasoning, or LLM payload preview.
**Solution:** Model badge, intent keywords display, payload preview expandable on ContextPackPage.
**Files:** `apps/dashboard/src/pages/ContextPackPage.tsx`.

## RAI-2802: AI Consent Toggles

**Problem:** No opt-out for intent classification or embeddings.
**Solution:** Toggles on SettingsPage: "Use AI intent classification", "Auto-compute embeddings". Default ON. Persist to backend.
**Files:** `apps/dashboard/src/pages/SettingsPage.tsx`.

## RAI-2803: Keyboard Shortcuts for Approval Queue

**Problem:** No keyboard shortcuts for approval queue.
**Solution:** Alt+A = approve first pending. Alt+D = deny first pending. Show shortcuts in button labels.
**Files:** `apps/dashboard/src/pages/ApprovalQueue.tsx`.

## UX-2803: Data Retention TTL + Export

**Problem:** No retention controls. No data export.
**Solution:** TTL fields for episodes, facts, conversations, telemetry. Cleanup job. Export workspace button (JSON).
**Files:** `apps/dashboard/src/pages/SettingsPage.tsx`, `crates/brainiak-storage/src/lib.rs`.

## UX-2804: Provider Request Log

**Problem:** Provider audit logging exists but no Dashboard view.
**Solution:** New section showing recent LLM calls: provider, model, tokens, latency, finish_reason, error. Filter by provider, date.
**Files:** `apps/dashboard/src/pages/AuditPage.tsx` or new ProviderLogPage.tsx.
