# Migration Plan Review & Audit

**Date:** September 25, 2026
**Scope:** shadcn/Tailwind UI migration (S92–S96) plus the transition work tracked in
`docs/transition-status-2026-09-24.md`
**Method:** sprint records, commit history, source inspection, browser
verification at 1440x900 and 390x844, health-check evidence.

---

## 1. Verdict

The migration is **substantially complete and materially better than the state
it replaced**. The single styling system landed, the inline-style backlog was
reduced from 659 to 22 allowlisted exceptions, i18n went from non-functional to
working in three languages, and the mobile shell was genuinely repaired.

However, the review found **one real functional regression** (legacy route
redirects are dead code) and **one documentation inconsistency** that make the
current "complete" claims overstated in two places. Neither is a styling
problem; both are correctness and truthfulness problems.

**Overall migration score: 4/5 conditions met.**

---

## 2. Planned vs Delivered

| Sprint | Plan | Delivered | Status |
|---|---|---|---|
| S92 | Tailwind v4 + shadcn CLI + OKLCH token map + 16 primitives | `a984f35` — foundation, dual-mode tokens, parity page | ✅ Verified |
| S93 | 9 leaf primitives → shadcn delegates + gallery baseline | `3c9d743` — delegates + `/dev/gallery` + screenshots | ✅ Verified |
| S94 | All surfaces migrated, plugin UI platform | `c99fc68` — 633/659 blocks, `S94-010` platform | ✅ Verified (S94-009 moved to S96) |
| S95 | Shell + command UX + cleanup | `4a66c0d`, `acd33d7`, `02c14f8`, `1d0b7bd` | ✅ Verified |
| S96 | Retire legacy CSS + enable preflight | `76bd311` — 529 class sites, CSS deleted, preflight on | ✅ Verified |
| S89-001 | i18n pt/en/es + a11y | `f24f379` — i18n fixed, contrast script | ✅ Verified |
| Impeccable audit fixes | Shell + Settings remediation | `693ada3` — mobile Sheet, labels, i18n | ✅ Verified |

### Migration metrics

| Metric | Before | After | Evidence |
|---|---:|---:|---|
| Inline-style blocks | 659 | 22 allowed | `scripts/inline-style-baseline.json` |
| Legacy CSS class call sites | ~530 | 0 | `docs/legacy-css-retirement.md`, grep |
| Hardcoded hex outside tokens | present | 0 | S95-003 audit |
| i18n functional | No (`resources: {}`) | Yes (3 languages) | `src/i18n/index.ts` |
| Routes with redirects | 0 | 9 declared | `App.tsx` |
| Dashboard tests | 91 | 108 | health check |
| Rust tests | 1738 | 1738 | health check |

---

## 3. Critical Finding (new)

### [P0] Legacy route redirects never execute

The nine consolidation redirects declared for the S91/P7 contract are **dead
code**. Each legacy route is declared **twice** in `App.tsx`: once rendering the
original page, and later as a `<Navigate>` redirect. React Router matches the
**first** declaration, so the redirect is unreachable.

**Evidence (browser-verified):**

| Requested | Expected | Actual |
|---|---|---|
| `/providers` | redirect → `/models` | renders **Model Providers** |
| `/backup` | redirect → `/audit` | renders **Backup** |
| Sidebar click to Model Providers | stay on `/models` | header shows "Model Providers" |

**Affected routes:** `/providers`, `/context-pack`, `/event-memory`,
`/knowledge`, `/tech-stack`, `/approval-queue`, `/backup`, `/security`,
`/gateway-metrics`.

**Why it matters:** the navigation is incoherent. The sidebar presents 16
entries but many are unreachable in practice, and the audit's "9 routes maximum"
end-state is not true. Users can still reach the pre-consolidation pages, so the
intended IA was never enforced.

**Fix:** declare each legacy path exactly once as a `<Navigate>`, and remove the
duplicate page route (or gate it behind a dev flag). Then re-run the navigation
test.

---

## 4. Documentation Inconsistencies

### [P1] `S94` sprint record contradicts the overview

`S94-009` is marked **✅ Complete in S96** in the sprint file, but the S94
sprint header still reads `🔄 Active — 610/659 blocks converted (93%)`. The
overview correctly says S94 is complete. Two documents disagree about the same
sprint.

