# Sprint 92 — shadcn Foundation: Tailwind, Tokens, CLI

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | shadcn Foundation: Tailwind, Tokens, CLI           |
| **Sprint Goal**       | Tailwind v4 + shadcn CLI fully operational in apps/dashboard with OKLCH design tokens mapped to the shadcn theme, proven by rendered sample components. |
| **Duration Estimate** | ~1 week                                            |
| **Priority**          | P0                                                 |
| **Sprint Type**       | Feature                                            |
| **Primary Owner**     | Brainiak core                                      |
| **Source**            | [audit visual-audit-orb-hermes](../../audits/visual-audit-orb-hermes-2026-09-16.md) §17.4, migration assessment 2026-09-22 |
| **Depends On**        | None (front of queue; S89/S90/S75 deferred behind this) |
| **Status**            | ✅ Complete (main, 2026-09-22)                     |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

The dashboard uses zero UI libraries — 16 hand-written components, 726 inline
`style={{}}` blocks, 584 `className` usages on CSS-string classes, 26 OKLCH
tokens in `main.tsx`. shadcn/ui (Radix-based, copy-in components) requires
Tailwind. This sprint installs the foundation: Tailwind v4, shadcn CLI, theme
mapping from the existing Hermes OKLCH tokens, and a smoke-proof page. No
existing page changes visually yet — the legacy CSS string keeps working in
parallel.

Out of scope: converting any real page or replacing any existing component.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S92-001 — Install Tailwind v4 + shadcn CLI scaffolding

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S92-001                   |
| **Title**            | Tailwind v4 + shadcn CLI scaffolding |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Migration assessment 2026-09-22 (726 inline styles, 0 UI lib) |
| **Status**           | ✅ Complete                                        |

#### Context

`apps/dashboard` has no Tailwind, no `tailwind.config`, no `components.json`.
shadcn components are copied into the repo by CLI and styled with Tailwind
utilities, so both must be installed and configured before any component lands.

#### Acceptance Criteria

- [ ] `tailwindcss` v4 (+ `@tailwindcss/vite` plugin) installed and wired in `vite.config.ts`; token definitions structured so they can be exported as a shareable preset for plugin views (consumed by S94-010)
- [ ] `components.json` (shadcn) present with `src/components/ui` alias, `cva` + `clsx` + `tailwind-merge` (`cn` util at `src/lib/utils.ts`)
- [ ] `npx shadcn@latest add button` succeeds and outputs into `src/components/ui/button.tsx`
- [ ] A dev-only route (`/dev/theme`) renders a shadcn Button styled by Tailwind
- [ ] Run the health check command successfully.

### S92-002 — Map Hermes OKLCH tokens to shadcn CSS variables

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S92-002                   |
| **Title**            | Map Hermes OKLCH tokens to shadcn theme variables |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | audit §17.4 (keep OKLCH + `--bg`/`--surface`/`--rail` pair) |
| **Status**           | ✅ Complete                                        |

#### Context

The current design system defines 26 tokens as OKLCH CSS variables in
`main.tsx` (`--bg`, `--surface`, `--rail`, `--border`, `--gold`, `--accent`,
dark-first). shadcn ships an HSL-variable theme (`--background`, `--foreground`,
`--primary`, ...). The Hermes visual identity must survive: dark-first palette,
gold accent, low-chrome surfaces.

#### Acceptance Criteria

- [ ] `src/styles/shadcn-theme.css` defines shadcn variables (light+dark) derived from the 26 Hermes OKLCH values — no HSL approximations where OKLCH source exists
- [ ] Existing `--bg`/`--surface`/`--rail`/`--gold` variables remain defined (legacy CSS string untouched)
- [ ] `next-themes` (already a dependency) drives `.dark` class toggling for shadcn variables; existing ThemeToggle still works
- [ ] `/dev/theme` page shows side-by-side swatches: legacy token vs shadcn variable — visually equal for bg/surface/border/accent
- [ ] Run the health check command successfully.

### S92-003 — Dual-mode CSS coexistence guarantee

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S92-003                   |
| **Title**            | Dual-mode CSS coexistence (legacy CSS string + Tailwind) |
| **Priority**         | P0                        |
| **Type**             | Fix                       |
| **Estimated Effort** | M                         |
| **Source Finding**   | Migration assessment — 584 `className` usages on legacy CSS classes must not break |
| **Status**           | ✅ Complete                                        |

#### Context

Pages currently consume a CSS string injected by `main.tsx` (`.card`, `.btn`,
`.msg-err`, ...). Tailwind's preflight resets (margins, borders, button styles)
will visually break those legacy classes unless scoped/compat-configured.
Migration happens over 2 sprints, so both systems must coexist.

#### Acceptance Criteria

- [ ] Tailwind preflight is disabled or scoped so every existing page renders pixel-identical before/after this sprint (verified via screenshots of `/overview`, `/policy`, `/settings` before+after)
- [ ] All 3 existing vitest component tests (Button, PageHead, Icon) still pass unmodified
- [ ] Documented decision (comment in `vite.config.ts` or `shadcn-theme.css`) on how preflight is handled and when it will be revisited (S95)
- [ ] Run the health check command successfully.

