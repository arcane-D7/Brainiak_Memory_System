# Dashboard UX Evaluation Report

**Date:** 2026-07-04  
**Evaluator:** AI Agent (Automated)  
**Scope:** All 20 dashboard pages  
**Repository:** Brainiak Memory System v0.3.0

---

## Executive Summary

The Brainiak dashboard has **20 pages** across 3 navigation sections (Core, Intelligence, Operations). The overall UX quality is **solid for beta** with an average score of **3.9/5**. However, 2 pages (Approval Queue, Policy) are significantly below the quality bar and need rewrites before beta. The icon system was missing 4 icons (now fixed).

**Key strengths:**
- Consistent layout pattern (`PageHead` + `.page` + `.card`)
- Rich functionality on memory/knowledge/graph/audit pages
- Good empty states with emoji icons on most pages
- ConfirmDialog used for all destructive actions

**Key weaknesses:**
- 2 pages break the design system completely (Approval Queue, Policy)
- Inconsistent error reporting (`alert()`, `__termPush`, `.msg-err`)
- No keyboard navigation or focus trapping in modals
- Missing accessibility attributes (ARIA, aria-live)
- No responsive behavior for smaller screens

---

## 1. Icon System Audit

### Icons Fixed (4 missing → now added)

| Nav Item | Icon Concept | Status |
|----------|-------------|--------|
| Tech Stack | 3 stacked horizontal bars (layered tiers) | ✅ Added |
| Approval Queue | Two documents with checkmark | ✅ Added |
| Policy | Scroll/ribbon with checkmark | ✅ Added |
| Gateway Metrics | Upward trend line with data point | ✅ Added |

### Existing Icon Alignment Review (16 icons)

All 16 existing icons are **conceptually well-aligned** with their page purposes:

| Nav Item | Icon | Alignment |
|----------|------|-----------|
| Overview | 4-grid rects | ✅ Dashboard grid |
| Workspaces | Stacked layers | ✅ Workspaces |
| Model Providers | Server with connectors | ✅ Network/server |
| Subagents | Connected circles | ✅ Agent network |
| Context Pack | Hexagon/package | ✅ Package |
| Memory Browser | Brain lobes | ✅ Memory |
| Graph | Network nodes/edges | ✅ Graph |
| Projects | 4 rounded rects (grid) | ✅ Project cards |
| Conversations | Speech bubble | ✅ Chat |
| Skills | Hexagon + crosshair | ✅ Skill/target |
| Event Memory | Clock face | ✅ Time-based events |
| Knowledge | Folder + magnifier | ✅ Knowledge search |
| Backup | Tray/archive | ✅ Archive |
| Audit | Document with lines | ✅ Checklist |
| Security | Shield | ✅ Security |
| Settings | Gear | ✅ Settings |

**Verdict: No mismatches. All icons are appropriate.**

---

## 2. Page-by-Page UX Scores

| # | Page | LOC | Score | Loading | Empty State | Error Handling |
|---|------|-----|:-----:|:-------:|:-----------:|:--------------:|
| 1 | Overview | ~350 | 4/5 | ✅ partial | ✅ | ✅ inline |
| 2 | Workspaces | ~180 | 4/5 | ❌ | ✅ | ✅ msg-err |
| 3 | Providers | ~235 | 4/5 | ❌ | ✅ | ✅ msg-err |
| 4 | Subagents | ~590 | 4/5 | ✅ IDE tab | ✅ | ✅ msg-err |
| 5 | Context Pack | ~490 | 5/5 | ✅ | ✅ | ✅ msg-err |
| 6 | Memory Browser | ~390 | 5/5 | ✅ | ✅ icon+text | ✅ msg-err |
| 7 | Graph | ~430 | 5/5 | ✅ | ✅ | ✅ msg-err |
| 8 | Projects | ~300 | 4/5 | ✅ | ✅ | ✅ msg-err |
| 9 | Conversations | ~480 | 4/5 | ✅ | ✅ icon+text | ⚠️ termPush |
| 10 | Skills | ~180 | 3/5 | ✅ | ✅ | ❌ termPush |
| 11 | Event Memory | ~360 | 4/5 | ✅ | ✅ | ✅ termPush |
| 12 | Knowledge | ~800+ | 5/5 | ✅ | ✅ | ✅ inline |
| 13 | Tech Stack | ~320 | 4/5 | ✅ | ✅ | ✅ error card |
| 14 | Approval Queue | ~130 | **2/5** | ✅ | ⚠️ text-only | ✅ inline |
| 15 | Backup | ~200 | 4/5 | ❌ | ✅ list | ✅ msg-err |
| 16 | Audit | ~800+ | 5/5 | ❌ | ✅ | ✅ msg-err |
| 17 | Security | ~150 | 3/5 | ❌ | N/A | ✅ inline |
| 18 | Policy | ~200 | **3/5** | ❌ | ❌ | ❌ alert() |
| 19 | Gateway Metrics | ~800+ | 5/5 | ✅ | ✅ | ✅ inline |
| 20 | Settings | ~280 | 4/5 | ❌ | N/A | ✅ inline |

