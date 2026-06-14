# Sprint 26: UX Gap Closure & Security Hardening

> **Date:** 2026-06-14
> **Sprint:** 26
> **Theme:** Close critical UX gaps (policy editor, delete flows, sync UI), fix SHA-256 password hashing, wire telemetry toggle
> **Duration:** 2 weeks
> **Dependencies:** Sprint 25 (Human Oversight, Privacy & Production Polish)
> **Status:** ✅ Complete (all 7 tickets implemented, health check passes)

---

## 1. Executive Summary

Sprint 26 addresses the remaining critical UX gaps and a P0 security issue identified during the Sprint 25 audits. Four themes:

1. **Policy Editor** — Full CRUD policy editor page so users can manage agent policies from the Dashboard
2. **Destructive Action Safety** — Confirmation dialogs and per-record delete buttons across all data pages
3. **Security Fix** — Replace SHA-256 password hashing with Argon2id in Settings
4. **Backend Wiring** — Wire the telemetry toggle to the backend and add Sync configuration UI

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Policy Editor Page | Users can create/edit/delete policies from UI | UX Audit #1 |
| G2 | Confirmation dialogs on destructive actions | 100% of delete actions require confirmation | UX Audit #2 |
| G3 | Per-record delete buttons | Episodes, conversations, facts individually deletable | UX Audit #3 |
| G4 | SHA-256 → Argon2id password hashing | Zero SHA-256 usage for passwords | SECURITY P0 |
| G5 | Wire telemetry toggle to backend | Opt-out actually disables collection | RAI #9 |
| G6 | Sync Configuration Page | All 5 providers configurable from UI | UX Audit #14 |
| G7 | Audit Trail filters + export | Filterable by type, date, workspace; CSV export | UX Audit #15 |

---

## 3. Technical Specification

### 3.1 UX-2601: Policy Editor Page (P0 -- CRITICAL)

**Files:**
- `apps/dashboard/src/pages/PolicyPage.tsx` — new page
- `apps/dashboard/src/App.tsx` — add route and navigation
- `apps/dashboard/src/organisms/Sidebar.tsx` — add Policy menu item
- `crates/brainiak-api/src/routes/policy.rs` — CRUD endpoints
- `crates/brainiak-core/src/policy.rs` — ensure policy types are serializable

**Problem:** The backend has a full policy engine (`brainiak-core/src/policy.rs`) with `PolicyRule`, `PolicyDecision`, `PolicyDecisionKind`, but the Dashboard has ZERO policy management UI. Users cannot create, edit, or delete policies. From the UX audit: "User control gap #1 of 17 — no policy editor."

**Solution:** Create a Policy Editor page with:
1. Policy list view (table: name, kind, priority, active status)
2. Create/Edit form with:
   - Rule name (text input)
   - Decision kind dropdown (Allow, Deny, Ask)
   - Tool pattern (text input, e.g., `file_read`, `file_*`)
   - Workspace scope (dropdown or "All workspaces")
   - Priority (number input, higher = evaluated first)
   - Active toggle
3. Delete with confirmation dialog
4. Drag-to-reorder priority (or up/down buttons)
5. "Test Policy" button — input a tool name + workspace, see which rule matches

**Acceptance:**
- [ ] Policy list loads from `GET /api/v1/policies`
- [ ] Create policy via `POST /api/v1/policies` with all fields
- [ ] Edit policy via `PUT /api/v1/policies/{id}`
- [ ] Delete policy with confirmation via `DELETE /api/v1/policies/{id}`
- [ ] Reorder priority (drag or up/down)
- [ ] "Test Policy" shows matching rule for given input
- [ ] Sidebar navigation item exists and routes correctly

---

### 3.2 UX-2602: Confirmation Dialogs on Destructive Actions (P0 -- CRITICAL)

**Files:**
- `apps/dashboard/src/molecules/ConfirmDialog.tsx` — reusable component
- `apps/dashboard/src/pages/WorkspacesPage.tsx` — wire delete confirmation
- `apps/dashboard/src/pages/ContextPackPage.tsx` — wire delete confirmation
- `apps/dashboard/src/pages/ProvidersPage.tsx` — wire delete confirmation

**Problem:** Multiple pages have delete buttons that immediately destroy data without confirmation. From the UX audit: "User control gap #2 of 17 — no confirmation dialogs."

**Solution:** Create a reusable `ConfirmDialog` component:
1. Props: `title`, `message`, `confirmLabel`, `cancelLabel`, `onConfirm`, `onCancel`, `variant` (danger/warning)
2. Wire to all delete actions:
   - Workspace delete → "Delete workspace '{name}'? This cannot be undone."
   - ContextPack delete → "Delete context pack '{name}'?"
   - Provider delete → "Remove provider '{name}'? Associated sync configs will be preserved."
