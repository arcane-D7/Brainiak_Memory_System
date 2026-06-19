# Sprint 28: Critical Bug Fix — PII Override

> **Date:** 2026-06-19
> **Sprint:** 28
> **Theme:** Fix broken PII override button — wire TODO stub to backend
> **Duration:** 3 days (reduced from 2 weeks)
> **Dependencies:** Sprint 27 (Critical Blockers)
> **Status:** ⏳ Planned
> **Restructured:** 2026-06-19 — Non-bugfix tickets deferred to BACKLOG to prioritize Local AI Gateway roadmap

---

## 1. Executive Summary

Sprint 28 was restructured to focus exclusively on a **critical bug fix**. The original sprint had 7 tickets (39 story points); only 1 is a bug fix. The remaining 6 tickets (Secret Rotation, AI Transparency, Consent Toggles, Keyboard Shortcuts, Data Retention, Provider Logs) have been moved to `BACKLOG.md`.

**Bug fix addressed:**
- **PII Override button is a TODO stub** — users can see redacted content but cannot unredact, making the feature non-functional

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Wire PII override to backend | Override button actually works | UX #9, RAI |

---

## 3. Technical Specification

### UX-2801: Wire PII Override to Backend (BUG FIX)

**Priority:** P0 — BUG FIX (broken feature)
**Story Points:** 5
**Owner:** Full-stack

**Files:** 
- `apps/dashboard/src/pages/ContextPackPage.tsx`
- `crates/brainiak-api/src/lib.rs`

**Problem:** PII override button is a `// TODO` stub. Users can see redacted content but cannot unredact. The button exists in the UI but does nothing when clicked.

**Solution:** 
1. Add `POST /api/v1/context/pii-override` endpoint accepting `{workspace, file, line, pii_type}`
2. Store overrides in SQLite `pii_overrides` table
3. Respect overrides on next context pack generation
4. Wire the frontend button to call the new endpoint
5. Show success/error feedback in the UI
6. Log audit event for each override

**Acceptance:**
- [ ] PII override button works (calls backend API)
- [ ] Overrides persist in SQLite (survive restart)
- [ ] Override respected on next context pack generation
- [ ] Audit log entry created for each override action
- [ ] Success/error feedback shown in UI

---

## 4. Files Changed

| File | What |
|------|------|
| `apps/dashboard/src/pages/ContextPackPage.tsx` | Wire PII override button to API |
| `crates/brainiak-api/src/lib.rs` | Add POST /api/v1/context/pii-override endpoint |
| `crates/brainiak-storage/src/lib.rs` | Add pii_overrides table migration |

## 5. Story Points

| Ticket | Points |
|--------|--------|
| UX-2801: PII override API | 5 |
| **Total** | **5** |

## 6. Deferred to BACKLOG

| Ticket | Reason | Destination |
|--------|--------|-------------|
| UX-2802: Provider secret rotation | Feature, not bugfix | BACKLOG.md |
| RAI-2801: AI transparency | Feature, not bugfix | BACKLOG.md |
| RAI-2802: AI consent toggles | Feature, not bugfix | BACKLOG.md |
| RAI-2803: Keyboard shortcuts | Polish, not bugfix | BACKLOG.md |
| UX-2803: Data retention + export | Feature, not bugfix | BACKLOG.md |
| UX-2804: Provider request log | Feature, not bugfix | BACKLOG.md |

These were deferred on 2026-06-19 to prioritize the Local AI Gateway roadmap (Sprints 29-37).
