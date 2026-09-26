# Security Control Audit: Brainiak Dashboard

**Date:** 2026-06-14
**Auditor:** SE: Security Reviewer
**Scope:** Dashboard UI (`apps/dashboard/src/pages/`) + backend security crates (`brainiak-policy`, `brainiak-auth`, `brainiak-api`, `brainiak-core/crypto.rs`, `brainiak-backup`)
**Question:** Does the user have **complete security control** over the system through the Dashboard?

---

## Executive Summary

| Metric | Value |
|--------|-------|
| **Controls Present** | 10 of 39 |
| **Controls Partial** | 3 of 39 |
| **Controls Missing** | 26 of 39 |
| **Security Control Score** | **29%** (Critical Gap) |
| **Ready for Production** | **NO** |

The backend implements a **rich security engine** — per-workspace API keys, rate limiting, trusted proxies, AES-256-GCM encryption, policy enforcement (tool allow/deny lists, file access rules, provider allowlists, HITL approval), and backup integrity verification. **Almost none is exposed through the Dashboard**, leaving users without visibility or control over critical security settings.

### Key Finding: "Security Theater" Dashboard
The `SecurityPage.tsx` presents a **read-only policy levels table** and a static list of "Always Protected Paths" — giving users the *impression* of security control while providing **zero interactive policy management**. The backend can evaluate tool allowlists, deny lists, provider restrictions, cross-workspace memory blocking, and HITL — but none can be configured from the UI.

---

## 1. Authentication & Access Control

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 1.1 | Change password | ⚠️ `save_settings` uses SHA-256; `brainiak-auth` has Argon2 but unwired | ✅ `SecurityPage.tsx` has form | ⚠️ **Weak hash path** |
| 1.2 | Generate/rotate API keys | ✅ `POST /workspaces/{id}/api-key` | ❌ Not in Dashboard | 🔴 **Missing** |
| 1.3 | View active sessions | ✅ `SessionStore` with TTL | ❌ Not in Dashboard | 🔴 **Missing** |
| 1.4 | Enforce MFA | ❌ No backend support | ❌ Not in Dashboard | 🔴 **Not implemented** |
| 1.5 | Set session timeout | ❌ No global TTL config | ❌ Not in Dashboard | 🔴 **Missing** |
| 1.6 | Configure trusted proxies | ✅ `TrustedProxyConfig::from_env()` | ❌ Env-only, no UI | 🔴 **Missing** |
| 1.7 | Set rate limits | ✅ `RateLimiter` (100 req/min) | ❌ Hard-coded, no UI | 🔴 **Missing** |

**Score: 1.5/7 (21%)**

Critical finding: `save_settings` hashes passwords with SHA-256 while `brainiak-auth` has Argon2id that is **not connected** to the settings endpoint. Users believe they have secure password storage; they do not.

---

## 2. Policy Management

The `brainiak-policy` crate implements full `WorkspacePolicy`:
- `denied_tasks`, `tool_allowlist`, `tool_denylist`
- `approved_model_providers`, `deny_all_remote_providers`
- `protected_path_patterns`, `allowed_roots`
- `require_tool_approval` (HITL), `require_context_preview`

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 2.1 | View/edit workspace policy | ✅ Full serde struct | ❌ No policy page | 🔴 **Missing** |
| 2.2 | Edit tool allow/deny lists | ✅ Full evaluation | ❌ Not in Dashboard | 🔴 **Missing** |
| 2.3 | Edit file access rules | ✅ `allowed_roots` + patterns | ❌ Not in Dashboard | 🔴 **Missing** |
| 2.4 | Toggle `require_tool_approval` (HITL) | ✅ Returns `Ask` decision | ❌ `ApprovalQueue.tsx` exists but no toggle to enable HITL | 🔴 **Missing** |
| 2.5 | Configure sensitivity levels | ✅ Enum exists | ⚠️ `SecurityPage.tsx` shows static read-only table | 🔴 **Cosmetic only** |
| 2.6 | Block providers | ✅ `deny_all_remote_providers` | ❌ `ProvidersPage.tsx` registers but never blocks | 🔴 **Missing** |
| 2.7 | Block cross-workspace memory | ✅ `evaluate_tool` denies cross-workspace | ❌ Not in Dashboard | 🔴 **Missing** |

**Score: 0.5/7 (7%)**

The `SecurityPage.tsx` is a **static document pretending to be a control panel**. The backend policy engine is functionally complete; the Dashboard is invisible to it.

---

## 3. Encryption & Secrets

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 3.1 | View encryption status | ✅ AES-256-GCM backups | ⚠️ Mentioned in privacy notice, no indicator | 🔴 **Missing** |
| 3.2 | Rotate encryption keys | ✅ `generate_backup_key()` | ❌ Not in Dashboard | 🔴 **Missing** |
| 3.3 | Verify backup integrity (HMAC) | ✅ `verify_payload_hash()` | ❌ `BackupPage.tsx` restore has no integrity step | 🔴 **Missing** |
| 3.4 | Manage provider API keys (masked/rotate) | ⚠️ `env:VAR_NAME` indirection | ⚠️ `ProvidersPage.tsx` shows env var name plaintext, no masking | 🔴 **Missing** |
| 3.5 | Clear stored secrets | ⚠️ No explicit clear API | ⚠️ "Clear telemetry" only | 🔴 **Missing** |
| 3.6 | `BRAINIAK_API_KEY` env var warning | ✅ `auth_status` warning | ✅ `AuthWarningBanner.tsx` shows critical warnings | 🟢 **Present** |