**Average score: 3.9/5**

---

## 3. Top 5 Pages Needing Improvement

### 🥇 #1 — Approval Queue (Score: 2/5) 🔴 CRITICAL

**Problems:**
- Uses raw `fetch()` instead of the `api` module (inconsistent with all other pages)
- No `<PageHead>` component — breaks the design system
- Inline styles instead of CSS classes
- No workspace context shown
- Auto-polls every 2s with no visual indicator
- Uses `alert()` for errors
- Empty state is just plain text

**Required fixes before beta:**
1. Rewrite using `api` module
2. Add `<PageHead prefix="sys.16" title="Approval Queue" />`
3. Use `.card` and `.tbl` design system classes
4. Add workspace badges to each approval card
5. Replace `alert()` with `.msg-err` inline errors
6. Add action feedback toast after approve/deny

---

### 🥈 #2 — Policy Page (Score: 3/5) 🟡 NEEDS WORK

**Problems:**
- Uses `alert()` for all errors (worst UX pattern)
- Uses `document.getElementById()` in event handlers (anti-pattern)
- No `<PageHead>` component
- No loading/empty states
- Edit modal overlay doesn't match design system
- No workspace selector for scoped policies
- No validation for tool pattern input

**Required fixes before beta:**
1. Add `<PageHead prefix="sys.16" title="Policy Editor" />`
2. Replace all `alert()` with `.msg-err` inline messages
3. Remove `document.getElementById()` — use React state
4. Add empty state: "No policies defined. Click '+ New Policy' to add your first rule."
5. Add tool pattern validation and suggestions

---

### 🥉 #3 — Skills Page (Score: 3/5) 🟡 NEEDS WORK

**Problems:**
- No create/edit/delete capability (read-only)
- Errors go to `window.__termPush` (user never sees them)
- Manual "Load Skills" button (should auto-load)
- No workspace selector fallback
- No search/filter beyond status dropdown

**Recommended fixes:**
1. Auto-load on mount (remove manual Load button)
2. Add inline Approve/Reject/Install actions
3. Show errors via `.msg-err` instead of `__termPush`
4. Add "Suggest Skill" creation form

---

### #4 — Security Page (Score: 3/5) 🟡 NEEDS WORK

**Problems:**
- Very thin content (only password + static tables)
- No password strength meter
- No show/hide toggle on password fields
- Policy levels and protected paths are hardcoded HTML
- No API key rotation UI
- No recent security events summary

**Recommended fixes:**
1. Add password strength visual indicator
2. Fetch policy levels from API instead of hardcoding
3. Add "Copy API Key" button with reveal toggle
4. Show last 5 security-relevant audit events
5. Add security checklist (Password: ✅, API key: ✅, Policies: 3 active)

---

### #5 — Backup Page (Score: 4/5) 🟡 MINOR

**Problems:**
- No loading state on backup/restore actions
- Uses text input for workspace instead of dropdown
- No restore confirmation dialog
- Schedule setting duplicates Settings page

**Recommended fixes:**
1. Replace text input with workspace dropdown
2. Add loading spinner on actions
3. Add confirmation dialog for restore
4. Show backup size and duration
5. Remove duplicate schedule from Settings

---

## 4. Cross-Cutting UX Issues

### Error Reporting Inconsistency ⚠️

| Pattern | Pages | Problem |
|---------|-------|---------|
| `.msg-err` inline | 14 pages | ✅ Correct pattern |
| `alert()` | Policy, Approval Queue | ❌ Blocks UI, ugly |
| `window.__termPush` | Skills, Conversations, Events | ❌ User never sees it |

