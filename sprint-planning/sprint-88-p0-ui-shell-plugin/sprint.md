# Sprint 88 — Base UI Shell: The Shell Ships a Bare View Host, the UI Is the First Plugin

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | Base UI shell — Hermes-inspired empty shell; the default UI is itself a plugin |
| **Sprint Goal**       | Rebuild the dashboard as a bare, Hermes Agent-inspired view host (navigation frame + IPC + consent + minimal settings chrome) that renders 100% of pages from installed view extensions — including the **base UI itself**, shipped as the `ui-base` plugin so the host hash never changes when the UI changes. |
| **Duration Estimate** | ~4 weeks                                            |
| **Priority**          | P0                                                  |
| **Sprint Type**       | Architecture + Feature                              |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | User requirement 2026-09-15 — Hermes-inspired UI, base UI as plugin, minimal fixed settings chrome only; marketplace architecture (public host repo + private official plugins repo) |
| **Depends On**        | Sprint 86 (registry, update channel, modules API) |
| **Status**            | ✅ Complete                                          |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Today the dashboard is a monolithic React app compiled into the desktop and
served by the API — every page change rebuilds the host. Sprint 88 inverts
it: the shell becomes a **view host** with Hermes-inspired chrome (left
navigation rail, top status bar, command palette, clean dark/light themes)
that knows nothing about pages. Pages live in view extensions: the official
`ui-base` plugin contributes ALL current pages (wrapped as declarative or
webview views) and is just the first plugin — replaceable by any UI plugin
that implements the same view contract. The only fixed chrome is a minimal
Settings entry that renders its panels from an updatable host-owned plugin
(`settings-core`), invisible to users as a "plugin". This is the
prerequisite for the repo split (host public + official plugins private,
Sprint 89) and free OSS signing.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S88-001 — View host contract: manifest views v2 + renderer spec

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S88-001                   |
| **Title**            | Freeze view host contract: routes, slots, data bindings, theming |
| **Priority**         | P0                        |
| **Type**             | Architecture              |
| **Estimated Effort** | L                         |
| **Source Finding**   | S82-008 declarative schema too thin for a full UI plugin |
| **Status**            | ✅ Complete                 |

#### Context