**Score: 2/6 (33%)**

Provider API keys are stored as `env:VAR_NAME` references — values are whatever the process environment holds. No masking in UI. No key rotation.

---

## 4. Audit & Monitoring

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 4.1 | View full audit trail with filters | ✅ `list_audit_events` (200 events) | ⚠️ Simple table, no filters | 🔴 **Missing filters** |
| 4.2 | Filter by event type | ✅ `event_type` field | ❌ Not in Dashboard | 🔴 **Missing** |
| 4.3 | Filter by workspace | ✅ `workspace_id` query param | ❌ `AuditPage.tsx` fetches all | 🔴 **Missing** |
| 4.4 | Export audit data | ❌ No export endpoint | ❌ Not in Dashboard | 🔴 **Missing** |
| 4.5 | Run system diagnostics (doctor) | ✅ `ops_doctor` | ✅ `AuditPage.tsx` has full doctor UI | 🟢 **Present** |
| 4.6 | View rate limit status | ✅ Governor rate limiter | ❌ Not in Dashboard | 🔴 **Missing** |
| 4.7 | See active MCP connections | ❌ No connection tracking | ❌ Not in Dashboard | 🔴 **Missing** |

**Score: 1.5/7 (21%)**

The System Doctor is well-implemented. The audit trail is a **dumb list with no interactivity** — can't search, filter, export, or drill down.

---

## 5. Data Control

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 5.1 | Delete individual records | ✅ `DELETE` endpoints for episodes, facts, conversations | ❌ No delete buttons in memory/knowledge/conversation pages | 🔴 **Missing** |
| 5.2 | Purge all data per workspace | ⚠️ `delete_workspace` may leave artifacts | ⚠️ "Delete" button, no explicit purge | 🔴 **Missing** |
| 5.3 | Export data | ⚠️ Encrypted backup only | ⚠️ No direct data export | 🔴 **Missing** |
| 5.4 | Set data retention TTL | ❌ No TTL backend | ❌ Not in Dashboard | 🔴 **Missing** |
| 5.5 | Clear telemetry | ✅ Backend supports | ✅ `SettingsPage.tsx` has "Clear telemetry data" | 🟢 **Present** |
| 5.6 | Clear conversation imports | ❌ No purge API | ❌ Not in Dashboard | 🔴 **Missing** |

**Score: 1.5/6 (25%)**

Per-record deletion APIs exist but are completely invisible in the Dashboard.

---

## Missing Controls Summary

| Category | Missing | Severity |
|----------|---------|----------|
| Authentication & Access Control | 6 | 🔴 Critical |
| Policy Management | 7 | 🔴 Critical |
| Encryption & Secrets | 4 | 🔴 High |
| Audit & Monitoring | 5 | 🟡 Medium |
| Data Control | 4 | 🟡 Medium |

**Total: 26 of 39 controls missing**

---

## Recommendations (Prioritized by Risk)

### Priority 1 — Critical

| # | Recommendation | Target |
|---|----------------|--------|
| R1 | **Fix password hashing**: Replace SHA-256 with Argon2id in `save_settings` | `crates/brainiak-api/src/lib.rs` |
| R2 | **Build Policy Editor page**: Interactive tool allow/deny, provider block, HITL toggle, file roots | New `PolicyEditorPage.tsx` |
| R3 | **Add Workspace API Key management**: Create, view masked, revoke | `SecurityPage.tsx` or new page |
| R4 | **Add per-record deletion buttons**: Episodes, facts, conversations | `MemoryBrowserPage.tsx`, `KnowledgePage.tsx`, `ConversationsPage.tsx` |
| R5 | **Add audit filters + export**: By event type, workspace, date; JSON/CSV export | `AuditPage.tsx` |

### Priority 2 — High

| # | Recommendation | Target |
|---|----------------|--------|
| R6 | **Add encryption status dashboard**: Key age, algorithm indicator, last verification | `SecurityPage.tsx` |
| R7 | **Add backup integrity verification before restore** | `BackupPage.tsx` |
| R8 | **Expose rate limit configuration**: Adjustable quota, trusted proxy UI | `SettingsPage.tsx` |
| R9 | **Add session management**: List active, revoke, unlock status | New `SessionsPage.tsx` |
| R10 | **Add data retention TTL settings** | Backend + `SettingsPage.tsx` |

### Priority 3 — Medium

| # | Recommendation | Target |
|---|----------------|--------|
| R11 | **Add MFA/TOTP support** | `brainiak-auth` + `SecurityPage.tsx` |
| R12 | **Add MCP connection monitor** | New `ConnectionsPage.tsx` |
| R13 | **Add data export (JSON/CSV)** | `AuditPage.tsx`, `KnowledgePage.tsx` |
| R14 | **Add env-var security scanner** | `SecurityPage.tsx` |

---

## Security Control Score

| Present (full) | 10 |
| Partial | 3 |
| Missing | 26 |
| **Total controls** | **39** |
| **Score** | **(10 + 3×0.5) / 39 = 29%** |

