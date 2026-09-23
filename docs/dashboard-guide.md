# Dashboard Guide

The dashboard is a React 19 + Vite SPA in `apps/dashboard`. It talks to the Brainiak REST API under `/api/v1`.

## Run it

For development:

```bash
cd apps/dashboard
npm install
npm run dev
```

Vite listens on `http://localhost:4173`. The proxy sends `/api` and gateway paths to `http://127.0.0.1:7747`.

For the desktop-integrated experience:

```bash
brainiak dashboard
```

The Tauri shell embeds the built dashboard and starts the API on `127.0.0.1:7747`. See [the desktop guide](desktop-guide.md).

## Authentication

The browser client requests `/api/v1/local-key` and stores the returned key in local storage. Tauri obtains the same key through the `get_api_key` command. All subsequent protected requests use `Authorization: Bearer <key>`.

When running Vite separately, start the API first:

```bash
brainiak api --addr 127.0.0.1:7747
```

## Navigation

The rail lists 16 pages in three sections (`apps/dashboard/src/constants/navigation.ts`):

- **Core:** Chat, Overview, Workspaces, Model Providers, Model Management, Subagents.
- **Intelligence:** Memory Browser, Code Galaxy, Orbit, Projects, Conversations, Skills.
- **Operations:** Audit, Policy, Settings.

Several legacy routes are consolidated and **redirect** (audit §16.3 rule 7):
`/providers`→`/models`, `/context-pack`→`/memory`, `/event-memory`→`/memory`,
`/knowledge`→`/memory`, `/tech-stack`→`/projects`, `/approval-queue`→`/policy`,
`/backup`→`/audit`, `/security`→`/audit`, `/gateway-metrics`→`/audit`. The full
route table is in `apps/dashboard/src/App.tsx`.

## Component system

The dashboard uses **Tailwind CSS v4** with **shadcn/ui** primitives. There is
no third-party component library — shadcn components are copied into the repo.

- **Primitives** live in `src/components/ui/**` (button, badge, card, dialog,
  select, table, tabs, tooltip, dropdown-menu, sheet, command, …). They are
  **copy-in**: edit them in place, do not fork or re-wrap them.
- **`src/atoms/**`** holds `BrainakMark` (brand asset) plus a small set of
  *drop-in delegates* (`Button`, `Bdg`, `PageHead`, `Pagination`, `EmptyState`,
  `Icon`) that keep the legacy one-line call signature for existing pages. New
  code should import from `components/ui` directly.
- **`src/molecules/**`** holds composite shells (`ConfirmDialog`,
  `AuthWarningBanner`).
- **`src/organisms/**`** holds app-specific surfaces (Sidebar, TopBar,
  CommandPalette, TerminalPanel).

Styling rule (enforced by the health check): no inline `style={{}}` for layout
or color. Use utilities, `cn(...)` for conditionals, and semantic tokens
(`bg-card`, `text-muted-foreground`). The one exception is color-map tables
where the value is semantic data (e.g. `Bdg`'s tone map). See
[the Tailwind migration guide](tailwind-migration.md).

### Theme

Theming is token-driven. `src/styles/shadcn-theme.css` maps the Hermes OKLCH
design tokens (`--bg`, `--surface`, `--rail`, `--gold`, `--accent`, `--t1/t2/t3`)
onto the shadcn CSS variables (`--background`, `--card`, `--sidebar`, `--primary`,
`--foreground`, …). Dark is the default (`:root`/`.dark`); light is the `.light`
class, toggled by `ThemeToggle`. Both the shadcn layer and the legacy surfaces
read the same variables, so one toggle switches the whole app.

### Adding a new shadcn primitive

```bash
cd apps/dashboard
npx shadcn@latest add <component>
```

The CLI generates files into `src/components/ui/`. Two repo-specific notes:

- Generated imports use bare specifiers (`from "cn"`, `from "radix-ui"`); these
  are resolved by the `tsconfig` path map plus the Vite/Vitest aliases. Keep
  them as generated.
- Tailwind preflight is **disabled** (S92-003) so the new system coexists with
  the remaining legacy CSS; `src/index.css` imports only
  `tailwindcss/theme.css` + `tailwindcss/utilities.css`.

## Internationalization (S89-001)

The UI supports **English, Portuguese (pt-BR), and Spanish** via `i18next`.

- **English is bundled inline** (`src/i18n/resources.ts`) so `t()` resolves
  synchronously with no network round-trip. This also makes component tests
  render real strings.
- **pt/es load lazily** through `i18next-http-backend` from
  `public/locales/<lng>/common.json`.
- The active language is stored in `localStorage` under `brainiak-lang`,
  auto-detected from the browser on first visit, and switchable in **Settings →
  Language**. Use `setLanguage()` from `src/i18n`.
- Navigation labels are translated at render time via `navLabelKey()` in
  `src/constants/navigation.ts`; the `NavPage` value stays an untranslated store
  key (routing/persistence), only the visible text is localized.
- Plugin manifests may provide per-language titles (`title_i18n` on views and
  panels); the host resolves them with `resolveLocalized()` against the active
  language, falling back to the plain `title`.

Keep `src/i18n/resources.ts` in sync with `public/locales/en/common.json`.

## Accessibility

`apps/dashboard/scripts/a11y-contrast.mjs` computes WCAG 2.1 contrast ratios
directly from the OKLCH design tokens (dark and light) and exits non-zero if any
key text/background pair drops below its threshold (4.5:1 body text, 3:1
large/label text and non-text UI). Run it after any token change:

```bash
cd apps/dashboard
node scripts/a11y-contrast.mjs
```

Reduced motion is honored globally (`prefers-reduced-motion`) for both the
legacy CSS animations and the Tailwind-driven animations.

## API groups used by the UI

The dashboard calls workspaces, providers, subagents, context, graph, memory, knowledge, projects, conversations, skills, approvals, policies, telemetry, settings, and gateway metrics. The complete server contract is in [the REST API reference](rest-api-reference.md).

## Build

```bash
cd apps/dashboard
npm run build
npm run test
npx tsc --noEmit
npx biome check src
```

The desktop build runs the dashboard build through `apps/desktop/src-tauri/tauri.conf.json` and `scripts/pre-tauri-build.ps1`.

## Common issues

- `401`: refresh the local key with `GET /api/v1/local-key` or restart the API, then reload the page.
- Connection refused: confirm that `brainiak api` is listening on port `7747`.
- CORS errors: use the configured Vite port `4173` or one of the origins allowed by `brainiak-api`.
- Empty workspace views: create a workspace and run `brainiak index rebuild --workspace <id>` first.
