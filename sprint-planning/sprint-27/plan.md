# Sprint 27: Agent Control & Missing Pages

> **Date:** 2026-06-14
> **Sprint:** 27
> **Theme:** Complete agent lifecycle management, subagent editing, and sandbox task control through the Dashboard
> **Duration:** 2 weeks
> **Dependencies:** Sprint 26 (Security, Policy & Sync Control)
> **Status:** ⏳ Planned
> **Audit Reference:** docs/audit/audit-sprint-26+/feature-completeness-audit.md, docs/audit/audit-sprint-26+/responsible-ai-control-audit.md, docs/audit/audit-sprint-26+/ux-control-audit.md

---

## 1. Executive Summary

With security and policy controls in place from Sprint 26, Sprint 27 focuses on the **agent lifecycle** and **missing Dashboard pages**. The audits found that users have zero visibility into agent execution history, no ability to cancel running agents, and the HITL approval queue disappears on server restart. Additionally, subagent profiles, sandbox tasks, and workspace API keys are all backend-capable but Dashboard-invisible.

**Target:** Dashboard feature coverage from 65% → 75%

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Agent Run History page with step-by-step traces | Users can view all past agent runs | RAI, Feature #5 |
| G2 | Agent cancellation with abort handle | Running agents can be stopped by user | RAI #9 |
| G3 | HITL approval queue SQLite persistence | Approvals survive server restart | RAI #7, SEC |
| G4 | Subagent create/edit/delete UI | Users can manage subagent profiles | Feature #3, RAI |
| G5 | Sandbox Tasks page | Users can create custom sandbox tasks | Feature #15 |
| G6 | Per-workspace API key management | Generate/revoke keys per workspace | SEC #3 |

---

## 3. Technical Specification

### UX-2701: Agent Run History Page (CRITICAL)

**Files:**
- `apps/dashboard/src/pages/AgentHistoryPage.tsx` — NEW
- `apps/dashboard/src/constants/navigation.ts` — add "Agent History" entry
- `apps/dashboard/src/App.tsx` — add lazy route

**Problem:** Backend has full `AgentRunResult` with step-by-step traces (`tool_called`, `tool_result`, `tool_args`, provider, latency, status). Dashboard has zero visibility — users have no idea what agents have done.

**Solution:** Create an Agent Run History page showing:
- List of past agent runs with: agent role, workspace, timestamp, status (completed/failed/cancelled/timed-out), provider used, total tokens
- Click to expand each run → step-by-step trace with: step number, tool called, arguments (JSON), result (truncated), latency per step
- Filter by: agent role, workspace, status, date range
- Color-coded status badges (green=completed, red=failed, yellow=cancelled)

```tsx
// AgentHistoryPage.tsx
interface AgentRun {
  id: string;
  agent_role: string;
  workspace_id: string;
  provider: string;
  model: string;
  status: 'completed' | 'failed' | 'cancelled' | 'timed_out';
  total_tokens: number;
  steps_count: number;
  started_at: string;
  completed_at: string;
  steps: AgentStep[];
}
```

**Acceptance:**
- [ ] Agent run list visible with role, workspace, status, tokens
- [ ] Expandable step traces showing tool calls and results
- [ ] Filter by agent role, workspace, status, date range
- [ ] Color-coded status badges
- [ ] Runs sorted by most recent first

---

### UX-2702: Agent Cancellation

**Files:**
- `crates/brainiak-agents/src/lib.rs` — add `tokio::select!` with `AbortHandle`
- `apps/dashboard/src/pages/ApprovalQueue.tsx` — add Cancel button
- `apps/dashboard/src/pages/AgentHistoryPage.tsx` — add Cancel button for running agents
- `crates/brainiak-api/src/lib.rs` — add `POST /api/v1/agents/{id}/cancel` endpoint

