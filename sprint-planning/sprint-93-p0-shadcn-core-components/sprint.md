# Sprint 93 — shadcn Core Components: Replace the 8 Primitives

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | shadcn Core Components: Replace the 8 Primitives   |
| **Sprint Goal**       | The 8 leaf primitives (Button, Badge, PageHead, Pagination, EmptyState, Icon, ConfirmDialog, Alert) are shadcn-backed with the same public APIs, and every page consumes them via compatibility re-exports — zero visual regression. |
| **Duration Estimate** | ~1.5 weeks                                         |
| **Priority**          | P0                                                 |
| **Sprint Type**       | Feature                                            |
| **Primary Owner**     | Brainiak core                                      |
| **Source**            | [audit visual-audit-orb-hermes](../../audits/visual-audit-orb-hermes-2026-09-16.md) §17.3, inventory in [sprint-92](../sprint-92-p0-shadcn-foundation/sprint.md) |
| **Depends On**        | Sprint 92                                          |
| **Status**            | ✅ Complete (main, 2026-09-23)                     |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

With the foundation in place, the local leaf components are swapped for shadcn
implementations. Strategy: each existing atom/molecule keeps its file path and
public props (drop-in), its body delegates to the shadcn primitive, and page
imports stay untouched. This caps the blast radius — pages migrate in S94
without import churn. Existing tests are updated in place to assert on rendered
semantics, not CSS classes.

Out of scope: page-level inline-style conversion, shell organisms (Sidebar,
TopBar, palette, terminal) — those are S95.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S93-001 — Compatibility layer: re-export shims

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-001                   |
| **Title**            | Compatibility re-export shims for atoms/molecules |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Drop-in strategy — pages must not change imports in S93 |
| **Status**           | ✅ Complete                |

#### Context

Every page imports `../atoms/Button`, `../atoms/Bdg`, etc. If bodies are
replaced in place, pages need zero edits. A thin re-export shim is only needed
where the file moves.

#### Acceptance Criteria

- [ ] `atoms/*` and `molecules/*` file paths unchanged; bodies delegate to `components/ui/*`
- [ ] No page file modified in this sprint (verified by `git diff --stat` touching only atoms/molecules/components)
- [ ] `cn` util usage documented in the first rewritten component as the pattern for the rest
- [ ] Run the health check command successfully.

### S93-002 — Button → ui/button

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-002                   |
| **Title**            | Button delegates to shadcn Button (variant map) |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory row 1: primary→default, ghost→ghost, danger→destructive |
| **Status**           | ✅ Complete                |

#### Context

`Button` is the highest-traffic component (584 legacy `.btn` classNames across
pages will migrate to it in S94). Its public API
(`variant: primary|ghost|danger`, `size: sm|md`) must be preserved while the
rendered element becomes the shadcn `Button` with cva variants.

#### Acceptance Criteria

- [ ] `atoms/Button.tsx` renders `components/ui/button` internally; props API unchanged
- [ ] Variant map documented in-file: `primary→default`, `ghost→ghost`, `danger→destructive`; `sm→size="sm"`
- [ ] `Button.test.tsx` updated: asserts variant class of the shadcn output (not `.btn`)
- [ ] All pages still render buttons correctly (spot check: `/overview`, `/policy`, `/workspaces`)
- [ ] Run the health check command successfully.

### S93-003 — Badge → ui/badge

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-003                   |
| **Title**            | Badge (Bdg) delegates to shadcn Badge |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory row 2: used in 20 pages |
| **Status**           | ✅ Complete                |

#### Context

`Bdg` renders status chips with tone variants across 20 pages. The shadcn
Badge covers default/secondary/destructive/outline; tones map to those plus a
`gold` variant added to the copied `badge.tsx`.

#### Acceptance Criteria

- [ ] `atoms/Bdg.tsx` delegates to `components/ui/badge`; tone prop API unchanged
- [ ] `gold` variant added to the copied `badge.tsx` (matches `--gold` token)
- [ ] Visual spot check on 3 tone-heavy pages (`/audit`, `/event-memory`, `/providers`) shows no regression
- [ ] Run the health check command successfully.

### S93-004 — PageHead → ui/separator + tokens

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-004                   |
| **Title**            | PageHead rebuilt on shadcn Separator + typography tokens |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory row 3: used in all 24 pages |
| **Status**           | ✅ Complete                |

#### Context

`PageHead` (prefix + title + separator line) is on every page. Rebuilding it on
`ui/separator` + Tailwind typography standardizes spacing across the app, and
because it is one component, 24 pages upgrade simultaneously.

#### Acceptance Criteria

- [ ] `atoms/PageHead.tsx` uses `components/ui/separator` + Tailwind classes; props API unchanged
- [ ] `PageHead.test.tsx` passes with updated assertions (renders prefix + title)
- [ ] Visual spot check on 3 pages with different prefix lengths shows consistent spacing
- [ ] Run the health check command successfully.

### S93-005 — Pagination → ui/button + ui/select

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-005                   |
| **Title**            | Pagination rebuilt on shadcn primitives |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory row 4: used in 4 pages |
| **Status**           | ✅ Complete                |

#### Context

