# Impeccable UI Audit — Brainiak Dashboard

**Date:** September 24, 2026  
**Surface audited:** `http://localhost:4176/settings`  
**Viewport checks:** desktop 2208x1248, mobile 390x844  
**Mode checks:** dark and light  
**Backend state:** local API offline (`127.0.0.1:7747` returned 502)

## Executive Summary

The open UI is the Brainiak dashboard shell, currently showing the Settings
surface. It is not a polished settings product yet. The main visual failure is
structural: the desktop rail is kept at 224px on a 390px viewport, leaving the
main content with only 166px. The TopBar search collapses to 22px and status
controls remain visible beside it. The page is technically styled, but it
still reads as a migration surface: multiple generic panels, raw CSS utility
composition, uneven density, a permanently present terminal/palette layer,
and an API error banner that dominates the application when the backend is
unavailable.

## Audit Health Score

| Dimension | Score | Key finding |
|---|---:|---|
| Accessibility | 2/4 | Good landmarks and some labels, but several form controls rely on placeholders, focus treatment is inconsistent, and touch targets are below 44px. |
| Performance | 2/4 | Route-level lazy loading is good, but the shell performs repeated polling/API work while offline and keeps terminal/palette surfaces mounted globally. |
| Theming | 3/4 | Token-driven dark/light themes work, but the implementation still mixes Hermes variables, shadcn variables, `color-mix`, arbitrary colors, and inline semantic styles. |
| Responsive design | 0/4 | Mobile layout is functionally broken: fixed 224px rail, 166px content column, 22px search trigger, no mobile navigation strategy. |
| Anti-patterns | 1/4 | The UI has a migration-era card stack, decorative blur/glass treatment, tiny uppercase labels, duplicated utility classes, and a persistent terminal/palette layer. |
| **Total** | **8/20** | **Poor — major overhaul required before calling the dashboard polished.** |

## Anti-Patterns Verdict

**Fail: the current surface still looks like a migration scaffold.**

Specific tells:

- Every Settings section is a rounded, blurred panel with the same border,
  shadow, padding, and hover treatment. This is a repeated card pattern rather
  than a clear settings information architecture.
- The shell uses decorative blur and `backdrop-blur` in the TopBar and cards,
  even though the product's value is operational clarity rather than layered
  visual atmosphere.
- Section labels are extremely small uppercase text (`0.56–0.69rem`) with
  wide tracking, which creates a control-room aesthetic but weakens scanning
  and accessibility.
- The terminal and command palette remain mounted globally while the user is
  editing Settings. The terminal toggle is visible even when it is not part of
  the Settings task.
- The UI contains migration residue: duplicated Tailwind utilities, long
  generated class strings, and mixed legacy/Hermes/shadcn variables.

## Detailed Findings

### [P0] Settings is unusable on mobile

- **Location:** `apps/dashboard/src/organisms/Sidebar.tsx`, `TopBar.tsx`, `App.tsx`
- **Category:** Responsive / Accessibility
- **Evidence:** At 390x844, the Sidebar remains 224px wide, `main` has only
  166px of client width, and the TopBar search trigger is 22px wide.
- **Impact:** Users cannot read or operate the main page reliably on a phone.
  The search control is reduced to an icon-sized sliver while three status
  controls compete for the same row. The rail consumes most of the viewport.
- **Standard:** WCAG 1.4.10 Reflow; WCAG 2.5.8 Target Size (Minimum).
- **Recommendation:** Add a mobile shell mode below 768px: replace the fixed
  Sidebar with a `Sheet` opened by a menu button, let the TopBar search become
  an icon button with a tooltip, collapse status labels into a compact status
  menu, and give `main` full width with 16px mobile padding.
- **Suggested command:** `impeccable adapt dashboard shell`

### [P1] Settings form controls are not properly labelled

- **Location:** `apps/dashboard/src/pages/SettingsPage.tsx`
- **Category:** Accessibility
- **Evidence:** API token and password inputs rely on placeholders such as
  `Bearer token…` and `New password`; the language and startup selects have no
  accessible names in the browser snapshot; the Settings page uses visual
  section labels but not explicit `<label htmlFor>` relationships.
- **Impact:** Screen-reader users lose field purpose once placeholders disappear,
  and the form is harder to navigate with assistive technology or browser
  autofill.
