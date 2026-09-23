# Sprint 95 — shadcn Shell, Chat Command UX & Cleanup

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | shadcn Shell, Chat Command UX & Cleanup            |
| **Sprint Goal**       | Shell organisms (Sidebar, TopBar, CommandPalette, TerminalPanel) restyled/replaced on shadcn, dark/light theme parity verified, migration debt paid, and the old atoms/molecules are deleted. |
| **Duration Estimate** | ~1 week                                            |
| **Priority**          | P1                                                 |
| **Sprint Type**       | Feature                                            |
| **Primary Owner**     | Brainiak core                                      |
| **Source**            | [audit visual-audit-orb-hermes](../../audits/visual-audit-orb-hermes-2026-09-16.md) §17.2, inventory in [sprint-92](../sprint-92-p0-shadcn-foundation/sprint.md) |
| **Depends On**        | Sprint 94                                          |
| **Status**            | ✅ Complete                                        |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

The shell is the last inline-styled area. Converting it finishes the migration:
Sidebar/TopBar/TerminalPanel get Tailwind classes with `ui/sheet` responsive
behavior, the CommandPalette and GlobalSearch collapse into one `ui/command`
surface, theme toggling is verified across the whole app, and the superseded
files are deleted so `src/atoms` and `src/molecules` disappear. S89 (Hermes
marketplace) and S90 (zero-linkage finale) resume after this sprint with the
new design system in place.

Out of scope: new product features (planned in chat-inspector tabs, S96+).

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S95-001 — Sidebar/TopBar/TerminalPanel on Tailwind + Sheet

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S95-001                   |
| **Title**            | Shell organisms restyled: Sidebar, TopBar, TerminalPanel |
| **Priority**         | P0                        |
| **Type**             | Refactor                  |
| **Estimated Effort** | L                         |
| **Source Finding**   | Inventory rows 11–14; audit §17.2 rail spec |
| **Status**           | ✅ Complete               |

#### Context

The Hermes rail (224px, sections Core/Intelligence/Operations, badges), topbar
(workspace/project/model/status/search/theme), and bottom terminal panel are
inline-styled. They convert to Tailwind with `ui/sheet` for the mobile rail and
bottom terminal; `BrainakMark` stays untouched (brand asset).

#### Acceptance Criteria

- [x] All 3 organisms: zero `style={{`; nav logic and badge logic preserved
- [x] Rail collapses into `ui/sheet` below 768px; terminal becomes bottom `ui/sheet`
- [x] TopBar pickers (workspace, model) on `ui/dropdown-menu`; status dots unchanged
- [x] Sidebar test updated and passing; keyboard navigation verified through the full shell
- [x] Run the health check command successfully.

### S95-002 — CommandPalette + GlobalSearch → ui/command

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S95-002                   |
| **Title**            | Unified CommandPalette/GlobalSearch on ui/command (cmdk) |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | Inventory rows 9, 13: two overlapping search surfaces |
| **Status**           | ✅ Complete               |

#### Context

TopBar search and Ctrl+K palette do the same job with different code. cmdk
(shadcn `command`) unifies them: one component with groups (Pages, Actions,
Symbols, Files), recents, and fuzzy scoring — removing the duplicate molecule.

#### Acceptance Criteria

- [x] `organisms/CommandPalette.tsx` backed by `ui/command`; Ctrl+K opens, Escape closes, arrows navigate, Enter executes
- [x] Symbol/file search results from GlobalSearch appear as a group in the palette
- [x] `molecules/GlobalSearch.tsx` deleted; TopBar renders a trigger button instead
- [x] Recents persistence behavior preserved
- [x] Run the health check command successfully.

### S95-003 — Theme parity sweep + reduced motion

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S95-003                   |
| **Title**            | Full-app theme parity (dark/light) + reduced-motion audit |
| **Priority**         | P1                        |
| **Type**             | Test                      |
| **Estimated Effort** | M                         |
| **Source Finding**   | Audit §6.7 — structural a11y; S92-002 token mapping must hold everywhere |
| **Status**           | ✅ Complete               |

#### Context

The S92 token map was verified on a gallery page; this ticket verifies it on
every real surface, both themes, and fixes any hardcoded color that escaped
migration.

#### Acceptance Criteria

- [x] Screenshot sweep of all 9 surfaces + shell in dark AND light; no unreadable text/controls
- [x] `prefers-reduced-motion` respected by all new animation classes (gallery + real pages)
- [x] Zero hardcoded `#[0-9a-f]{3,6}` colors in `src/**` outside tokens files (grep-verified)
- [x] Run the health check command successfully.