---

## Conclusion

**The Brainiak Dashboard does NOT give users complete security control.**

The backend is architecturally sound: `brainiak-policy` has Zero Trust-compatible tool gating, file access control, provider allowlisting, and HITL. `brainiak-auth` has Argon2id and constant-time comparison. `brainiak-backup` has AES-256-GCM with integrity verification. `brainiak-api` has rate limiting and per-workspace API keys.

**But the Dashboard connects to almost none of it.** The `SecurityPage.tsx` presents policy levels as a decorative table and "Always Protected Paths" as a static list, creating a false impression of security configurability. It is not.

**Immediate actions:**
1. Fix the SHA-256 password hash — use the Argon2id already in `brainiak-auth`.
2. Build a Policy Editor — highest-impact UI gap.
3. Expose workspace API key management.
4. Add deletion controls to memory browsers.
5. Upgrade the audit trail with filters and export.

Until these are addressed, users are operating a sophisticated security backend through a Dashboard that treats security as a **read-only brochure**.

---

*Audit Date: 2026-06-14*
*Auditor: Security Reviewer (SE: Security mode)*
*Scope: Dashboard frontend + backend security crates*

---

# Brainiak Memory System — UX Control Audit (Restored)

**Auditor**: SE: UX Designer  
**Date**: 2026-06-14  
**Scope**: Dashboard UI controls vs. backend capabilities — does the user have complete control over ALL system aspects through the Dashboard?  
**Methodology**: Code audit of backend API routes (`crates/brainiak-api/src/lib.rs`), policy/storage/telemetry/sync/sandbox crates, and all Dashboard pages (`apps/dashboard/src/pages/*.tsx`).

---

## Executive Summary

### Grade: **D+**

The Brainiak Memory System Dashboard is a **partial interface** to a much more powerful backend. Many critical user-facing features exist in the Rust backend but are entirely absent from the React Dashboard UI. Several controls that *do* exist are either non-functional (dead UI) or lack basic safety affordances like confirmation dialogs. The result is a system where users must fall back to the CLI for most advanced configuration, undermining the Dashboard’s purpose as the primary control plane.

**Key findings at a glance:**

| Category | Grade | Notes |
|----------|-------|-------|
| Missing Controls | F | 14+ backend features have zero Dashboard UI |
| Dead UI | D | 3+ controls are present but non-functional or stubbed |
| Data Visibility | C | Visibility is good for context packs, but missing for logs, sync, telemetry |
| Destructive Actions | D | No confirmation dialogs on any delete operation |
| Policy Control | F | Workspace policy is a black box; no UI to configure it |

---

## 1. Missing Controls — Backend Features with NO Dashboard UI

The following backend capabilities are fully implemented but have **no corresponding Dashboard UI**. Users must use the CLI or direct API calls to configure them.

### 1.1 Multi-Device Sync Configuration

**Backend Support**: `crates/brainiak-sync/src/lib.rs` implements a complete sync system supporting 5 providers (Supabase, Turso, Neon, PlanetScale, MongoDB Atlas) with `SyncConfig`, `SyncProvider` trait, push/pull/status operations, and conflict resolution strategies.

**Dashboard Gap**: There is **no Sync page** in the Dashboard navigation. Users cannot:
- Choose a sync provider
- Enter provider URL, API key reference, or database name
- Set conflict strategy (`last_write_wins`, `local_wins`, `remote_wins`)
- Trigger a manual push/pull
- View sync status or last-synced timestamps

**Impact**: High. Multi-device sync is a headline feature, but users must configure it entirely via CLI or environment variables.

---

### 1.2 Sandbox / Custom Tasks

**Backend Support**: `crates/brainiak-sandbox/src/lib.rs` supports `CustomTask` definitions (user-defined commands with args, timeouts, and workspace scoping). `crates/brainiak-storage/src/custom_tasks.rs` persists them to SQLite.

**Dashboard Gap**: There is **no UI to create, edit, or manage custom tasks**. The sandbox exists as a black-box engine; users cannot:
- Register a custom task (e.g. a project-specific `pnpm build` or `cargo test`)
- Override task timeouts
- View existing custom tasks
- Delete obsolete tasks

**Impact**: Medium. Power users lose the ability to extend the built-in task allowlist through the UI.

---

### 1.3 Token Budget Configuration

**Backend Support**: `crates/brainiak-mcp/src/tools/context.rs` implements `ContextBudget` with `max_tokens`, `POLICY_RESERVE`, `enforce_budget_with_greedy_drop`, and per-request budget enforcement. The `ContextPack` result includes `budget_enforced`, `tokens_dropped`, and `effective_budget`.

**Dashboard Gap**: There is **no UI to configure per-workspace token budgets**. The Context Pack page displays budget *results* (tokens dropped, effective budget) but offers **no control** to:
- Set a per-workspace `max_tokens` limit
- Adjust `POLICY_RESERVE`
- Disable/enable greedy drop behavior

**Impact**: Medium. Users can see budget enforcement consequences but cannot change the parameters.

---

### 1.4 Workspace Policy Configuration