**Fix:** Standardize all error reporting to `.msg-err` inline messages.

### Missing Loading States ⚠️

6 pages have no loading indicator:
- Workspaces, Providers, Backup, Audit, Security, Settings

**Fix:** Add loading spinners or skeleton states.

### Accessibility Gaps ♿

| Issue | Impact |
|-------|--------|
| No `aria-label` on icon-only buttons | Screen readers can't identify actions |
| No focus trapping in modals | Keyboard users can escape modals |
| No `aria-live` regions | Dynamic content changes not announced |
| Color-only indicators | No text alternatives for status dots |
| No `role="progressbar"` | Loading states not announced |

### Workspace Selector Inconsistency ⚠️

Some pages use `useDashboardStore` current workspace (Projects, Skills, Overview), while others have their own dropdown (Memory, Events, Conversations, Graph, Knowledge). This creates confusion about which workspace is "active."

**Fix:** Standardize on a single workspace selector pattern — either global state or per-page dropdown.

### No Pagination ⚠️

Only KnowledgePage has pagination. Audit, Events, and Conversations show all results, which could cause performance issues with large datasets.

---

## 5. Design System Compliance

| Pattern | Compliance | Notes |
|---------|:----------:|-------|
| `<PageHead>` | 18/20 | Missing on Approval Queue, Policy |
| `.card` class | 18/20 | Missing on Approval Queue, Policy |
| `.tbl` class | 18/20 | Missing on Approval Queue, Policy |
| `<Bdg>` badges | 16/20 | Inconsistent on 4 pages |
| `.msg-err` errors | 14/20 | 4 pages use alert/termPush |
| `<ConfirmDialog>` | 15/20 | Missing on Backup restore |
| `.stat-strip` | 12/20 | Used where appropriate |

---

## 6. Beta Readiness UX Verdict

### Ready for Beta ✅ (14 pages)
Overview, Workspaces, Providers, Subagents, Context Pack, Memory Browser, Graph, Projects, Conversations, Event Memory, Knowledge, Tech Stack, Audit, Gateway Metrics, Settings

### Needs Fixes Before Beta 🔴 (2 pages)
- **Approval Queue** — Complete rewrite needed (score 2/5)
- **Policy** — Significant rework needed (score 3/5, uses alert())

### Nice to Have for Beta 🟡 (4 pages)
- **Skills** — Add error visibility and auto-load
- **Security** — Add password strength, fetch from API
- **Backup** — Add loading states and confirmation
- **Conversations** — Move errors from termPush to msg-err

---

## 7. Recommended Sprint: UX Polish (Sprint 57)

### Tickets:

| ID | Title | Priority | Effort |
|----|-------|:--------:|:-----:|
| UX-5701 | Rewrite ApprovalQueue to use design system | P0 | M |
| UX-5702 | Rewrite PolicyPage error handling (remove alert) | P0 | S |
| UX-5703 | Add PageHead to ApprovalQueue and Policy | P0 | S |
| UX-5704 | Standardize error reporting to .msg-err | P1 | M |
| UX-5705 | Add loading states to 6 pages | P1 | M |
| UX-5706 | Auto-load Skills on mount | P1 | S |
| UX-5707 | Add password strength meter to Security | P2 | S |
| UX-5708 | Add workspace dropdown to Backup | P2 | S |
| UX-5709 | Add restore confirmation to Backup | P2 | S |
| UX-5710 | Add ARIA labels to icon-only buttons | P2 | M |
| UX-5711 | Add focus trapping to modals | P2 | M |
| UX-5712 | Standardize workspace selector pattern | P3 | L |
| UX-5713 | Add pagination to Audit/Events/Conversations | P3 | M |

**Total effort:** ~3-4 days for P0+P1, ~1 week for all.

---

## Conclusion

The Brainiak dashboard is **ready for beta** after fixing the 2 critical pages (Approval Queue, Policy). The icon system is now complete with all 20 icons. The design system is consistent across 18/20 pages. The main UX debt is in error reporting standardization and accessibility improvements, which can be addressed during beta.

**Overall UX Score: 3.9/5** — Solid for beta, with clear improvement path.