- **Standard:** WCAG 1.3.1, 3.3.2, 4.1.2.
- **Recommendation:** Use explicit labels for every control, add `id`/`htmlFor`,
  group related controls with `fieldset`/`legend`, mark sensitive fields with
  appropriate autocomplete tokens, and expose inline validation through
  `aria-describedby` and `aria-live`.
- **Suggested command:** `impeccable audit settings`

### [P1] Interactive targets are too small throughout the shell

- **Location:** `Sidebar.tsx`, `TopBar.tsx`, `ThemeToggle.tsx`, `SettingsPage.tsx`
- **Category:** Accessibility / Responsive
- **Evidence:** Browser measurement found Save buttons around 30px high, the
  ThemeToggle at 32x32px, and status controls around 29px high.
- **Impact:** These controls are difficult to tap and provide weak keyboard
  focus affordance, especially on touch devices and high-density displays.
- **Standard:** WCAG 2.5.8 Target Size (Minimum), with 44px recommended for
  primary touch interactions.
- **Recommendation:** Set a 40–44px minimum hit area for buttons, icon buttons,
  checkboxes, and status controls. Preserve compact visual styling with padding
  and pseudo-elements rather than shrinking the interactive box.
- **Suggested command:** `impeccable harden settings`

### [P1] Offline API failure is rendered as a persistent global error

- **Location:** `apps/dashboard/src/App.tsx`, `useWorkspaceSync`, `SettingsPage.tsx`
- **Category:** UX / Error states
- **Evidence:** With the local API offline, the app shows `Unable to load
  workspaces: Bad Gateway` above every route and continues polling, producing
  repeated 502 console errors. Settings itself is still usable, but the error
  is not contextual and has no retry/dismiss action.
- **Impact:** The product appears broken even when the user is performing local
  configuration work. The global alert competes with the page and creates
  repeated network noise.
- **Recommendation:** Replace the global raw error string with a dismissible,
  actionable connection banner containing Retry, API status, and a link to
  connection settings. Back off polling while offline and avoid retry storms.
- **Suggested command:** `impeccable harden dashboard shell`

### [P1] No real mobile navigation strategy exists

- **Location:** `apps/dashboard/src/organisms/Sidebar.tsx`
- **Category:** Responsive / Navigation
- **Evidence:** The Sidebar is a permanent `w-56` flex child. There is no
  mobile menu trigger, no Sheet usage in the shell, and no breakpoint that
  changes navigation behavior.
- **Impact:** This is the root cause of the mobile failure and prevents the
  documented responsive contract from being true.
- **Recommendation:** Implement the already-installed `ui/sheet` as the mobile
  navigation surface, share one nav model between desktop Sidebar and mobile
  Sheet, close it after navigation, and restore focus to the menu trigger.
- **Suggested command:** `impeccable adapt shell navigation`

### [P2] Settings information architecture is a flat card stack

- **Location:** `apps/dashboard/src/pages/SettingsPage.tsx`
- **Category:** Layout / UX
- **Evidence:** API Authentication, Application, Password, Privacy & Telemetry,
  and CLI Reference are five visually identical panels with no local navigation,
  summary state, or progressive disclosure.
- **Impact:** Users must scan the entire page to find a setting. Password and
  CLI reference receive the same visual weight as the primary API connection
  state.
- **Recommendation:** Use a settings layout with a compact local section nav or
  tabs, a connection status summary at the top, and progressive disclosure for
  password and CLI details. Keep one primary save action per section.
- **Suggested command:** `impeccable layout settings`

### [P2] Visual system is internally inconsistent after migration

- **Location:** `SettingsPage.tsx`, `Sidebar.tsx`, `TopBar.tsx`, `hermes-tokens.css`
- **Category:** Theming / Maintainability
- **Evidence:** Source contains duplicated utility groups, mixed `var(--surface)`
  and shadcn tokens, inline semantic color styles in TopBar/Sidebar, and
  very long class strings generated by the migration.
- **Impact:** Small visual changes require editing many unrelated strings. Theme
  drift and accidental overrides are likely, and the code is difficult to review.
- **Recommendation:** Create shared product primitives for `SettingsSection`,
  `ActionButton`, `StatusChip`, and `FormField`; use semantic shadcn tokens as
  the default and keep Hermes variables only where they have a documented role.
- **Suggested command:** `impeccable extract dashboard UI`

### [P2] The terminal/palette layer competes with page content