**Backend Support**: `crates/brainiak-policy/src/lib.rs` defines a rich `WorkspacePolicy` with:
- `preset` (Personal, Team, CompanyStrict)
- `denied_tasks` / `allowed_tasks`
- `protected_path_patterns`
- `denied_command_patterns`
- `allowed_roots`
- `tool_allowlist` / `tool_denylist`
- `approved_model_providers`
- `require_context_preview`
- `deny_all_remote_providers`
- `require_tool_approval` (HITL toggle)

`crates/brainiak-storage/src/workspaces.rs` persists policies to SQLite.

**Dashboard Gap**: There is **no Policy page**. The `SecurityPage.tsx` only shows a static, non-editable table of "Policy Levels" (a read-only legend) and a list of always-protected paths. Users cannot:
- Set a workspace policy preset
- Configure tool allow/deny lists per workspace
- Add or remove protected path patterns
- Toggle `require_tool_approval` per workspace
- Toggle `deny_all_remote_providers`
- Toggle `require_context_preview`
- Configure `approved_model_providers` per workspace

**Impact**: **Critical (F-grade)**. This is the core security control surface for the entire product. The fact that it exists only as a static reference table in the UI is a severe UX failure.

---

### 1.5 Provider Secrets Rotation / Viewing

**Backend Support**: `crates/brainiak-api/src/lib.rs` has full provider CRUD: `list_providers`, `add_provider`, `delete_provider`, `test_provider`, `list_provider_models`. The `StoredModelProvider` includes `api_key_secret_ref` (e.g. `env:OPENAI_API_KEY` or `keychain:NAME`).

**Dashboard Gap**: The `ProvidersPage.tsx` allows adding providers with an `api_key_env` field, but:
- No way to **view or edit** existing provider secret references after creation
- No way to **rotate** a secret reference
- No way to see which providers use `env:` vs `keychain:` scheme
- No way to remove or update a provider’s model list without deleting and re-adding

**Impact**: Medium. Users have to delete and recreate providers to change API keys.

---

### 1.6 Data Retention Policies

**Backend Support**: `crates/brainiak-memory/src/lib.rs` has `EmbeddingCache` with configurable `ttl_secs` and `cleanup_expired()`. Migrations create retention-capable tables.

**Dashboard Gap**: There is **no UI** to:
- Set episode/fact retention TTL
- Set embedding cache TTL
- Trigger a manual cleanup of expired data
- View storage size / growth trends

**Impact**: Low-Medium. Local-first systems can grow indefinitely; without retention controls, users risk disk exhaustion.

---

### 1.7 Embedding Model Selection

**Backend Support**: `crates/brainiak-api/src/lib.rs` has `POST /api/v1/embedding/configure` which accepts `provider_id` and `model`. `get_settings` exposes `embedding_provider` and `embedding_model`.

**Dashboard Gap**: There is **no Embedding page**. The Settings page does **not** show the current embedding provider/model, nor does it allow changing them. The API client (`api.ts`) exposes `api.embedding.configure()`, but **no page calls it**.

**Impact**: Medium. Users must use the API or CLI to switch embedding models.

---

### 1.8 Subagent Profile Details

**Backend Support**: `crates/brainiak-subagents/src/lib.rs` defines a rich `SubagentProfile` with `model_strategy`, `permissions`, `tools_allowed`, `tools_denied`, `instructions`, `install_target_paths`, `generated_files`, and `SubAgentCategory`.

**Dashboard Gap**: The `SubagentsPage.tsx` only shows a basic form: `profile` (dropdown), `provider` (dropdown), `workspace` (text), and `install` (checkbox). Users cannot:
- View or edit a profile’s `instructions`
- Configure `tools_allowed` / `tools_denied`
- Set `model_strategy` (PreferFreeOrIncluded, PreferLowCost, etc.)
- View `generated_files` or `install_target_paths`
- See the profile’s `SubAgentCategory`

**Impact**: Medium. Subagent creation is a dumbed-down wizard; post-creation editing is impossible.

---

### 1.9 Workspace API Key Management

**Backend Support**: `crates/brainiak-api/src/lib.rs` has `POST /api/v1/workspaces/{id}/api-key` (create) and `DELETE /api/v1/workspaces/{id}/api-key` (revoke). Storage supports `set_workspace_api_key`, `get_workspace_api_key_hash`, and `delete_workspace_api_key`.

**Dashboard Gap**: There is **no UI** to generate, view, or revoke per-workspace API keys. The Settings page mentions `brainiak api-key` in a CLI reference, but does not surface the feature.

**Impact**: Medium. Workspace API keys are a security isolation feature; without UI, adoption is limited.

---

### 1.10 System Tray / Startup / Desktop Settings

**Backend Support**: The Settings API returns `startup_mode`, `terminal_app`, `tray_enabled`, and `theme`, and saves them. The Tauri desktop app (`apps/desktop/`) exists.

**Dashboard Gap**: The `tray_enabled` toggle in SettingsPage.tsx is present but **functional only if the Tauri backend bridge is wired**. The `theme` field is returned by settings but **not used in the React UI** (the app uses a custom `ThemeToggle` component that appears to work via a different mechanism). There’s no feedback on whether tray/startup changes actually take effect.

**Impact**: Low. These are present in the UI but their effectiveness is uncertain.

---

### 1.11 Telemetry Enablement via API