Custom pagination (prev/next + page count) is replaced by shadcn Buttons and a
Select for page size, keeping the exact same props so the 4 consumer pages do
not change.

#### Acceptance Criteria

- [ ] `atoms/Pagination.tsx` props API unchanged; internals use `ui/button` + `ui/select`
- [ ] All 4 consumer pages (Audit, Conversations, EventMemory, Knowledge) paginate correctly
- [ ] Keyboard navigation works (Tab order, Enter on controls)
- [ ] Run the health check command successfully.

### S93-006 — EmptyState → ui/card wrapper

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-006                   |
| **Title**            | EmptyState rebuilt on shadcn Card |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory row 5; also required by chat empty states |
| **Status**           | ✅ Complete                |

#### Context

`EmptyState` (icon + message + optional action) becomes a thin wrapper over
`ui/card`, matching the audit's "every empty state has an action" rule. Chat
home will reuse it in S94-008.

#### Acceptance Criteria

- [ ] `atoms/EmptyState.tsx` wraps `ui/card`; props API unchanged
- [ ] Knowledge page empty state renders identically
- [ ] Run the health check command successfully.

### S93-007 — Icon → lucide-react

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-007                   |
| **Title**            | Icon replaced by lucide-react via name map |
| **Priority**         | P1                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Inventory row 6: ~30 usages; shadcn convention is lucide |
| **Status**           | ✅ Complete                |

#### Context

The custom `Icon` component maps string names to inline SVG paths. lucide-react
(bundle-installed with tree shaking) replaces it; a name map keeps the string
prop API for the S94 migration, and direct lucide imports become the pattern
for new code.

#### Acceptance Criteria

- [ ] `atoms/Icon.tsx` maps existing names to lucide equivalents; props API unchanged
- [ ] `Icon.test.tsx` updated and passing
- [ ] `lucide-react` added to dependencies; bundle impact noted (tree-shaken)
- [ ] Run the health check command successfully.

### S93-008 — ConfirmDialog → ui/dialog

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-008                   |
| **Title**            | ConfirmDialog replaced by shadcn Dialog |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Inventory row 8: used in 10 pages; gains Radix a11y for free |
| **Status**           | ✅ Complete                |

#### Context

The hand-rolled modal (focus trap, Escape, confirm/cancel) is exactly what
Radix Dialog provides with better a11y (aria-modal, initial focus, focus
restore). The 10 consumer pages keep the same props.

#### Acceptance Criteria

- [ ] `molecules/ConfirmDialog.tsx` renders `components/ui/dialog`; props API unchanged
- [ ] Escape-to-cancel, focus trap, and focus restore verified (Radix behavior)
- [ ] Danger/warning variants preserved via button variant mapping
- [ ] Spot check destructive flow on `/backup` (delete workspace confirm) works
- [ ] Run the health check command successfully.

### S93-009 — Alert (AuthWarningBanner) → ui/alert

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-009                   |
| **Title**            | AuthWarningBanner on shadcn Alert |
| **Priority**         | P2                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory row 10 |
| **Status**           | ✅ Complete                |

#### Context

Small, isolated molecule — cheap to convert early, establishes the Alert
primitive for error banners everywhere.

#### Acceptance Criteria

- [ ] `molecules/AuthWarningBanner.tsx` uses `components/ui/alert` (destructive variant)
- [ ] Banner still appears only when auth is misconfigured (manual check)
- [ ] Run the health check command successfully.

### S93-010 — Visual regression harness for primitives

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S93-010                   |
| **Title**            | Storybook-style primitive gallery + screenshot baseline |
| **Priority**         | P1                        |
| **Type**             | Test                      |
| **Estimated Effort** | M                         |
| **Source Finding**   | Audit §6.6 — regressions found visually, not by tests |
| **Status**           | ✅ Complete                |

#### Context

S93 rewrites the visual layer; vitest only covers semantics. A `/dev/gallery`
route (dev-only) renders every primitive in both themes and both states, giving
a single URL to eyeball before/after each PR of S94/S95.

#### Acceptance Criteria

- [ ] `/dev/gallery` renders all 16 primitives × (light, dark) × (default, hover, disabled where applicable)
- [ ] Screenshots of the gallery committed under `audits/gallery-baseline/` as the S94 comparison base
- [ ] Route excluded from production build (lazy, dev-only import)
- [ ] Run the health check command successfully.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-93): shadcn core components — 9 primitives replaced, gallery baseline"

- S93-001: Compatibility re-export shims (drop-in strategy)
- S93-002: Button delegates to shadcn Button (inventory row 1)
- S93-003: Badge delegates to shadcn Badge (inventory row 2)
- S93-004: PageHead rebuilt on Separator + tokens (inventory row 3)
- S93-005: Pagination rebuilt on shadcn primitives (inventory row 4)
- S93-006: EmptyState rebuilt on Card (inventory row 5)
- S93-007: Icon replaced by lucide-react (inventory row 6)
- S93-008: ConfirmDialog replaced by Dialog (inventory row 8)
- S93-009: AuthWarningBanner on Alert (inventory row 10)
- S93-010: Primitive gallery + screenshot baseline (audit §6.6)
```