- **Location:** `apps/dashboard/src/App.tsx`, `TerminalPanel.tsx`, `CommandPalette.tsx`
- **Category:** UX / Performance
- **Evidence:** TerminalPanel and CommandPalette are mounted globally for every
  route. The browser accessibility tree exposes the terminal toggle and command
  palette region while Settings is open.
- **Impact:** The page has multiple persistent interaction systems competing
  with the task at hand. The terminal toggle sits over the bottom-right area and
  can obscure content on short screens.
- **Recommendation:** Keep the palette mounted for keyboard access but make its
  hidden state inert to assistive technology; render TerminalPanel only when
  open or move it into a shell-level drawer with reserved space and focus
  management.
- **Suggested command:** `impeccable clarify shell`

### [P2] Settings copy is only partially localized

- **Location:** `apps/dashboard/src/pages/SettingsPage.tsx`
- **Category:** i18n / UX
- **Evidence:** Language selection is localized, but most Settings labels and
  messages remain literal English strings: `API Authentication`, `Application`,
  `Startup Mode`, `Save Settings`, `Privacy Notice`, and CLI labels.
- **Impact:** Selecting Portuguese or Spanish produces a mixed-language page,
  which undermines the language switcher and makes the product feel unfinished.
- **Recommendation:** Move the entire Settings surface into locale keys,
  including validation errors, button states, options, privacy copy, and CLI
  reference labels.
- **Suggested command:** `impeccable clarify settings`

### [P3] Page header metadata has too much visual prominence

- **Location:** `apps/dashboard/src/atoms/PageHead.tsx`, Settings page snapshot
- **Category:** Typography / Hierarchy
- **Evidence:** The small `sys.11` identifier is presented directly above the
  Settings heading and reads like user-facing content rather than an optional
  diagnostic label.
- **Impact:** It adds visual noise at the exact point where users need a clear
  page title and task context.
- **Recommendation:** Hide metadata by default, move it to a tooltip or a
  low-contrast developer-only affordance, and reserve the header for the title
  and one-line purpose.
- **Suggested command:** `impeccable distill page headers`

## Systemic Issues

1. **Responsive behavior is shell-level, not page-level:** fixing individual
   Settings cards will not solve the 390px failure until Sidebar/TopBar are
   redesigned around a mobile navigation mode.
2. **Migration created utility duplication:** the UI is visually acceptable at
   desktop widths but the source contains repeated, generated class strings
   instead of a stable product primitive layer.
3. **Error handling is global and transport-shaped:** raw backend errors leak
   into the shell instead of becoming a connection state with retry/backoff.
4. **Localization is a half-complete contract:** infrastructure exists, but page
   content has not been migrated consistently.
5. **The current screenshot is not a fair product-state screenshot:** it mixes
   the intended shell with an unavailable backend, loading fallback, and
   persistent global tools. A production review must test healthy, empty,
   loading, and offline states separately.

## Positive Findings

- The shell has real landmarks: `nav`, `header`, `main`, `status`, and an
  `aria-live` announcements region.
- Navigation labels are translated and the command palette has a clear
  keyboard trigger.
- Dark/light mode switches successfully and the token system has a coherent
  OKLCH foundation.
- Inputs have visible focus styling and the main route uses lazy-loaded pages.
- The API key and telemetry controls communicate real product state rather than
  decorative dashboard metrics.
- The Settings page is functionally organized by domain, even though its visual
  hierarchy needs a stronger structure.

## Recommended Order

1. **[P0]** `impeccable adapt dashboard shell`: implement mobile Sheet navigation and repair the 390px layout.
2. **[P1]** `impeccable harden settings`: fix labels, focus, target sizes, validation, and offline connection behavior.
3. **[P2]** `impeccable layout settings`: replace the flat card stack with a settings information architecture.
4. **[P2]** `impeccable extract dashboard UI`: consolidate repeated settings sections, fields, buttons, and status controls.
5. **[P2]** `impeccable clarify settings`: complete pt-BR/es localization for the whole surface.
6. **[P3]** `impeccable polish settings`: final visual pass after responsive and structural fixes.

## Verdict

The open screen is a **functional migration shell, not a finished product UI**.
The desktop styling has a clear Hermes/shadcn direction, but the mobile shell,
form accessibility, error-state behavior, and settings information architecture
need a focused redesign. Fix the shell before tuning individual cards.