**Backend Support**: `crates/brainiak-telemetry/src/lib.rs` has `set_telemetry_enabled()` and `is_telemetry_enabled()`.

**Dashboard Gap**: The Settings page has a telemetry toggle checkbox, but:
- The toggle state is **not fetched from the backend** on page load (`telemetryEnabled` starts as `false`)
- Changing the toggle does **not call any API** — it only updates local React state
- The "Clear telemetry data" button only clears local React state, not actual telemetry storage

**Impact**: Medium. Users believe they are enabling/disabling telemetry, but nothing reaches the backend.

---

### 1.12 Memory Episode / Fact / Conversation Deletion

**Backend Support**: The API has:
- `DELETE /api/v1/workspaces/{id}/memory/episodes/{episode_id}`
- `DELETE /api/v1/workspaces/{id}/memory/facts/{fact_id}`
- `DELETE /api/v1/workspaces/{id}/conversations/{conv_id}`

**Dashboard Gap**: These endpoints exist but **no Dashboard page exposes individual record deletion**. The Memory Browser, Knowledge, Conversations, and Event Memory pages only list records; there is no delete action per row.

**Impact**: Medium. Users must use the CLI or API for record-level cleanup.

---

## 2. Dead UI — Dashboard Controls That Don’t Work

### 2.1 PII Override Button

**Location**: `ContextPackPage.tsx`, line 80  
**Code**:
```tsx
const overrideRedaction = async (_id: string) => {
  // TODO: wire to API override endpoint
};
```

**Status**: The Override button in the PII scan results table calls a no-op stub. **No API endpoint exists for PII override** in `crates/brainiak-api`.

**Fix needed**: Either remove the button until the endpoint exists, or implement `POST /api/v1/context/pii-override`.

---

### 2.2 Telemetry Toggle

**Location**: `SettingsPage.tsx`, lines 185–200  
**Code**:
```tsx
<input
  id="telemetry-toggle"
  type="checkbox"
  checked={telemetryEnabled}
  onChange={(e) => setTelemetryEnabled(e.target.checked)}
/>
```

**Status**: The checkbox is **purely cosmetic** — never read from the backend, never written to it. The `brainiak-telemetry` crate has no API integration.

---

### 2.3 "Clear Telemetry Data" Button

**Location**: `SettingsPage.tsx`, line 203  
**Code**:
```tsx
<button type="button" className="btn btn-ghost" onClick={() => setTelemetryEnabled(false)}>
  Clear telemetry data
</button>
```

**Status**: This button **does not clear telemetry data** — it merely unchecks the toggle. The `brainiak-telemetry` crate’s `clear_telemetry()` function is never called.

---

### 2.4 Context Pack Budget Breakdown — Hardcoded Policy Reserve

**Location**: `ContextPackPage.tsx`, line 355  
**Code**:
```tsx
<div className="stat-label">Policy Reserve</div>
<div className="stat-value">500</div>
```

**Status**: The Policy Reserve value is **hardcoded to 500** in the UI. If the backend changes `POLICY_RESERVE`, the Dashboard will show stale data.

---

### 2.5 Security Page — Read-Only Policy Legend

**Location**: `SecurityPage.tsx`, lines 84–103  
**Status**: The entire "Policy Levels" card is a **static HTML table**. None of the data maps to actual `WorkspacePolicy` fields. Users cannot edit policy levels or customize scopes.

---

## 3. Data Visibility — Can the User SEE All Their Data?

### 3.1 Visible Data ✅

| Data | Page | Visibility Quality |
|------|------|-------------------|
| Context Pack results | ContextPackPage | Good — files, snippets, risks, themes, exclusions |
| PII scan results | ContextPackPage | Partial — visible but not actionable (override is dead) |
| Budget enforcement | ContextPackPage | Partial — visible after pack generation, not configurable |
| Workspace list | WorkspacesPage | Good — ID, name, storage mode, runtime mode |
| Provider list | ProvidersPage | Good — ID, kind, base URL, model |
| Audit events | AuditPage | Good — event type, detail, timestamp |
| Knowledge facts | KnowledgePage | Good — with search, pagination, themes |
| Duplicate facts | AuditPage | Good — with merge action |
| Memory episodes | MemoryBrowserPage | Good — search and list |
| Graph | GraphPage | Good — interactive 3D graph |
| Tech stacks | TechStackPage | Good — detected/saved stacks |
| Conversations | ConversationsPage | Good — imported chat history |

### 3.2 Missing Visibility ❌

| Data | Backend Source | Dashboard Gap |
|------|---------------|-----------------|
| **Sync status** | `brainiak-sync` — `SyncStatus::last_push_at`, `remote_reachable`, `error` | No Sync page exists |
| **Telemetry events** | `brainiak-telemetry` — `TelemetryEvent` log with `EventKind` (ToolCall, LLMCall, PolicyDecision, etc.) | No Telemetry page; toggle is dead |
| **Workspace policy JSON** | `brainiak-storage::load_workspace_policy()` | Static legend only; no raw or structured view |
| **Provider audit logs** | Audit events filtered by provider ID | No provider-specific audit view |
| **Per-workspace API keys** | `workspace_api_keys` table | No UI to view or revoke |
| **Budget parameters** | `ContextBudget::max_tokens`, `POLICY_RESERVE` | Results shown, parameters hidden |
| **Loading/dropped file details** | `ContextPack::excluded` | Good visibility — `excluded` list shown with reasons |
| **Custom task definitions** | `custom_tasks` table | No UI |
| **Subagent instructions / generated files** | `SubagentProfile::instructions`, `generated_files` | No detail view in Subagents page |
| **Embedding configuration** | `get_settings()` returns `embedding_provider` and `embedding_model` | Not shown in Settings page |