**Problem:** Agents run to completion with no user override. If an agent is stuck (slow provider), misbehaving (wrong tool calls), or the user changes their mind, there is no way to stop it. The RAI audit flagged this as a critical safety gap.

**Solution:** 
1. Create an `AbortHandle`-based cancellation channel per agent
2. On cancel request, signal the abort handle → `tokio::select!` in the agent loop exits
3. Agent records itself as `cancelled` status
4. Dashboard shows "Cancel" button for running agents in Approval Queue and Agent History

```rust
// In run_managed_agent():
let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel();
let cancel_handle = tokio::task::spawn(async move {
    cancel_rx.await.ok();
    // Signal cancellation
});

// In the agent step loop:
tokio::select! {
    _ = cancel_rx => {
        result.status = "cancelled".to_string();
        break;
    }
    response = resilient.chat(request) => {
        // Process response as before
    }
}
```

**Acceptance:**
- [ ] "Cancel Agent" button visible for running agents
- [ ] Cancel sets agent status to "cancelled"
- [ ] Agent stops within 1 second of cancel request
- [ ] Cancel is idempotent (cancelling an already-finished agent is no-op)
- [ ] Cancel logs audit event

---

### UX-2703: HITL Approval Queue SQLite Persistence

**Files:**
- `crates/brainiak-agents/src/lib.rs` — replace `Mutex<Vec<ApprovalRequest>>` with SQLite
- `crates/brainiak-storage/src/lib.rs` — add `approval_requests` table migration

**Problem:** The approval queue is `lazy_static! { static ref APPROVAL_QUEUE: Mutex<Vec<ApprovalRequest>> }` — entirely in memory. If the API server restarts, crashes, or is updated, all pending approvals are lost. Users may never know an agent was waiting for their approval.

**Solution:** 
1. Add SQLite table:
```sql
CREATE TABLE IF NOT EXISTS approval_requests (
    id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    arguments TEXT NOT NULL,      -- JSON
    reason TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    created_at TEXT NOT NULL,      -- ISO 8601
    expires_at TEXT NOT NULL,      -- ISO 8601
    status TEXT NOT NULL DEFAULT 'pending'  -- pending/approved/denied/expired
);
```
2. Replace in-memory operations with SQLite reads/writes
3. Dashboard API endpoints already query the queue — they automatically use the persisted version

**Acceptance:**
- [ ] `APPROVAL_QUEUE` Mutex replaced with SQLite-backed storage
- [ ] Pending approvals survive server restart
- [ ] Expired approvals auto-filtered in queries
- [ ] Migration runs on first startup without data loss
- [ ] Approval queue Dashboard page works with persisted data

---

### UX-2704: Subagent Create/Edit/Delete UI

**Files:**
- `apps/dashboard/src/pages/SubagentsPage.tsx` — add create/edit/delete forms

**Problem:** Backend supports full CRUD for subagent profiles (`ManagedAgentProfile` with tool deny lists, provider assignments, system prompts, max steps). Dashboard only lists profiles and generates IDE config files. No create/edit/delete in UI.

**Solution:** Add to SubagentsPage:
- **Create button**: Opens form with fields: name, agent role (dropdown of 4 roles), provider, model, system prompt (textarea), max steps, tool deny list (multi-select), max context tokens
- **Edit button**: Opens same form pre-filled
- **Delete button**: With confirmation dialog
- **Clone button**: Copy existing profile as new

**Acceptance:**
- [ ] Create new subagent profile with form
- [ ] Edit existing profile (pre-filled form)
- [ ] Delete profile with confirmation
- [ ] Clone (copy) profile
- [ ] Tool deny list populated from MCP tool registry
- [ ] Provider dropdown populated from configured providers

---

### UX-2705: Sandbox Tasks Page

**Files:**
- `apps/dashboard/src/pages/SandboxTasksPage.tsx` — NEW
- `apps/dashboard/src/constants/navigation.ts` — add navigation entry
- `apps/dashboard/src/App.tsx` — add lazy route