**Fix:** set the S94 header Status to ✅ Complete with the S96 completion commit.

### [P2] `transition-status-2026-09-24.md` references a stale baseline

The document says "25 dynamic/canvas inline-style exceptions remain", but the
ratchet was later lowered to **22** in `693ada3`. The number is now wrong.

**Fix:** update the count, or state that the source of truth is
`scripts/inline-style-baseline.json`.

---

## 5. Remaining Scope (accurately stated)

### 5.1 Anti-patterns still present (impeccable rules)

| Pattern | Banned by impeccable | Status |
|---|---|---|
| Side-stripe borders (>1px colored `border-left`) | Yes | **Still present** in `KnowledgePage` (`borderLeft: 3px solid`), `SubagentsPage` (`borderBottom: 2px solid`) |
| Decorative blur/glass | Yes (as default) | Reduced in shell, `backdrop-blur` remains in some panels |
| Nested/identical card stacks | Yes | Settings improved to sections; other pages not audited |

These were **not** part of the S92–S96 tickets, so they are new findings, not
regressions. They keep the dashboard below "distinctive" on the anti-patterns
axis.

### 5.2 Product gaps (unchanged, not transition blockers)

1. Persistent session working set (in-memory on restart).
2. Harness adapter still a stub path.
3. Turn lifecycle events for checkpoints/branch/queue.
4. Autopilot runtime budget accounting.

### 5.3 Deferred / blocked

- **B-3** routing decision + persisted `WorkspacePolicy`.
- **Additional training heads** (`needs_memory`, `needs_repo_search`,
  `needs_vision`) need real source paths.
- **S75** needs a clean Windows machine + NPU/GPU evidence.
- **S89-002..005** needs the private `brainiak-official-plugins` repo.
- **S90** depends on S89 + the API boundary refactor.

### 5.4 Test coverage gaps

- No test asserts the route consolidation behavior. That is exactly why the
  dead-redirect regression went unnoticed.
- S94 only has automated coverage for inline-style count, not for visual
  regressions beyond the committed gallery baseline.

---

## 6. What Works Well

- **One styling system** with an enforced guard and a ratcheting baseline. This
  is the strongest structural outcome: the rule is machine-checked, not
  convention.
- **The codemod has a parser safety net**, which is why 529 class conversions
  landed without syntax breakage.
- **Token architecture is coherent**: OKLCH Hermes tokens map 1:1 onto shadcn
  variables and both themes are verified programmatically (28/28 contrast pairs).
- **Mobile shell repair is real**, browser-verified at 390px: nav collapses into
  a 40px-trigger Sheet, main content has no horizontal overflow.
- **i18n is now functional** rather than decorative; the previous state returned
  translation keys instead of strings.
- **Every commit was gated** by a full health check; no unverified delivery.

---

## 7. Recommended Actions

| Priority | Action | Rationale |
|---|---|---|
| **P0** | Fix duplicate route declarations so the 9 redirects execute | Restores the intended IA; current behavior is incoherent |
| **P0** | Add a route-consolidation test | Prevents the regression class from recurring |
| **P1** | Correct the S94 sprint header status | Documentation must match the overview |
| **P1** | Update the stale inline-style count in transition status | Avoids two sources of truth |
| **P2** | Remove side-stripe borders in Knowledge/Subagents | impeccable absolute ban |
| **P2** | Distill the remaining card stacks on non-Settings pages | Anti-pattern reduction |
| **P3** | Add visual regression coverage beyond the gallery | Protect the migration |

---

## 8. Honest Completion Statement

**Complete and verified:** the styling migration (S92–S96), i18n (S89-001), the
training-label fixes (B-1/B-2/B-4), the dependency security fixes, and the
shell/Settings remediation from the impeccable audit.

**Not complete:** the route-consolidation contract (dead redirects), the
remaining impeccable anti-patterns outside Settings, the four product gaps, and
everything listed as blocked or deferred.

The migration succeeded at its core objective: the dashboard now has one
enforced styling path instead of a CSS-string system in coexistence. What
remains is correctness cleanup and product depth, not migration debt.