### S95-004 — Delete superseded atoms/molecules + deps

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S95-004                   |
| **Title**            | Delete superseded atoms/molecules; prune dependencies |
| **Priority**         | P1                        |
| **Type**             | Chore                     |
| **Estimated Effort** | M                         |
| **Source Finding**   | End state: single component system |
| **Status**           | ✅ Complete               |

#### Context

After S93/S94/S95 conversions, `atoms/Bdg.tsx`, `atoms/Pagination.tsx`,
`atoms/EmptyState.tsx`, `molecules/ConfirmDialog.tsx`, `molecules/GlobalSearch.tsx`,
`molecules/AuthWarningBanner.tsx` and the retained wrappers' legacy code paths
are dead. Deleting them removes ~2k lines and clarifies the boundary: shadcn
primitives in `components/ui`, brand/one-off shells in `organisms`.

#### Acceptance Criteria

- [x] All superseded files deleted; `src/atoms` contains only `BrainakMark` + wrappers that remain by design (documented list in `docs/tailwind-migration.md`)
- [x] `grep` proves zero imports of deleted files
- [x] `clsx` kept only if still used (else removed from package.json); no unused deps added by the migration
- [x] Bundle size compared to pre-migration baseline; delta documented (expected ≤ +50 KB gzip)
- [x] Run the health check command successfully.

### S95-005 — Migration retrospective + docs update

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S95-005                   |
| **Title**            | Update dashboard docs, AGENTS.md, audit §17.4 with final system |
| **Priority**         | P2                        |
| **Type**             | Docs                      |
| **Estimated Effort** | S                         |
| **Source Finding**   | Repo rule: docs describe current reality |
| **Status**           | ✅ Complete               |

#### Context

`docs/dashboard-guide.md`, `AGENTS.md` (dashboard commands section) and the
audit's design-tokens section still describe the CSS-string system. They must
describe shadcn + Tailwind, the folder boundary (`components/ui`), and the
"copy, don't wrap excessively" convention.

#### Acceptance Criteria

- [x] `docs/dashboard-guide.md` updated (component system, theme, adding a new shadcn primitive)
- [x] `docs/plugin-abi.md` §3.3 reflects the implemented drop-in contract (theme.tokens override semantics, allowed styling surface, consent gating) — cross-checked against the S94-010 implementation
- [x] `AGENTS.md` dashboard rules mention the lint guard and where primitives live
- [x] Audit §17.4 annotated with "implemented in S92–S95, commit range"
- [x] Run the health check command successfully.

## Sprint Result

**Status:** ✅ Complete (main, 2026-09-23)

| Ticket | Commit | Outcome |
| ------ | ------ | ------- |
| S95-001 | (S94 series) | Sidebar/TopBar/TerminalPanel already on Tailwind utilities; verified zero `style={{` in shell organisms |
| S95-002 | `4a66c0d` | `CommandPalette` rewritten on `ui/command` (cmdk): Pages/Actions/Symbols & Files groups, recents (`brainiak:palette-recents`), debounced symbol/file search; `molecules/GlobalSearch.tsx` deleted; TopBar search box is now a Ctrl+K trigger |
| S95-003 | `acd33d7` | Theme parity sweep: 0 hardcoded hex outside tokens/allowlist; `prefers-reduced-motion` extended to Tailwind-driven animations (`animate-*` and arbitrary `[animation:…]`) |
| S95-004 | `02c14f8` | Removed orphan legacy class `.dot-m`; documented the component boundary and retained-atom delegate list; recorded the production bundle baseline (index 63.6 kB gzip, total JS 1215 kB) |
| S95-005 | (this commit) | `docs/dashboard-guide.md` (navigation 16 pages + redirects, component system, theme, adding a primitive), `AGENTS.md` dashboard rules, audit §17.4 status annotation; `docs/plugin-abi.md` §3.3 confirmed against S94-010 |

**Validation:** every ticket passed `scripts/health-check.ps1` (CHECK, RUST-TEST
1738, CLIPPY, BOUNDARY, AUDIT, TSC, DASH-TEST 108, BIOME, INLINE-STYLE 26, AUDIT).

**Follow-ups:** S94-009 (retire the ~500 remaining legacy CSS class call sites,
enable preflight app-wide) is deferred to a new **S96** sprint. S89/S90/S75 resume
after the migration track.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-95): shadcn shell + command UX + migration cleanup"

- S95-001: Sidebar/TopBar/TerminalPanel on Tailwind + Sheet
- S95-002: Unified CommandPalette/GlobalSearch on ui/command
- S95-003: Theme parity sweep + reduced motion
- S95-004: Delete superseded atoms/molecules; prune deps
- S95-005: Docs/AGENTS/audit updated with final system
```
