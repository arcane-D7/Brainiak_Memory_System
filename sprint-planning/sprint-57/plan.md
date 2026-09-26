# Sprint 57: Dashboard UX Polish

> **Date:** 2026-07-05
> **Sprint:** 57
> **Theme:** Fix all UX issues from the dashboard evaluation report
> **Duration:** 1 week
> **Dependencies:** Sprint 56
> **Status:** ✅ Complete — commits `83f8c11`, `435caca`, `9ffafd8`, `d4bd51a`, `786091b`
> **Audit Reference:** `audits/deprecated/dashboard-ux-evaluation-2026-07-04.md`

---

## 1. Executive Summary

The UX evaluation report (`audits/deprecated/dashboard-ux-evaluation-2026-07-04.md`) audited all 20 dashboard pages and found an average score of **3.9/5**. While 14 pages are beta-ready, **2 pages are critically below the quality bar** (Approval Queue 2/5, Policy 3/5) and **4 pages need minor improvements** (Skills, Security, Backup, Conversations).

This sprint addresses every finding from the report — from critical page rewrites to accessibility improvements — to bring the dashboard to a consistent, polished beta-ready state. The icon system was already fixed in commit `d1f3f44` (4 missing icons added); this sprint focuses on the remaining UX debt.

**Key outcomes:**

- All 20 pages score ≥4/5
- Consistent error reporting (no `alert()`, no `__termPush`)
- Loading states on all pages
- Accessibility: ARIA labels, focus trapping, aria-live regions
- Standardized workspace selector pattern

---

## 2. Goals & Objectives

| #   | Goal                                             | KPI                                            | Audit Gap Addressed              |
| --- | ------------------------------------------------ | ---------------------------------------------- | -------------------------------- |
| 1   | Rewrite ApprovalQueue to design system standards | Page score 2→5                                 | ApprovalQueue score 2/5          |
| 2   | Rewrite PolicyPage error handling                | Page score 3→5                                 | Policy uses alert()              |
| 3   | Standardize error reporting across all pages     | 0 pages using alert/termPush                   | 4 pages use non-standard errors  |
| 4   | Add loading states to all pages                  | 0 pages without loading                        | 6 pages missing loading states   |
| 5   | Improve accessibility                            | ARIA on all icon buttons, focus trap in modals | Accessibility gaps section       |
| 6   | Standardize workspace selector                   | Single pattern across all pages                | Workspace selector inconsistency |

---

## 3. Tickets

### UX-5701: Rewrite ApprovalQueue to use design system

**Priority:** P0
**Type:** Refactor
**Effort:** M (4h)
**Files:**

- `apps/dashboard/src/pages/ApprovalQueue.tsx` — complete rewrite

**Description:**

The ApprovalQueue page (score 2/5) is the lowest-quality page in the dashboard. It uses raw `fetch()` instead of the `api` module, has no `<PageHead>`, uses inline styles instead of CSS classes, and uses `alert()` for errors.

Rewrite the page to match the design system:

1. **Add `<PageHead>`:**

   ```tsx
   <PageHead prefix="sys.16" title="Approval Queue" />
   ```

2. **Replace raw `fetch` with `api` module:**
   - Check if `api.approvals` exists in `src/api.ts`. If not, add it:
     ```ts
     approvals: {
       list: () => apiFetch("/approvals") as Promise<{ approvals: ApprovalRequest[] }>,
       approve: (id: string) => apiFetch(`/approvals/${id}/approve`, { method: "POST" }),
       deny: (id: string, reason?: string) => apiFetch(`/approvals/${id}/deny`, { method: "POST", body: JSON.stringify({ reason }) }),
     },
     ```
   - Verify the backend routes exist in `crates/brainiak-api/src/lib.rs`. If the endpoint paths differ, adjust the api module to match.

3. **Use design system classes:**
   - Replace inline styles with `.card`, `.tbl`, `.btn`, `.msg-err`, `.msg-info`
   - Use `<Bdg>` for status badges
   - Use `<ConfirmDialog>` for deny confirmation

