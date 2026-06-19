# Sprint 27: Critical Blockers — Agent Safety & Data Persistence

> **Date:** 2026-06-19
> **Sprint:** 27
> **Theme:** Fix critical blockers — agent cancellation safety gap and HITL approval queue data loss
> **Duration:** 1 week (reduced from 2 weeks)
> **Dependencies:** Sprint 26 (Security, Policy & Sync Control)
> **Status:** ⏳ Planned
> **Restructured:** 2026-06-19 — Non-blocker tickets deferred to BACKLOG to prioritize Local AI Gateway roadmap

---

## 1. Executive Summary

Sprint 27 was restructured to focus exclusively on **critical blockers** identified by the RAI and security audits. The original sprint had 6 tickets (47 story points); only 2 are blockers. The remaining 4 tickets (Agent Run History, Subagent CRUD, Sandbox Tasks, Workspace API Keys) have been moved to `BACKLOG.md`.

**Blockers addressed:**
1. **HITL Approval Queue loses all data on server restart** — in-memory `Mutex<Vec>` must be replaced with SQLite persistence
2. **Agents cannot be cancelled** — critical safety gap flagged by RAI audit; users have no override for stuck/misbehaving agents

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | HITL approval queue SQLite persistence | Approvals survive server restart | RAI #7, SEC |
| G2 | Agent cancellation with abort handle | Running agents can be stopped by user | RAI #9 |

---

## 3. Technical Specification

### UX-2703: HITL Approval Queue SQLite Persistence (BLOCKER)

**Priority:** P0 — BLOCKER (data loss on restart)
**Story Points:** 5
**Owner:** Backend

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

### UX-2702: Agent Cancellation (BLOCKER)

**Priority:** P0 — BLOCKER (critical safety gap)
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-agents/src/lib.rs` — add `tokio::select!` with `AbortHandle`
- `apps/dashboard/src/pages/ApprovalQueue.tsx` — add Cancel button
- `crates/brainiak-api/src/lib.rs` — add `POST /api/v1/agents/{id}/cancel` endpoint

**Problem:** Agents run to completion with no user override. If an agent is stuck (slow provider), misbehaving (wrong tool calls), or the user changes their mind, there is no way to stop it. The RAI audit flagged this as a critical safety gap.

**Solution:** 
1. Create an `AbortHandle`-based cancellation channel per agent
2. On cancel request, signal the abort handle → `tokio::select!` in the agent loop exits
3. Agent records itself as `cancelled` status
4. Dashboard shows "Cancel" button for running agents in Approval Queue

```rust
// In run_managed_agent():
let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel();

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

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-agents/src/lib.rs` | AbortHandle for cancellation + SQLite persistence for HITL queue |
| `crates/brainiak-storage/src/lib.rs` | Add approval_requests table migration |
| `crates/brainiak-api/src/lib.rs` | Add agent cancel endpoint |
| `apps/dashboard/src/pages/ApprovalQueue.tsx` | Add Cancel Agent button |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| UX-2703: HITL queue SQLite persistence | 5 | Backend |
| UX-2702: Agent cancellation | 8 | Backend |
| **Total** | **13** | — |

## 6. Deferred to BACKLOG

| Ticket | Reason | Destination |
|--------|--------|-------------|
| UX-2701: Agent Run History page | Feature, not blocker | BACKLOG.md |
| UX-2704: Subagent create/edit/delete UI | Feature, not blocker | BACKLOG.md |
| UX-2705: Sandbox Tasks page | Feature, not blocker | BACKLOG.md |
| UX-2706: Per-workspace API key management | Feature, not blocker | BACKLOG.md |

These were deferred on 2026-06-19 to prioritize the Local AI Gateway roadmap (Sprints 29-37).