### S92-004 — shadcn primitives inventory installed

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S92-004                   |
| **Title**            | Install the exact shadcn primitives required by the inventory |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | S                         |
| **Source Finding**   | Inventory (below) — 12 of 16 local components map to shadcn primitives |
| **Status**           | ✅ Complete                                        |

#### Context

The component inventory (assessment 2026-09-22) established the exact
replacement set. Installing them once, up front, unblocks S93–S94 to be pure
re-wiring.

#### Acceptance Criteria

- [ ] `src/components/ui/` contains: `button`, `badge`, `dialog`, `select`, `input`, `textarea`, `table`, `tabs`, `tooltip`, `dropdown-menu`, `scroll-area`, `sheet`, `command`, `card`, `separator`, `skeleton`
- [ ] All 16 primitives render on `/dev/theme` in a gallery grid (one row each)
- [ ] No barrel-file re-exports created (import directly, per shadcn convention)
- [ ] Run the health check command successfully.

## Component Inventory (source of truth for S92-004 / S93 / S94)

Result of the 2026-09-22 assessment (16 local components, 726 inline styles,
584 className usages, 24 pages):

| # | Local component | Location | Usage sites | shadcn replacement | Disposition |
|---|---|---|---|---|---|
| 1 | `Button` | atoms/Button.tsx (+test) | ~5 direct; 584 legacy `.btn` classNames across pages | `ui/button` (cva variants map 1:1: primary→default, ghost→ghost, danger→destructive) | **Replace** in S93-002 |
| 2 | `Bdg` (badge) | atoms/Bdg.tsx | 20 pages | `ui/badge` | **Replace** in S93-003 |
| 3 | `PageHead` | atoms/PageHead.tsx (+test) | 24 pages (every page) | `ui/separator` + typography tokens (thin wrapper kept) | **Wrap** in S93-004 |
| 4 | `Pagination` | atoms/Pagination.tsx | 4 pages (Audit, Conversations, EventMemory, Knowledge) | `ui/button` size=sm + `ui/select` for page size | **Replace** in S93-005 |
| 5 | `EmptyState` | atoms/EmptyState.tsx | 1 page (Knowledge) + new surfaces | `ui/card` + icon slot (thin wrapper kept) | **Wrap** in S93-006 |
| 6 | `Icon` | atoms/Icon.tsx (+test) | ~30 usages | `lucide-react` icons via shadcn convention | **Replace** in S93-007 |
| 7 | `BrainakMark` | atoms/BrainakMark.tsx | Sidebar | none — brand asset | **Keep as-is** |
| 8 | `ConfirmDialog` | molecules/ConfirmDialog.tsx | 10 pages | `ui/dialog` (gets focus trap + focus restore + Escape for free from Radix) | **Replace** in S93-008 |
| 9 | `GlobalSearch` | molecules/GlobalSearch.tsx | TopBar | `ui/command` (cmdk) — adds fuzzy search UX | **Replace** in S95-002 |
| 10 | `AuthWarningBanner` | molecules/AuthWarningBanner.tsx | App.tsx | `ui/alert` | **Replace** in S95-003 |
| 11 | `Sidebar` (rail) | organisms/Sidebar.tsx | App.tsx | `ui/sheet` (mobile) + Tailwind classes; custom nav logic kept | **Restyle** in S95-001 |
| 12 | `TopBar` | organisms/TopBar.tsx | App.tsx | Tailwind classes + `ui/dropdown-menu` (workspace/model pickers) | **Restyle** in S95-001 |
| 13 | `CommandPalette` | organisms/CommandPalette.tsx | App.tsx (Ctrl+K) | `ui/command` — direct upgrade of the existing fuzzy palette | **Replace** in S95-002 |
| 14 | `TerminalPanel` | organisms/TerminalPanel.tsx | App.tsx | `ui/sheet` bottom variant + Tailwind | **Restyle** in S95-001 |
| 15 | Inline `style={{}}` (726) | 24 pages + blocks | — | Tailwind utilities | **Convert** in S94 (page by page) |
| 16 | Transcript blocks (chat, S91) | components/transcript, components/chat | ChatHome | Tailwind + `ui/card`/`ui/tooltip` | **Convert** in S94-008 |

New components required by chat surfaces that shadcn provides today:
`ui/tooltip` (mode picker hints), `ui/scroll-area` (transcript), `ui/sheet`
(ContextInspector drawer), `ui/tabs` (inspector tabs), `ui/skeleton` (loading).

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-92): shadcn foundation — tailwind v4, token mapping, primitives"

- S92-001: Tailwind v4 + shadcn CLI scaffolding (migration assessment)
- S92-002: Map Hermes OKLCH tokens to shadcn theme variables (audit §17.4)
- S92-003: Dual-mode CSS coexistence (legacy CSS + Tailwind)
- S92-004: Install the exact shadcn primitives required by the inventory (inventory 2026-09-22)
```