4. **Add workspace context:**
   - Show workspace badge on each approval card
   - Group approvals by workspace if multiple

5. **Improve polling UX:**
   - Add a subtle "Live" indicator (pulsing dot) when auto-polling is active
   - Add a manual "Refresh" button
   - Show last-updated timestamp

6. **Replace `alert()` with inline errors:**
   - Use `.msg-err` for error messages
   - Add a toast/notification for success feedback after approve/deny

**Acceptance Criteria:**

- [ ] Page uses `<PageHead prefix="sys.16" title="Approval Queue" />`
- [ ] Page uses `api.approvals.*` module (no raw `fetch`)
- [ ] Page uses `.card`, `.tbl`, `.btn` classes (no inline styles)
- [ ] Errors shown via `.msg-err` (no `alert()`)
- [ ] Workspace badge shown on each approval
- [ ] Polling indicator visible
- [ ] Success feedback after approve/deny
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: page loads, approve/deny works, no console errors

---

### UX-5702: Rewrite PolicyPage error handling

**Priority:** P0
**Type:** Bug Fix
**Effort:** S (2h)
**Files:**

- `apps/dashboard/src/pages/PolicyPage.tsx` — fix error handling and UX

**Description:**

The PolicyPage (score 3/5) uses `alert()` for all errors — the worst UX pattern in the dashboard. It also uses `document.getElementById()` in event handlers (anti-pattern) and has no loading/empty states.

Fixes (building on the Sprint 56 fix that replaced raw `fetch` with `api` module):

1. **Replace all `alert()` with inline errors:**

   ```tsx
   const [error, setError] = useState("");

   const savePolicy = async (policy: Partial<PolicyRule>) => {
     setError("");
     try {
       // ... api call ...
       setEditing(null);
     } catch (e) {
       setError(String(e));
     }
   };
   ```

   Render: `{error && <div className="msg-err">{error}</div>}`

2. **Remove `document.getElementById()`:**
   - Replace with React controlled input + state
   - The test tool input should use `useState` for the tool name

3. **Add `<PageHead>`:**

   ```tsx
   <PageHead prefix="sys.16" title="Policy Editor" />
   ```

4. **Add empty state:**

   ```tsx
   {policies.length === 0 && (
     <div className="card" style={{ textAlign: "center", padding: "2rem" }}>
       <p style={{ color: "var(--t3)" }}>No policies defined.</p>
       <button className="btn" onClick={() => setEditing({...})}>
         + New Policy
       </button>
     </div>
   )}
   ```

5. **Add loading state:**

   ```tsx
   const [loading, setLoading] = useState(true);
   // In useEffect: setLoading(true) before fetch, setLoading(false) in finally
   {
     loading && <div className="msg-info">Loading policies…</div>;
   }
   ```

6. **Fix modal overlay:**
   - Replace `rgba(0,0,0,0.5)` with `oklch(0% 0 0 / 0.65)` to match ProjectsPage

**Acceptance Criteria:**

- [ ] No `alert()` calls in PolicyPage
- [ ] No `document.getElementById()` calls
- [ ] `<PageHead>` added
- [ ] Empty state shown when no policies
- [ ] Loading state shown while fetching
- [ ] Errors shown via `.msg-err`
- [ ] Modal overlay uses `oklch` color
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: create/edit/delete/test policy works, errors shown inline

---

### UX-5703: Add PageHead to ApprovalQueue and Policy

**Priority:** P0
**Type:** Refactor
**Effort:** S (0.5h)
**Files:**

- `apps/dashboard/src/pages/ApprovalQueue.tsx` — add PageHead (if not done in UX-5701)
- `apps/dashboard/src/pages/PolicyPage.tsx` — add PageHead (if not done in UX-5702)

**Description:**

This ticket is a safety net — if UX-5701 and UX-5702 are executed correctly, PageHead will already be added. This ticket exists to verify and enforce the pattern.