3. Keyboard accessible (Escape to cancel, Enter to confirm)

**Acceptance:**
- [ ] `ConfirmDialog` component created and reusable
- [ ] Workspace delete shows confirmation
- [ ] ContextPack delete shows confirmation
- [ ] Provider delete shows confirmation
- [ ] Escape key cancels, Enter key confirms
- [ ] Focus trap within dialog (accessibility)

---

### 3.3 UX-2603: Per-Record Delete Buttons (P0 -- CRITICAL)

**Files:**
- `apps/dashboard/src/pages/MemoryBrowserPage.tsx` — add delete to episode rows
- `apps/dashboard/src/pages/ConversationsPage.tsx` — add delete to conversation rows
- `apps/dashboard/src/pages/KnowledgePage.tsx` — add delete to fact rows
- `crates/brainiak-api/src/routes/` — add DELETE endpoints if missing

**Solution:**
1. MemoryBrowserPage: episode rows get a trash-can icon button → ConfirmDialog → `DELETE /api/v1/workspaces/{id}/memory/episodes/{eid}`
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

### 3.4 SEC-2601: Fix SHA-256 → Argon2id in Settings Password Save (P0 -- CRITICAL)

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

### 3.5 UX-2604: Wire Telemetry Toggle to Backend (P0 -- CRITICAL)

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
   - `GET /api/v1/telemetry/status` — `{ "enabled": true/false, "events_collected": 1247 }`
   - `POST /api/v1/telemetry/config` — `{ "enabled": false }` writes to SQLite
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

### 3.6 UX-2605: Sync Configuration Page (P1 -- HIGH)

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
3. "Test Connection" button — calls backend — shows success/error with details
4. Once configured, show:
   - Last push timestamp + status (success/fail)
   - Last pull timestamp + status
   - "Push Now" and "Pull Now" buttons
   - Auto-sync toggle (push on memory event, interval pull)
   - Conflict resolution strategy (last-write-wins or manual merge)
5. Remove config button with confirmation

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

### 3.7 UX-2606: Upgrade Audit Trail with Filters and Export (P1 -- HIGH)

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
   - "Apply Filters" button — refetch with query params
   - "Clear Filters" button — reset to default last-7-days, all events
2. API changes:
   - `GET /api/v1/audit?event_type=...&date_from=...&date_to=...&workspace_id=...`
   - SQL query builds WHERE clause dynamically (with prepared statements)
3. Export:
   - "Export CSV" button — `GET /api/v1/audit/export?format=csv&...` — returns CSV download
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

## 5. What Was Deferred (Post-Sprint 26 Backlog)

| Ticket | Reason |
|--------|--------|
| Agent Run History page (agent step traces, token usage) | Will be Sprint 27 critical path |
| Agent Cancellation UI + backend mechanism | Sprint 27 dependency on UX-2701 |
| Subagent full CRUD (create/edit/delete profiles) | Sprint 27 dependency on UX-2704 |
| PII Override wire-up | Sprint 28 dependency on UX-2801 |
| Provider Secret Rotation | Sprint 28 dependency on UX-2802 |
| AI Transparency (model badge, intent confidence) | Sprint 28 dependency on RAI-2801 |
| Data Retention TTL settings | Sprint 28 dependency on UX-2803 |
| Provider Request Log in Dashboard | Sprint 28 dependency on UX-2804 |
| HITL Approval Queue persistence (SQLite migration) | Sprint 27 dependency on UX-2703 |
| Keyboard shortcuts for Approval Queue | Sprint 28 dependency on RAI-2803 |
| Dashboard i18n full implementation (PT/ES/FR/DE) | Requires translation pipeline and ~700 string extractions |
| OpenAPI/Swagger specification | Documentation scope, not functional |
| No Storybook for component documentation | Frontend tooling, lower priority |
| No REST API reference documentation | Documentation scope, lower priority |
| No CONTRIBUTING.md | Requires agreement on contribution workflow |
| No troubleshooting guide | Documentation scope |
| No Architecture Decision Records (ADRs) | Documentation scope |
| SafeCoder runtime enforcement for "no delete" | Agent safety, low likelihood of occurrence |
| Per-workspace ContextBudget configurability | Nice-to-have, current defaults work |
| TrustLevel enforcement in policy engine | Multi-user feature not yet needed |
| Window state persistence in Tauri | Desktop polish, low priority |
| Node label truncation in graph (24 chars) | Visualization polish |
| Drag-and-drop for workspace creation | Desktop UX enhancement |