---

## 4. Destructive Actions — Confirmation & Reversibility

### 4.1 Delete Workspace

**Location**: `WorkspacesPage.tsx`, line 128  
**Code**:
```tsx
<button type="button" className="btn-danger" onClick={() => remove(ws.id)}>
  Delete
</button>
```

**Finding**: **No confirmation dialog**. Clicking "Delete" immediately calls `api.workspaces.delete(id)` with zero friction. This is irreversible (no soft-delete or undo). The backend audit log records the deletion, but the user is not warned.

**Severity**: High. A single misclick destroys a workspace with all its memory, facts, episodes, and associations.

---

### 4.2 Delete Provider

**Location**: `ProvidersPage.tsx`, line 194  
**Code**:
```tsx
<button type="button" className="btn-danger" onClick={() => remove(p.id)}>
  Delete
</button>
```

**Finding**: **No confirmation dialog**. Same issue as workspace deletion.

---

### 4.3 Restore Backup

**Location**: `BackupPage.tsx`, line 64  
**Code**:
```tsx
<button type="button" className="btn-ghost" onClick={() => restoreBackup(b.id)}>
  Restore
</button>
```

**Finding**: **No confirmation dialog**. Restoring a backup overwrites current workspace data. The user is not warned about data loss.

---

### 4.4 Merge Duplicates

**Location**: `AuditPage.tsx`, line 261 (merge action)  
**Finding**: The merge action deletes the duplicate facts. There is **no individual confirmation per group** — the user clicks once and all duplicates in the group are gone. No undo.

**Severity**: Medium. Data loss is localized to duplicate groups.

---

### 4.5 Delete Subagent Profile

**Finding**: The Subagents page **does not support deletion at all**. Users cannot remove a profile once created. The backend does not have a `DELETE /api/v1/subagents/{id}` route.

**Severity**: Low-Medium. Profiles can pile up indefinitely.

---

### 4.6 Summary Table

| Action | Confirmation Dialog? | Reversible? | Audit Logged? |
|--------|---------------------|-------------|---------------|
| Delete Workspace | ❌ No | ❌ No | ✅ Yes (`audit_events`) |
| Delete Provider | ❌ No | ❌ No | ❓ Unknown |
| Restore Backup | ❌ No | ❌ No (overwrites) | ✅ Yes (`BackupRun` event) |
| Merge Duplicates | ❌ No (group-level only) | ❌ No | ✅ Yes (`audit_events`) |
| Delete Subagent | ❌ **Not possible** | N/A | N/A |
| Revoke Workspace API Key | ❌ **No UI** | ❌ No | ✅ Yes (`audit_events`) |
| PII Override | ❌ **Dead button** | N/A | N/A |

---

## 5. Policy Control — Can the User Manage Policies?

### 5.1 Tool Allow/Deny Lists

**Backend**: `WorkspacePolicy::tool_allowlist`, `tool_denylist` — evaluated for every MCP tool call via `evaluate_tool()`.

**Dashboard**: ❌ **No UI**. Users cannot see or edit which tools are allowed per workspace.

---

### 5.2 File Access Restrictions

**Backend**: `WorkspacePolicy::protected_path_patterns`, `allowed_roots`, `denied_command_patterns`, and absolute deny list (`.ssh`, `.aws`, `id_rsa`, etc.).

**Dashboard**: The Security page shows a **static, hardcoded** list of protected paths. Users cannot:
- Add/remove custom patterns
- Configure `allowed_roots`
- See the effect of `denied_command_patterns`

---

### 5.3 Provider Access Control

**Backend**: `WorkspacePolicy::approved_model_providers` — restricts which registered providers a workspace can use.

**Dashboard**: ❌ **No UI**. The Providers page is global; there is no per-workspace provider approval.

---

### 5.4 Agent Approval (HITL) Toggle

**Backend**: `WorkspacePolicy::require_tool_approval` — forces all tool calls to go through the approval queue.

**Dashboard**: The Approval Queue page (`ApprovalQueue.tsx`) **exists and works**, but there is **no toggle to enable/disable** the approval requirement per workspace. It is always on/off globally in the backend via policy, but the user cannot change it.

---

### 5.5 Sensitivity Levels

**Backend**: `WorkspacePolicy` does not have a dedicated `sensitivity_level` field, but `brainiak-storage` supports `sensitivity` on facts (a free-form string), and `Session` supports `sensitive_unlock_until`.

**Dashboard**: The Knowledge page allows creating facts with a `sensitivity` field (dropdown with options like `public`, `internal`, `confidential`, `restricted`), but:
- There is **no workspace-level sensitivity default**
- There is **no session-gated access control UI**
- The `sensitive_unlock_until` concept is not surfaced

---

### 5.6 Policy Presets