If PageHead is already present in both pages after UX-5701/5702, this ticket is a no-op (just verification).

**Acceptance Criteria:**

- [ ] `ApprovalQueue.tsx` has `<PageHead prefix="sys.16" title="Approval Queue" />`
- [ ] `PolicyPage.tsx` has `<PageHead prefix="sys.16" title="Policy Editor" />`
- [ ] Both pages render the PageHead correctly in browser QA

---

### UX-5704: Standardize error reporting to .msg-err

**Priority:** P1
**Type:** Refactor
**Effort:** M (3h)
**Files:**

- `apps/dashboard/src/pages/SkillsPage.tsx` — replace `__termPush` with `.msg-err`
- `apps/dashboard/src/pages/ConversationsPage.tsx` — replace `__termPush` with `.msg-err`
- `apps/dashboard/src/pages/EventMemoryPage.tsx` — replace `__termPush` with `.msg-err`

**Description:**

3 pages send errors to `window.__termPush` which the user never sees. Replace all `__termPush` error calls with visible `.msg-err` inline messages.

For each page:

1. **Add error state:**

   ```tsx
   const [error, setError] = useState("");
   ```

2. **Replace `__termPush` calls:**

   ```tsx
   // OLD:
   .catch((e) => window.__termPush?.(String(e)));

   // NEW:
   .catch((e) => setError(String(e)));
   ```

3. **Render error:**

   ```tsx
   {
     error && (
       <div className="msg-err" style={{ marginTop: 8 }}>
         {error}
         <button onClick={() => setError("")} style={{ float: "right" }}>
           ×
         </button>
       </div>
     );
   }
   ```

4. **Clear error on new actions:**
   - Call `setError("")` at the start of each API call

**Acceptance Criteria:**

- [ ] No `__termPush` calls in SkillsPage, ConversationsPage, EventMemoryPage
- [ ] All errors shown via `.msg-err`
- [ ] Errors are dismissible (× button)
- [ ] Errors clear on new actions
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: trigger an error (e.g., stop API) and verify it's visible

---

### UX-5705: Add loading states to 6 pages

**Priority:** P1
**Type:** Feature
**Effort:** M (3h)
**Files:**

- `apps/dashboard/src/pages/WorkspacesPage.tsx` — add loading spinner
- `apps/dashboard/src/pages/ProvidersPage.tsx` — add loading spinner
- `apps/dashboard/src/pages/BackupPage.tsx` — add loading spinner on actions
- `apps/dashboard/src/pages/AuditPage.tsx` — add loading spinner
- `apps/dashboard/src/pages/SecurityPage.tsx` — add loading spinner on password change
- `apps/dashboard/src/pages/SettingsPage.tsx` — add loading spinner on save

**Description:**

6 pages have no loading indicator. Add loading states:

For each page:

1. **Add loading state:**

   ```tsx
   const [loading, setLoading] = useState(false);
   ```

2. **Set loading during API calls:**

   ```tsx
   setLoading(true);
   try {
     // ... api call ...
   } finally {
     setLoading(false);
   }
   ```

3. **Disable buttons and show spinner:**

   ```tsx
   <button className="btn" disabled={loading}>
     {loading ? "Loading…" : "Save"}
   </button>
   ```

4. **For list pages, add skeleton/loading row:**
   ```tsx
   {
     loading && <div className="msg-info">Loading workspaces…</div>;
   }
   ```

**Acceptance Criteria:**

- [ ] All 6 pages have loading state
- [ ] Buttons disabled during loading
- [ ] Loading indicator visible to user
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: loading states visible on slow network

---

### UX-5706: Auto-load Skills on mount

**Priority:** P1
**Type:** Bug Fix
**Effort:** S (1h)
**Files:**

- `apps/dashboard/src/pages/SkillsPage.tsx` — auto-load on mount

**Description:**

The Skills page requires a manual "Load Skills" button click. Every other page auto-loads on mount. Fix this inconsistency:

1. **Auto-load on mount:**

   ```tsx
   useEffect(() => {
     if (wsId) {
       setLoading(true);
       api.skills
         .list(wsId)
         .then((data) => setSkills(data.skills ?? []))
         .catch((e) => setError(String(e)))
         .finally(() => setLoading(false));
     }
   }, [wsId]);
   ```

2. **Remove the manual Load button** (or keep as a "Refresh" button)

3. **Use workspace from `useDashboardStore`** as fallback if no local selector

**Acceptance Criteria:**

- [ ] Skills auto-load on page mount
- [ ] No manual "Load" button required
- [ ] Loading state shown
- [ ] Errors shown via `.msg-err` (from UX-5704)
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: navigate to Skills page, skills load automatically

---

### UX-5707: Add password strength meter to Security

**Priority:** P2
**Type:** Feature
**Effort:** S (1.5h)
**Files:**

- `apps/dashboard/src/pages/SecurityPage.tsx` — add strength meter and show/hide toggle

**Description:**

The Security page has no password strength meter and no show/hide toggle. Add both:

1. **Add strength meter:**

   ```tsx
   function passwordStrength(pw: string): { score: number; label: string } {
     let score = 0;
     if (pw.length >= 8) score++;
     if (pw.length >= 12) score++;
     if (/[A-Z]/.test(pw)) score++;
     if (/[0-9]/.test(pw)) score++;
     if (/[^A-Za-z0-9]/.test(pw)) score++;
     const labels = ["Very Weak", "Weak", "Fair", "Good", "Strong"];
     return { score, label: labels[score] };
   }
   ```

2. **Render strength bar:**

   ```tsx
   {
     newPassword && (
       <div style={{ marginTop: 4 }}>
         <div style={{ height: 4, background: "var(--border)", borderRadius: 2 }}>
           <div
             style={{
               width: `${(strength.score / 5) * 100}%`,
               height: "100%",
               background:
                 strength.score >= 4
                   ? "var(--ok)"
                   : strength.score >= 2
                     ? "var(--warn)"
                     : "var(--err)",
               borderRadius: 2,
               transition: "width 0.2s",
             }}
           />
         </div>
         <span style={{ fontSize: "0.75rem", color: "var(--t3)" }}>{strength.label}</span>
       </div>
     );
   }
   ```

3. **Add show/hide toggle:**
   ```tsx
   const [showPassword, setShowPassword] = useState(false);
   <input type={showPassword ? "text" : "password"} ... />
   <button onClick={() => setShowPassword(!showPassword)}>
     {showPassword ? "Hide" : "Show"}
   </button>
   ```

**Acceptance Criteria:**

- [ ] Password strength meter visible while typing
- [ ] Strength bar changes color (red→yellow→green)
- [ ] Show/hide toggle works
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: type password, see strength change

---

### UX-5708: Add workspace dropdown to Backup

**Priority:** P2
**Type:** Bug Fix
**Effort:** S (1h)
**Files:**

- `apps/dashboard/src/pages/BackupPage.tsx` — replace text input with dropdown

**Description:**

The Backup page uses a plain text input for workspace selection. Every other page uses a dropdown populated from `api.workspaces.list()`. Fix this:

1. **Fetch workspaces on mount:**

   ```tsx
   const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
   useEffect(() => {
     api.workspaces
       .list()
       .then(setWorkspaces)
       .catch(() => {});
   }, []);
   ```

2. **Replace text input with select:**

   ```tsx
   // OLD:
   <input className="field" value={wsId} onChange={(e) => setWsId(e.target.value)} />

   // NEW:
   <select className="field" value={wsId} onChange={(e) => setWsId(e.target.value)}>
     <option value="">Select workspace…</option>
     {workspaces.map((w) => (
       <option key={w.id} value={w.id}>{w.name || w.id}</option>
     ))}
   </select>
   ```

3. **Use `usePersistedState` for wsId** (matching GraphPage, MemoryBrowser pattern)