The v1 view schema (id/title/kind/entry) renders single panels. A full UI
plugin needs: navigation contributions (sidebar sections/entries), page
composition (multiple panels per route), data bindings (REST endpoints with
auth via the shell's IPC), actions (buttons/forms posting back), and theme
tokens. The contract stays declarative-first (JSON schema rendered by the
host) with webview escape hatch for rich pages. Frozen as ABI v2 in
`docs/plugin-abi.md` §3.3.

#### Acceptance Criteria

- [ ] `docs/plugin-abi.md` §3.3 v2: views v2 (nav sections, pages→panels, data bindings, actions, theme tokens), validated schema + tests.
- [ ] Shell renderer spec: slot layout (rail, topbar, content), IPC bridge (`get/post` proxy with consent), command palette contributions.
- [ ] Backward compat: v1 views still render (single panel) — migration test.
- [ ] Run the health check command successfully.

### S88-002 — Bare shell: Hermes-inspired view host (React, no pages)

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S88-002                   |
| **Title**            | Rebuild dashboard as empty view host: rail, topbar, palette, IPC, consent |
| **Priority**         | P0                        |
| **Type**             | Refactor                  |
| **Estimated Effort** | XL                        |
| **Source Finding**   | User requirement — Hermes-inspired shell; pages must come from plugins |
| **Status**            | ✅ Complete                 |

#### Context

The dashboard app is rewritten as the shell: left navigation rail (populated
from installed view extensions), top status bar (host health, current
workspace), command palette (Ctrl+K over view contributions + tool names),
theme engine (Hermes-inspired: dark-first, high-contrast light variant,
system follow), and the IPC bridge with consent prompts. **Zero page
content** compiled in — with no plugins installed the shell shows an
install-onboarding screen (`modules install` guidance). Bundle-content gate
added to CI: page component names must not appear in the shell bundle.

#### Acceptance Criteria

- [ ] Shell renders nav rail/topbar/palette/themes from installed view extensions only; no page content in the bundle (CI gate).
- [ ] Empty state: clean install shows onboarding + `modules install` guidance.
- [ ] IPC bridge: declarative views fetch through the shell (auth attached, consent per endpoint scope).
- [ ] Hermes-inspired theme implemented (dark/light/system) with token theming overridable by ui plugins.
- [ ] Run the health check command successfully (TSC/BIOME/DASH-TEST green).

### S88-003 — ui-base plugin: all 21 pages as the first UI plugin

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S88-003                   |
| **Title**            | Migrate every dashboard page into the ui-base view plugin |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | XXL                       |
| **Source Finding**   | Base UI must itself be a plugin (user requirement) |
| **Status**            | ✅ Complete                 |

#### Context

The 21 existing pages become the `ui-base` plugin: pages that are mostly
forms/tables convert to declarative views v2 (panels + bindings + actions);
rich interactive pages (Graph 3D, Graph explorer) become webview views
served from the plugin's own static assets. The plugin lives in
`modules/ui-base/` (this repo for now — Sprint 89 moves it to the private
official repo), installs via the standard registry path, and contributes
the full navigation. Parity: every pre-migration page renders with the same
data and actions through the shell.

#### Acceptance Criteria

- [ ] All 21 pages shipped as ui-base views (declarative or webview), each with its REST bindings working through the IPC bridge.
- [ ] Navigation contributions render the existing IA (Overview, Memory, Knowledge, Providers, Policy, Security, etc.).
- [ ] Parity tests: each page's data fetch + primary action verified against the recorded pre-migration behavior.
- [ ] `ui-base` installable/updatable via the standard module flow; uninstalling it leaves the bare shell functional (onboarding screen).
- [ ] Run the health check command successfully.

### S88-004 — settings-core plugin: the minimal fixed settings chrome renders from a host-owned plugin

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S88-004                   |
| **Title**            | Fixed Settings menu renders panels from the updatable settings-core plugin |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Source Finding**   | User requirement — max fixed chrome is a minimal settings menu rendered by an updatable plugin |
| **Status**            | ✅ Complete                 |

#### Context

The shell's only hardcoded UI is the Settings gear: a minimal frame that
loads the `settings-core` plugin (host-owned, shipped with the official
repo, auto-updated with modules). The plugin declares the settings pages
(appearance, providers, workspaces, telemetry consent, module management)
using the same views v2 contract — so settings panels evolve without
touching the shell. Users never see it as a plugin (no marketplace listing;
pinned install; updates silent with the host's own consent model).

#### Acceptance Criteria

- [ ] `settings-core` plugin (host-owned) declares all settings pages via views v2; shell Settings chrome renders it.
- [ ] Pinned install: settings-core is exempt from marketplace listing and uninstall; updates flow through the module update channel silently (consent = host consent).
- [ ] Tamper guard: shell refuses to render settings-core if its sha256 doesn't match the pinned one from the host release (test).
- [ ] Run the health check command successfully.

### S88-005 — Desktop + API serve the shell; view resolution hardening

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | S88-005                   |
| **Title**            | Desktop/API integration: shell boots from installed views, resolution hardening |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Source Finding**   | The shell must work in brainiak-desktop and via `brainiak api` |
| **Status**            | ✅ Complete                 |

#### Context

The desktop app loads the shell (compiled) which resolves installed view
extensions from `~/.brainiak/views/` + plugin dirs at boot; the API serves
the same shell + view assets over HTTP for the browser flow. Hardening:
view entry paths resolved inside the plugin dir only (no `..`, no absolute),
webview entries must be local plugin paths or https, CSP for webviews, and
`GET /api/v1/views` (resolved navigation + routes) so both surfaces agree.

#### Acceptance Criteria

- [ ] Desktop boots shell → resolves ui-base + settings-core → full UI functional (smoke test).
- [ ] `brainiak api` serves the same shell with identical behavior (browser smoke).
- [ ] Path traversal in view entries rejected; webview CSP restrictive; tests.
- [ ] `GET /api/v1/views` returns resolved nav/routes; used by the shell (single source of truth).
- [ ] Run the health check command successfully (-WithUI Tauri gate at least once).

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-88): base UI shell — Hermes-inspired view host, ui-base + settings-core plugins, desktop/API integration"

- S88-001: views v2 contract frozen (nav/pages/bindings/actions/theme)
- S88-002: bare shell (rail/topbar/palette/IPC/consent), zero page content
- S88-003: ui-base plugin — all 21 pages as the first UI plugin
- S88-004: settings-core host-owned plugin rendering the fixed Settings chrome
- S88-005: desktop/API integration + view resolution hardening
```