**Problem:** Backend supports custom sandbox tasks with timeout and command validation (`brainiak-sandbox`). No Dashboard UI exists — CLI-only.

**Solution:** Create a Sandbox Tasks page with:
- Task list with name, program, timeout, status
- Create/Edit form: program (text), args (text), timeout (seconds), allowed commands (multi-select from built-in list: git, cargo, pnpm, npm), description
- Test Run button: executes the task and shows output
- Delete with confirmation

**Acceptance:**
- [ ] Sandbox Tasks page visible in navigation under "Operations"
- [ ] Create/Edit/Delete tasks with form
- [ ] Test Run executes task and shows stdout/stderr
- [ ] Allowed commands restrict what can be executed
- [ ] Timeout enforced and shown in UI

---

### UX-2706: Per-Workspace API Key Management

**Files:**
- `apps/dashboard/src/pages/SecurityPage.tsx` — add workspace API key section

**Problem:** Backend has `POST /api/v1/workspaces/{id}/api-key` and `DELETE` endpoints for per-workspace API keys. Dashboard SecurityPage has no per-workspace key management — only the global API key is shown in Settings.

**Solution:** Add a "Workspace API Keys" section to SecurityPage:
- List of workspace API keys with: workspace name, key prefix (`brainiak_ws_****...****`), created date, last used date
- "Generate New Key" button per workspace → calls POST endpoint, shows full key once
- "Revoke" button with confirmation → calls DELETE endpoint
- Warning: "The full key will only be shown once. Copy it now."

**Acceptance:**
- [ ] Workspace API keys listed with masked view
- [ ] Generate new key shows full key once (copy to clipboard button)
- [ ] Revoke key with confirmation
- [ ] Audit log entry for each generate/revoke action
- [ ] Keys encrypted at rest (using existing crypto.rs)

---

## 4. Files Changed

| File | What |
|------|------|
| `apps/dashboard/src/pages/AgentHistoryPage.tsx` | NEW — Agent Run History page |
| `apps/dashboard/src/pages/SandboxTasksPage.tsx` | NEW — Sandbox Tasks page |
| `apps/dashboard/src/constants/navigation.ts` | Add Agent History + Sandbox entries |
| `apps/dashboard/src/App.tsx` | Add lazy routes for new pages |
| `apps/dashboard/src/pages/ApprovalQueue.tsx` | Add Cancel Agent button |
| `apps/dashboard/src/pages/SubagentsPage.tsx` | Add create/edit/delete forms |
| `apps/dashboard/src/pages/SecurityPage.tsx` | Add workspace API key management |
| `crates/brainiak-agents/src/lib.rs` | AbortHandle for cancellation + SQLite persistence |
| `crates/brainiak-storage/src/lib.rs` | Add approval_requests table migration |
| `crates/brainiak-api/src/lib.rs` | Add agent cancel, sandbox task, API key endpoints |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| UX-2701: Agent Run History page | 13 | Full-stack |
| UX-2702: Agent cancellation | 8 | Backend |
| UX-2703: HITL queue SQLite persistence | 5 | Backend |
| UX-2704: Subagent create/edit/delete UI | 8 | Frontend |
| UX-2705: Sandbox Tasks page | 8 | Full-stack |
| UX-2706: Per-workspace API key management | 5 | Full-stack |
| **Total** | **47** | — |

## 6. What Was Deferred

| Ticket | Reason | Next Action |
|--------|--------|-------------|
| PII override API | Polish | Sprint 28 |
| Provider secret rotation UI | Polish | Sprint 28 |
| AI transparency in Dashboard | Polish | Sprint 28 |
| AI consent toggles | Polish | Sprint 28 |
| Keyboard shortcuts for Approval | Polish | Sprint 28 |
| Data retention TTL settings | Polish | Sprint 28 |
| Provider request log | Polish | Sprint 28 |