**Acceptance Criteria:**

- [ ] Workspace dropdown replaces text input
- [ ] Dropdown populated from API
- [ ] Selected workspace persisted
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: select workspace, run backup

---

### UX-5709: Add restore confirmation to Backup

**Priority:** P2
**Type:** Feature
**Effort:** S (1h)
**Files:**

- `apps/dashboard/src/pages/BackupPage.tsx` — add ConfirmDialog for restore

**Description:**

"Restore Latest" executes immediately with no confirmation. This is dangerous. Add a confirmation dialog:

1. **Add confirmation state:**

   ```tsx
   const [showRestoreConfirm, setShowRestoreConfirm] = useState(false);
   ```

2. **Wrap restore button:**

   ```tsx
   <button className="btn" onClick={() => setShowRestoreConfirm(true)}>
     Restore Latest
   </button>

   <ConfirmDialog
     open={showRestoreConfirm}
     title="Restore Backup?"
     message="This will overwrite current data with the latest backup. This action cannot be undone."
     confirmLabel="Restore"
     onConfirm={async () => {
       setShowRestoreConfirm(false);
       await doRestore();
     }}
     onCancel={() => setShowRestoreConfirm(false)}
   />
   ```

3. **Add loading state on restore** (from UX-5705)

**Acceptance Criteria:**

- [ ] Restore shows confirmation dialog
- [ ] Dialog warns about data overwrite
- [ ] Restore only executes on confirm
- [ ] Loading state shown during restore
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: click Restore, see dialog, confirm, restore executes

---

### UX-5710: Add ARIA labels to icon-only buttons

**Priority:** P2
**Type:** Feature
**Effort:** M (2.5h)
**Files:**

- `apps/dashboard/src/pages/MemoryBrowserPage.tsx` — add aria-label to delete buttons
- `apps/dashboard/src/pages/ConversationsPage.tsx` — add aria-label to delete/view buttons
- `apps/dashboard/src/pages/KnowledgePage.tsx` — add aria-label to delete buttons
- `apps/dashboard/src/pages/PolicyPage.tsx` — add aria-label to edit/delete buttons
- `apps/dashboard/src/pages/WorkspacesPage.tsx` — add aria-label to delete buttons
- `apps/dashboard/src/pages/ProvidersPage.tsx` — add aria-label to delete/test buttons
- `apps/dashboard/src/pages/SubagentsPage.tsx` — add aria-label to action buttons

**Description:**

Many buttons use only an emoji (🗑️, ✏️, 👁️) with no text label. Screen readers can't identify these actions. Add `aria-label` to all icon-only buttons:

```tsx
// OLD:
<button onClick={handleDelete}>🗑️</button>

// NEW:
<button onClick={handleDelete} aria-label="Delete memory episode">🗑️</button>
```

For each page, audit all `<button>` elements and add `aria-label` where the button has no visible text (only emoji/icon).

**Acceptance Criteria:**

- [ ] All icon-only buttons have `aria-label`
- [ ] Labels are descriptive (e.g., "Delete workspace", not just "Delete")
- [ ] No duplicate labels on the same page
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: inspect with accessibility tools

---

### UX-5711: Add focus trapping to modals

**Priority:** P2
**Type:** Feature
**Effort:** M (3h)
**Files:**

- `apps/dashboard/src/molecules/ConfirmDialog.tsx` — add focus trap
- `apps/dashboard/src/pages/ProjectsPage.tsx` — add focus trap to discover modal
- `apps/dashboard/src/pages/ConversationsPage.tsx` — add focus trap to messages panel
- `apps/dashboard/src/pages/KnowledgePage.tsx` — add focus trap to fact viewer
- `apps/dashboard/src/pages/PolicyPage.tsx` — add focus trap to edit modal
- `apps/dashboard/src/pages/EventMemoryPage.tsx` — add focus trap to JSON modal

**Description:**

Modals don't trap focus — keyboard users can Tab out of the modal to background elements. Add focus trapping:

1. **Create a `useFocusTrap` hook** (or use a library):

   ```tsx
   // apps/dashboard/src/hooks/useFocusTrap.ts
   import { useEffect, type RefObject } from "react";

   export function useFocusTrap(ref: RefObject<HTMLElement>, open: boolean) {
     useEffect(() => {
       if (!open || !ref.current) return;
       const el = ref.current;
       const focusable = el.querySelectorAll<HTMLElement>(
         'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
       );
       if (focusable.length === 0) return;
       const first = focusable[0];
       const last = focusable[focusable.length - 1];
       first.focus();

       const handler = (e: KeyboardEvent) => {
         if (e.key !== "Tab") return;
         if (e.shiftKey && document.activeElement === first) {
           e.preventDefault();
           last.focus();
         } else if (!e.shiftKey && document.activeElement === last) {
           e.preventDefault();
           first.focus();
         }
       };
       el.addEventListener("keydown", handler);
       return () => el.removeEventListener("keydown", handler);
     }, [ref, open]);
   }
   ```

2. **Add `aria-modal="true"` and `role="dialog"`** to all modal containers

3. **Add Escape key handler** to close modals

**Acceptance Criteria:**

- [ ] `useFocusTrap` hook created
- [ ] All 6 modals use focus trap
- [ ] All modals have `role="dialog"` and `aria-modal="true"`
- [ ] Escape key closes modals
- [ ] Focus returns to trigger button on close
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: Tab through modal, focus stays trapped

---

### UX-5712: Standardize workspace selector pattern

**Priority:** P3
**Type:** Refactor
**Effort:** L (5h)
**Files:**

- `apps/dashboard/src/hooks/useWorkspaceSelector.ts` — new shared hook
- `apps/dashboard/src/pages/ProjectsPage.tsx` — use shared hook
- `apps/dashboard/src/pages/SkillsPage.tsx` — use shared hook
- `apps/dashboard/src/pages/OverviewPage.tsx` — use shared hook
- `apps/dashboard/src/pages/MemoryBrowserPage.tsx` — use shared hook
- `apps/dashboard/src/pages/EventMemoryPage.tsx` — use shared hook
- `apps/dashboard/src/pages/ConversationsPage.tsx` — use shared hook
- `apps/dashboard/src/pages/GraphPage.tsx` — use shared hook
- `apps/dashboard/src/pages/KnowledgePage.tsx` — use shared hook
- `apps/dashboard/src/pages/ContextPackPage.tsx` — use shared hook
- `apps/dashboard/src/pages/TechStackPage.tsx` — use shared hook
- `apps/dashboard/src/pages/BackupPage.tsx` — use shared hook (from UX-5708)

**Description:**

Some pages use `useDashboardStore` current workspace, others have their own dropdown. This creates confusion. Create a shared hook:

1. **Create `useWorkspaceSelector` hook:**

   ```tsx
   // apps/dashboard/src/hooks/useWorkspaceSelector.ts
   import { useEffect, useState } from "react";
   import { api } from "../api";
   import { usePersistedState } from "./usePersistedState";
   import type { Workspace } from "../types";

   export function useWorkspaceSelector(storageKey: string) {
     const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
     const [wsId, setWsId] = usePersistedState(storageKey, "");

     useEffect(() => {
       api.workspaces
         .list()
         .then((ws) => {
           setWorkspaces(ws);
           setWsId((cur) => (cur && ws.some((w) => w.id === cur) ? cur : (ws[0]?.id ?? "")));
         })
         .catch(() => {});
     }, [setWsId]);

     return { workspaces, wsId, setWsId };
   }
   ```

2. **Refactor all pages to use the shared hook:**

   ```tsx
   // OLD (per-page implementation):
   const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
   const [wsId, setWsId] = usePersistedState("brainiak:graph:wsId", "");
   useEffect(() => {
     /* fetch workspaces */
   }, []);

   // NEW:
   const { workspaces, wsId, setWsId } = useWorkspaceSelector("brainiak:graph:wsId");
   ```