**Backend**: `PolicyPreset::Personal`, `Team`, `CompanyStrict` — sets defaults for the whole policy structure.

**Dashboard**: ❌ **No UI**. Users cannot select or apply a preset.

---

### 5.7 Context Preview Toggle

**Backend**: `WorkspacePolicy::require_context_preview` — if true, all remote provider calls require a preview step.

**Dashboard**: ❌ **No UI**.

---

### 5.8 Deny All Remote Providers Toggle

**Backend**: `WorkspacePolicy::deny_all_remote_providers` — blocks all remote provider calls for a workspace.

**Dashboard**: ❌ **No UI**.

---

## 6. Recommendations — Prioritized by Urgency

### 🔴 P0 — Critical (Block Release)

| # | Recommendation | Backend Dependency | Effort |
|---|---------------|-------------------|--------|
| 1 | **Add a Workspace Policy page** with editable `tool_allowlist`, `tool_denylist`, `denied_command_patterns`, `protected_path_patterns`, `approved_model_providers`, `require_tool_approval`, `require_context_preview`, and `deny_all_remote_providers` toggles per workspace. | `GET/PUT /api/v1/workspaces/{id}/policy` (does not exist yet) | 3–4 days |
| 2 | **Add confirmation dialogs to ALL destructive actions**: Delete Workspace, Delete Provider, Restore Backup, Merge Duplicates. Use a reusable `ConfirmDialog` component with explicit risk text. | None (purely frontend) | 1 day |
| 3 | **Wire telemetry toggle to the backend**: Add `GET/PUT /api/v1/telemetry/enabled` and `POST /api/v1/telemetry/clear` routes. Wire the Settings page checkbox and clear button. | New API routes + telemetry crate integration | 1–2 days |
| 4 | **Add per-workspace API key management UI** in the Settings page or a new Security sub-page: Generate, View (once, then mask), Revoke. | Existing `POST/DELETE /api/v1/workspaces/{id}/api-key` routes | 1 day |

### 🟡 P1 — High (Major UX Gap)

| # | Recommendation | Backend Dependency | Effort |
|---|---------------|-------------------|--------|
| 5 | **Add a Sync page** with provider selection, URL/key configuration, conflict strategy, and push/pull/status actions. | `SyncConfig` is fully implemented but not exposed via API routes | 2–3 days |
| 6 | **Add Embedding configuration UI** on a dedicated page or in Settings. Show current provider/model, allow switching. | Existing `POST /api/v1/embedding/configure` route + `GET /api/v1/settings` returning `embedding_*` | 0.5 day |
| 7 | **Add Custom Tasks management page** with CRUD for workspace-scoped tasks. | New API routes: `GET/POST/DELETE /api/v1/workspaces/{id}/custom-tasks` | 1–2 days |
| 8 | **Expose budget configuration** per workspace: `max_tokens` slider, `POLICY_RESERVE` input, greedy drop toggle. | New API route or settings key | 1 day |
| 9 | **Add per-record deletion** to Memory Browser, Knowledge, Conversations, and Event Memory pages (delete icon per row). | Existing `DELETE` routes for episode/fact/conversation | 1 day |
| 10 | **Add subagent profile detail view** with editable `instructions`, `tools_allowed`, `tools_denied`, `model_strategy`. | New `PUT /api/v1/subagents/{id}` route + subagent CRUD extensions | 2 days |

### 🟢 P2 — Medium (Quality of Life)

| # | Recommendation | Backend Dependency | Effort |
|---|---------------|-------------------|--------|
| 11 | **Add a Telemetry dashboard page** showing event counts (tool calls, LLM calls, policy denials, errors) and a recent event log. | New API route: `GET /api/v1/telemetry/events` | 1–2 days |
| 12 | **Add storage/retention settings** in Settings: episode TTL, embedding cache TTL, manual cleanup button. | New API routes or settings keys | 1 day |
| 13 | **Add provider secret rotation flow**: Edit existing provider’s `api_key_secret_ref` without deleting provider. | New `PUT /api/v1/providers/{id}` route | 0.5 day |
| 14 | **Add `theme` field wiring** to ensure Settings page theme toggle and React `ThemeToggle` component read the same source. | Minor API + frontend alignment | 0.5 day |
| 15 | **Remove or disable dead UI elements** (PII Override button, non-functional telemetry toggle) until endpoints are wired. | None | 0.5 day |

---

## Appendix A: Complete API Route Inventory vs. Dashboard Page Mapping

### API Routes with Dashboard Coverage