3. **Keep the persisted storage key per-page** (so each page remembers its selection)

**Acceptance Criteria:**

- [ ] `useWorkspaceSelector` hook created
- [ ] All 11 pages refactored to use the hook
- [ ] No duplicate workspace-fetching logic
- [ ] Each page persists its own workspace selection
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: workspace selection works on all pages

---

### UX-5713: Add pagination to Audit/Events/Conversations

**Priority:** P3
**Type:** Feature
**Effort:** M (3h)
**Files:**

- `apps/dashboard/src/atoms/Pagination.tsx` — new shared component
- `apps/dashboard/src/pages/AuditPage.tsx` — add pagination
- `apps/dashboard/src/pages/EventMemoryPage.tsx` — add pagination
- `apps/dashboard/src/pages/ConversationsPage.tsx` — add pagination

**Description:**

Only KnowledgePage has pagination. Audit, Events, and Conversations show all results, which could cause performance issues with large datasets.

1. **Create a shared `Pagination` component:**

   ```tsx
   // apps/dashboard/src/atoms/Pagination.tsx
   interface PaginationProps {
     page: number;
     totalPages: number;
     onPageChange: (page: number) => void;
   }

   export function Pagination({ page, totalPages, onPageChange }: PaginationProps) {
     if (totalPages <= 1) return null;
     return (
       <div style={{ display: "flex", gap: 8, justifyContent: "center", marginTop: 16 }}>
         <button className="btn" disabled={page === 1} onClick={() => onPageChange(page - 1)}>
           ← Prev
         </button>
         <span style={{ padding: "6px 12px", color: "var(--t3)" }}>
           Page {page} of {totalPages}
         </span>
         <button
           className="btn"
           disabled={page === totalPages}
           onClick={() => onPageChange(page + 1)}
         >
           Next →
         </button>
       </div>
     );
   }
   ```

2. **Add pagination state to each page:**

   ```tsx
   const [page, setPage] = useState(1);
   const pageSize = 50;
   const totalPages = Math.ceil(data.length / pageSize);
   const pagedData = data.slice((page - 1) * pageSize, page * pageSize);
   ```

3. **Render pagination at the bottom of each list**

**Acceptance Criteria:**

- [ ] `Pagination` component created
- [ ] AuditPage paginates (50 per page)
- [ ] EventMemoryPage paginates (50 per page)
- [ ] ConversationsPage paginates (50 per page)
- [ ] Page state resets when filters change
- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] Browser QA: navigate pages, verify pagination works

---

## 4. Scorecard / Metrics

| Metric                                 | Before | Target |
| -------------------------------------- | ------ | ------ |
| Average page UX score                  | 3.9/5  | 4.5/5  |
| Pages with score < 4                   | 6      | 0      |
| Pages using `alert()`                  | 2      | 0      |
| Pages using `__termPush` for errors    | 3      | 0      |
| Pages without loading states           | 6      | 0      |
| Pages without `<PageHead>`             | 2      | 0      |
| Icon-only buttons without `aria-label` | ~15    | 0      |
| Modals without focus trap              | 6      | 0      |
| Pages without pagination (large lists) | 3      | 0      |
| Total dashboard tests                  | 57     | 65+    |

---

## 5. Acceptance Criteria

### Per-Ticket

- [ ] UX-5701: ApprovalQueue rewritten with design system
- [ ] UX-5702: PolicyPage errors use `.msg-err`, no `alert()`
- [ ] UX-5703: PageHead on ApprovalQueue and Policy
- [ ] UX-5704: All errors use `.msg-err` (no `__termPush`)
- [ ] UX-5705: Loading states on all 6 pages
- [ ] UX-5706: Skills auto-load on mount
- [ ] UX-5707: Password strength meter on Security
- [ ] UX-5708: Workspace dropdown on Backup
- [ ] UX-5709: Restore confirmation on Backup
- [ ] UX-5710: ARIA labels on all icon-only buttons
- [ ] UX-5711: Focus trapping on all modals
- [ ] UX-5712: Shared workspace selector hook
- [ ] UX-5713: Pagination on Audit/Events/Conversations