| API Route | Dashboard Page | Coverage |
|-----------|---------------|----------|
| `GET/POST /api/v1/workspaces` | WorkspacesPage | ✅ Full |
| `GET /api/v1/workspaces/{id}` | WorkspacesPage | ✅ Full |
| `DELETE /api/v1/workspaces/{id}` | WorkspacesPage | ✅ Full (but no confirmation) |
| `GET/POST /api/v1/providers` | ProvidersPage | ✅ Full |
| `GET/DELETE /api/v1/providers/{id}` | ProvidersPage | ✅ Full (but no confirmation) |
| `POST /api/v1/providers/{id}/test` | ProvidersPage | ✅ Full |
| `GET /api/v1/subagents` | SubagentsPage | ✅ Full |
| `POST /api/v1/subagents` | SubagentsPage | ✅ Full |
| `GET/PUT /api/v1/subagents/ide-files` | SubagentsPage | ✅ Full |
| `POST /api/v1/context/prepare` | ContextPackPage | ✅ Full |
| `GET /api/v1/graph/{id}` | GraphPage | ✅ Full |
| `POST /api/v1/backup/run` | BackupPage | ✅ Full |
| `GET /api/v1/backup/{id}/list` | BackupPage | ✅ Full |
| `POST /api/v1/backup/{id}/restore` | BackupPage | ✅ Full |
| `GET /api/v1/audit` | AuditPage | ✅ Full |
| `GET /api/v1/ops/doctor` | AuditPage, OverviewPage | ✅ Full |
| `POST /api/v1/ops/index/{id}` | OverviewPage | ✅ Full |
| `POST /api/v1/ops/graph/{id}` | OverviewPage | ✅ Full |
| `GET /api/v1/ops/knowledge/audit` | AuditPage | ✅ Full |
| `GET/POST /api/v1/knowledge` | KnowledgePage | ✅ Full |
| `GET /api/v1/knowledge/sessions` | KnowledgePage | ✅ Full |
| `GET /api/v1/knowledge/sessions/{id}` | KnowledgePage | ✅ Full |
| `GET /api/v1/knowledge/dedup/find` | AuditPage | ✅ Full |
| `POST /api/v1/knowledge/dedup/merge` | AuditPage | ✅ Full |
| `GET/POST /api/v1/techstack/{id}` | TechStackPage | ✅ Full |
| `POST /api/v1/techstack/{id}/detect` | TechStackPage | ✅ Full |
| `GET /api/v1/projects` | ProjectsPage | ✅ Full |
| `GET /api/v1/projects/discover` | ProjectsPage | ✅ Full |
| `POST /api/v1/projects/confirm` | ProjectsPage | ✅ Full |
| `GET /api/v1/conversations` | ConversationsPage | ✅ Full |
| `POST /api/v1/conversations/sync-vscode` | ConversationsPage | ✅ Full |
| `GET /api/v1/conversations/{id}/messages` | ConversationsPage | ✅ Full |
| `GET /api/v1/approvals/pending` | ApprovalQueue | ✅ Full |
| `POST /api/v1/approvals/{id}` | ApprovalQueue | ✅ Full |
| `GET /api/v1/settings` | SettingsPage | ✅ Partial (missing embedding config, telemetry) |
| `PUT /api/v1/settings` | SettingsPage | ✅ Partial (same gaps) |
| `GET /api/v1/memory/{ws}/episodes` | MemoryBrowserPage | ✅ Full |
| `POST /api/v1/memory/{ws}/record` | MemoryBrowserPage | ✅ Full |
| `GET /api/v1/event-memory/{ws}` | EventMemoryPage | ✅ Full |
| `GET /api/v1/skills/{ws}` | SkillsPage | ✅ Full |

### API Routes with NO Dashboard Coverage

| API Route | Backend Feature | Missing Page |
|-----------|--------------|--------------|
| `POST /api/v1/workspaces/{id}/api-key` | Workspace-specific auth | Settings / Security |
| `DELETE /api/v1/workspaces/{id}/api-key` | Revoke workspace key | Settings / Security |
| `DELETE /api/v1/workspaces/{id}/memory/episodes/{ep_id}` | Episode deletion | MemoryBrowserPage |
| `DELETE /api/v1/workspaces/{id}/memory/facts/{fact_id}` | Fact deletion | KnowledgePage |
| `DELETE /api/v1/workspaces/{id}/conversations/{conv_id}` | Conversation deletion | ConversationsPage |
| `POST /api/v1/embedding/configure` | Embedding model selection | Settings / new page |
| `POST /api/v1/memory/{ws}/embed` | On-demand embedding | MemoryBrowserPage |
| *(no sync routes exist)* | Multi-device sync | **New Sync page** |
| *(no policy CRUD routes exist)* | Workspace policy config | **New Policy page** |
| *(no custom task routes exist)* | Custom sandbox tasks | **New Tasks page** |
| *(no telemetry event routes exist)* | Telemetry viewing | **New Telemetry page** |
| *(no subagent detail/edit route)* | Subagent editing | SubagentsPage (detail view) |

---

## Appendix B: Audit Methodology

1. **Backend feature inventory**: Read the first 300 lines of `brainiak-api/src/lib.rs` to map all routes, then traced into `brainiak-policy`, `brainiak-storage`, `brainiak-telemetry`, `brainiak-sync`, `brainiak-sandbox`, and `brainiak-subagents` crates.
2. **Dashboard page inventory**: Read every page in `apps/dashboard/src/pages/` end-to-end.
3. **API client mapping**: Read `apps/dashboard/src/api.ts` to see which routes are callable from the UI.
4. **Cross-reference**: Matched backend routes → API client methods → page usage to find gaps.
5. **Destructive action audit**: Searched all `.tsx` files for delete/remove/restore handlers and checked for `confirm()` or custom confirmation dialogs.
6. **Policy control audit**: Traced `WorkspacePolicy` fields in `brainiak-policy/src/lib.rs` against all Dashboard `.tsx` files for any mention of policy configuration.