### Cross-Cutting

- [ ] `tsc --noEmit` passes
- [ ] `biome check` passes
- [ ] `vitest run` passes (57+ tests)
- [ ] `cargo check --workspace` passes
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] Health check script passes: `pwsh -File scripts/health-check.ps1`
- [ ] Browser QA: all 20 pages tested, no console errors
- [ ] No `alert()` calls in dashboard source
- [ ] No `__termPush` error calls in dashboard source
- [ ] No `document.getElementById()` in dashboard source

---

## 6. Definition of Done

- [ ] All P0 tickets (UX-5701, UX-5702, UX-5703) completed and verified
- [ ] All P1 tickets (UX-5704, UX-5705, UX-5706) completed and verified
- [ ] All P2 tickets (UX-5707, UX-5708, UX-5709, UX-5710, UX-5711) completed and verified
- [ ] P3 tickets (UX-5712, UX-5713) completed if time permits
- [ ] Health check passes before every commit
- [ ] One commit per ticket with Conventional Commits format
- [ ] Browser QA performed on all modified pages
- [ ] No regressions on existing pages
- [ ] Sprint plan status updated to ✅ Complete

---

## 7. Execution Order

### Wave 1 (P0 — Critical, Sequential)

1. UX-5701: Rewrite ApprovalQueue (4h)
2. UX-5702: Rewrite PolicyPage errors (2h)
3. UX-5703: Verify PageHead (0.5h — may be no-op)

### Wave 2 (P1 — Important, Parallelizable)

4. UX-5704: Standardize error reporting (3h) — SkillsPage, ConversationsPage, EventMemoryPage
5. UX-5705: Add loading states (3h) — 6 different pages
6. UX-5706: Auto-load Skills (1h) — depends on UX-5704 for SkillsPage

### Wave 3 (P2 — Should-have, Parallelizable)

7. UX-5707: Password strength meter (1.5h) — SecurityPage
8. UX-5708: Workspace dropdown (1h) — BackupPage
9. UX-5709: Restore confirmation (1h) — BackupPage (after UX-5708)
10. UX-5710: ARIA labels (2.5h) — 7 pages
11. UX-5711: Focus trapping (3h) — 6 modals

### Wave 4 (P3 — Nice-to-have, if time permits)

12. UX-5712: Standardize workspace selector (5h) — 11 pages
13. UX-5713: Add pagination (3h) — 3 pages

**Total estimated effort:** ~35h (4-5 days)

---

## 8. Dependencies

```
UX-5701 (ApprovalQueue rewrite) ──┐
UX-5702 (PolicyPage errors) ──────┤── UX-5703 (verify PageHead)
                                  │
UX-5704 (error reporting) ──────── UX-5706 (Skills auto-load)
                                  │
UX-5708 (Backup dropdown) ─────── UX-5709 (restore confirm)
                                  │
UX-5712 (workspace selector) ──── depends on UX-5708 being done first
```

**Parallelizable groups:**

- Group A: UX-5701, UX-5702 (different files, parallel)
- Group B: UX-5704, UX-5705, UX-5707 (different files, parallel)
- Group C: UX-5710, UX-5711 (different files, parallel)

---

## 9. What Was Deferred

The following items from the UX report are NOT included in this sprint (deferred to post-beta):

- **Responsive design** — sidebar/layout adaptation for mobile/tablet (large effort, not needed for desktop beta)
- **Dark mode toggle in Settings** — currently hardcoded to dark (low priority for beta)
- **WebSocket/SSE for real-time updates** — ApprovalQueue polling is acceptable for beta
- **Keyboard shortcuts** (A for approve, D for deny) — nice-to-have, not blocking
- **Undo/redo for destructive actions** — complex, post-beta
- **Internationalization (i18n)** — post-beta

