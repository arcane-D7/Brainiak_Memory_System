# Dashboard UI Deep Audit — 2026-08-31

Full investigation of the dashboard (`apps/dashboard`): what works, what is
broken, and how the frontend aligns with today's backend
(`crates/brainiak-api`, build `v0.3.0` / 1,598 tests green).

Method: static code analysis (all 64 files under `src/`) + live browser
testing against a running `brainiak api` (dev server :5199, API :7747) with
real workspaces (`brainiak-test`: 1,012 files / 17,086 symbols; `projects`:
6,803 files / 70,635 symbols).

**Addendum (same day):** landing-page tips bug corrected and deployed
(§9); Obsidian-grade graph performance research added (§10) with an
implementation plan to replace the current Canvas2D renderer.

---

## 1. Verdict summary

| Area                               | Verdict                                                              |
| ---------------------------------- | -------------------------------------------------------------------- |
| API alignment (frontend ↔ backend) | ✅ **~99% aligned** — 1 mismatch, 1 caveat                           |
| Routing / pages                    | ✅ 21 pages, all render, lazy-loaded                                 |
| Theme system                       | ⚠️ works for tokens, **broken for chrome** (light mode is half-dark) |
| Graph visualization                | ⚠️ renders (42k nodes OK) but **empty-state UX is broken**           |
| Icon system                        | ✅ complete (21/21 nav icons)                                        |
| State management                   | ⚠️ works but `dataRevision` remount is blunt                         |
| i18n                               | ❌ scaffolded, not implemented (zero strings)                        |
| a11y / polish                      | ⚠️ several gaps (modal focus, undefined vars)                        |

---

## 2. The graph "didn't appear" — root cause found

**Symptom:** opening `/graph` showed Nodes 0 / Edges 0 and a blank canvas.

**Diagnosis chain (live-tested):**

1. The Graph page has its **own** workspace selector with its own persisted
   state (`brainiak:graph:wsId`), separate from the **global sidebar**
   selector (`brainiak:dashboard → currentWorkspace`). Changing the sidebar
   selector does **not** change the page's fetch target. We captured the
   actual network call: page showed "projects" in its selector while
   fetching `/api/v1/graph/brainiak-test`. Two independent "current
   workspace" concepts — a UX bug in itself.
2. `brainiak-test` graph is genuinely empty: index status returns
   `freshness: "pending"`, `stale_reason: "filesystem changes await
reconciliation"`, `pending_files: 357`. The graph is only built for fresh
   indexes (needs `POST /api/v1/ops/graph/{ws}` after index reconciliation).
3. The **3D view has no empty state**: with `nodes: []` only the gradient
   canvas renders. The "No nodes. Run brainiak index rebuild…" message
   exists **only in the Table tab** (`GraphPage.tsx` L206–209). First-time
   users see a black rectangle.
4. Data payload is large: `projects` returns **42,386 nodes / 34,667 edges
   (~15 MB JSON)**; fetch + parse takes several seconds with no progress
   indication beyond "Loading…".

**Proof it renders when data is there:** switching to `projects` rendered the
full force-graph in perf mode (42,386 nodes · 34,667 edges) — see screenshot
captured during this audit.

**Fixes needed (frontend):**

- Unify workspace selection: the page selector should follow the global one
  (or both should be the same component/store field).
- Add an empty-state to the 3D view: when `nodes.length === 0`, render the
  same guidance the table shows + index-status hint (`freshness`,
  `stale_reason` from `/ops/index/{ws}`) + a "Rebuild graph" button that
  calls `POST /ops/graph/{ws}`.
- Show index status on the graph page (`GET /ops/index/{ws}` already exists).
- Optional: node-count cap warning >50k (fetch is ~15 MB JSON).

**Fix needed (backend/data):** `brainiak-test` graph empty is expected while
the index is stale; the page should surface `ops.graph.rebuild` (the API
exists: `POST /api/v1/ops/graph/{id}`) instead of silently showing zeros.

Also noteworthy: the component is named `Graph3D` but is actually
**force-graph Canvas2D** (the file header documents the WebGL → Canvas2D
migration). The UI tab still says "3D Force Graph" — cosmetic mislabel.

---

## 3. Theme system audit

**Architecture:** there is no CSS file — the whole design system is a
template string injected in `src/main.tsx`. Tokens are oklch
`--bg/--surface/--accent/--t1…`. `ThemeToggle.tsx` cycles dark → light →
system and toggles `.light`/`.dark` classes on `<html>`.

### What works

- All 16 token variables are remapped for light theme.
- Token-driven surfaces (body bg, text) flip correctly (verified live:
  body `oklch(0.97…)` in light).
- Theme choice persists (`localStorage["brainiak-theme"]`), `system` follows
  `prefers-color-scheme`.

### What is broken ⚠️

1. **Sidebar stays dark in light mode** — `layoutStyles.ts` hardcodes a dark
   gradient (`oklch(14% …) → oklch(11% …)`) outside the token system.
   Verified live: light body + dark sidebar.
2. **Hardcoded dark surfaces in the injected CSS**: `.field`,
   `.field option`, `.card` gradient, `.tbl td` borders, `.snippet`,
   `.btn` text color — none flip in light mode (inputs/cards remain dark
   rectangles on a light page).
3. **Graph3D is dark-locked**: canvas background radial gradient, link
   colors, NodeModal, legend — all hardcoded dark oklch/rgba.
4. **TerminalPanel dark-locked** (pill + panel colors).
5. **`.light` block is duplicated** in `main.tsx` (defined twice,
   identically — dead code).
6. `SecurityPage.tsx` uses `var(--err)`, `var(--warn)`, `var(--ok)` —
   **these variables are defined nowhere** → strength meter colors silently
   broken in both themes. (`--danger`/`--amber` exist; rename or define
   aliases.)
7. `Bdg.tsx` has 8 hardcoded dark-tuned badge colors — poor contrast on
   light.
8. `providers/ThemeProvider.tsx` is a 5-line no-op that is never mounted;
   `next-themes` is in `package.json` but unused — dead dependencies.
9. Theme toggle uses emoji icons (🌙/☀️/🖥️) — inconsistent with the SVG
   icon system.

**Recommended fix shape:** replace every hardcoded oklch in
`layoutStyles.ts`, `main.tsx` component rules, `Graph3D.tsx`,
`TerminalPanel.tsx` with the existing tokens (`--surface`, `--surface-hi`,
`--border`, …), dedupe the `.light` block, and add `--err/--warn/--ok`
aliases. After that light mode becomes real.

---

## 4. Icons & layout positions

- `Icon.tsx`: 21 inline SVG icons matching the 21 nav labels 1:1 — **no
  missing keys** (Sidebar guards `Ic && <Ic/>` anyway).
- `Icon.test.tsx` only asserts **16 of 21** names — stale; add the 5 missing
  (Model Management, Tech Stack, Approval Queue, Policy, Gateway Metrics).
- `Icons` is typed `Record<string, Ico>` — a typo'd key would silently
  render nothing. Type it as `Record<IconName, Ico>`.
- Theme toggle emoji (above) is the only icon inconsistency.
- `Graph3D` legend shows only the **first 8** node types (`slice(0, 8)`) of
  12 — `trait, impl, struct, concept, workspace, …` never appear in the
  legend. Render all types present in the data.
- `useBreakpoint` hook exists but is **unused** — there is no responsive
  behavior at all; the fixed sidebar (`layoutStyles.ts`) has no mobile
  layout. Low priority for a desktop/Tauri app, but worth noting.
- `GlobalSearch` (top bar): **clicking a result only `console.log`s** —
  the action is not wired (`molecules/GlobalSearch.tsx` L30).

---

## 5. Frontend ↔ backend alignment

Every one of the ~70 frontend API calls was checked against the backend
router (`crates/brainiak-api/src/lib.rs` `build_router`, L4180–4388).
**All match in method + path shape + params**, except:

### 5.1 Mismatch ❌

- **`POST /api/v1/techstack` does not exist.** The backend only registers
  `GET /api/v1/techstack` (collection) and `GET+POST /api/v1/techstack/{ws}`.
  The frontend's `techstack.save` POSTs to `/techstack/{ws}` — which **does
  exist** (`analyze_and_store_techstack`, L4325–4328) — so the dashboard
  works; the earlier "collection-level POST" reading was wrong. **No action
  needed.** (Correction to the route-inventory pass: frontend is aligned.)

### 5.2 Caveat ⚠️ (will 400 if misused)

- **`DELETE /api/v1/models/{id}`** requires `recipe_id` **and** `request_id`
  **and** `confirm=true` (backend guard at `delete_model`, L1964–1975).
  Frontend `api.models.remove` sends `recipe_id` + `confirm` —
  `request_id` is missing → **model removal from the dashboard will 400**.
  Fix: generate a `request_id` (uuid) in the frontend call.

### 5.3 Auth edge ⚠️

- `GET /api/v1/auth-status` requires Bearer auth (only `health` and
  `local-key` are public). `AuthWarningBanner` fetches it with **raw
  `fetch`** (no header) → always 401 in authed mode; the banner logic then
  relies on the failure path. It also runs on every page load (the 401s in
  the console on every navigation are this). Fix: use `apiFetch` (gets the
  Bearer header + 401 retry) and cache the result.

### 5.4 Delete-path asymmetry (works, but inconsistent)

Reads use feature namespaces; deletes use `/workspaces/{ws}/…`:

- `memory.list` GET `/memory/{ws}/episodes` vs `memory.delete` DELETE
  `/workspaces/{ws}/memory/episodes/{id}`
- `conversations.list` GET `/conversations` vs `delete` DELETE
  `/workspaces/{ws}/conversations/{id}`
- `knowledge.list` GET `/knowledge` vs `delete` DELETE
  `/workspaces/{ws}/memory/facts/{id}`
  Backend supports both shapes — cosmetic/consistency issue only.

### 5.5 Backend routes the frontend never calls (16)

`/version`, `GET /workspaces/{id}`, `POST+DELETE /workspaces/{id}/api-key`,
`GET /providers/{id}`, `models/benchmarks/record`,
`models/benchmarks/{run_id}/status`, `models/{id}/recipes/{recipe_id}/artifacts`,
`/runtimes`, `/runtime-guides`, `memory/{ws}/embed`, `/audit/export`,
`ops/knowledge/audit`, `ops/knowledge/populate/{id}`,
`knowledge/import/docs`, `conversations/import`, `conversations/sources`.
Not bugs — but `audit/export` (CSV) would be a cheap win for the Audit page,
and `conversations/sources` would enrich the Conversations page filters.

### 5.6 Process model (important for "Gateway Metrics" page)

`brainiak api` serves **only** `/api/v1` on :7747. The gateway
(`/health`, `/v1/*`, `/dashboard`, `/metrics/*`, `/request-log`,
`/tool-events`, `/routing-decisions`) is a **separate process**
(`brainiak gateway serve`) on :7748. In web-dev mode the Vite proxy forwards
gateway paths to :7748 — so the Gateway Metrics page only works when the
gateway process is running. If it is not, every `gatewayFetch` fails. The
page should show a "gateway offline" state instead of raw errors
(`gatewayFetch` also lacks `apiFetch`'s 401-retry/auth — inconsistent).

### 5.7 Other API-layer notes

- `api.audit.list` interpolates `wsId` without `encodeURIComponent` (ids are
  safe today; still fix).
- `apiFetch` bumps `dataRevision` on every persisted mutation → `App.tsx`
  mounts `<main key={dataRevision}>` → **the whole page remounts on every
  mutation**, losing local form state. Works, but blunt; consider targeted
  invalidation later.
- `health()` (api) vs `gateway.health()` hit `/health` under two bases —
  fine, but the Vite proxy list and `gatewayFetch` paths must stay in sync
  manually (8 routes).

---

## 6. Other findings (code quality / a11y)

1. **Double ErrorBoundary**: `App.tsx` wraps with class-based
   `ErrorBoundary` and `main.tsx` already wraps the tree with
   `react-error-boundary` + `ErrorFallback`. Two different fallback UIs;
   keep one.
2. **`Graph3D` mount effect re-creates the whole force-graph instance on
   every render** (deps include `graphData`, which is rebuilt inline each
   render; the lint suppression comment claims stability that does not
   exist). Interactions like opening the node modal (`setSelectedNode`)
   tear down + rebuild the canvas. Memoize `graphData` with `useMemo` on
   the raw graph, and split the effect.
3. Node modal lacks `role="dialog"`/focus trap; Escape handler sits on a
   `tabIndex={-1}` overlay that is rarely focused → Escape usually does
   nothing. `ConfirmDialog` already has a `useFocusTrap` to copy.
4. `onEngineStop` → `zoomToFit` fires once (`firstLoad` ref); with late/empty
   data the camera never adjusts.
5. **Page persistence duplicated**: `brainiak:page` (usePersistedState) and
   the zustand persisted store both store the current page.
6. `NavPage` union is defined **3×** (`constants/navigation.ts`,
   `useDashboardStore`, `Icon.tsx` `IconName`); route paths are defined in
   **2×** (`App.tsx` + `Sidebar.tsx`). Single-source these.
7. Unused: `useBreakpoint`, `ThemeProvider`, `next-themes`, `clsx`;
   `react-error-boundary` used in one place only.
8. i18n: i18next initialized with empty resources and **zero** `t()` usage —
   remove or implement (landing site has full EN/PT/ES; dashboard is
   hardcoded English).
9. Tests: 12 files, mostly smoke. No tests for `Graph3D`, theming,
   `GlobalSearch`, `ConfirmDialog`, gateway pages. `Icon.test.tsx` covers
   16/21 icons.
10. Console shows recurring `401` noise from `AuthWarningBanner` (§5.3).

---

## 7. What is genuinely working well

- **21/21 pages render and are code-split** (React.lazy + Suspense).
- **API layer is disciplined**: Bearer auth, 401 → key refresh retry,
  typed responses, Tauri/web base switching.
- **Force-graph hardening is real**: non-finite guards in every draw path
  (the known force-graph NaN crash), hit-area paint, stale-closure fixes,
  perf mode >500 nodes. 42k nodes render fine.
- Confirm dialogs with focus traps, pagination, CSV export on Audit,
  password strength meter (modulo the missing color vars), workspace
  scoping hooks, terminal log panel with global error capture.
- Zustand store with `persist` (page + workspace survive reloads).

---

## 8. Priority fix list

| P   | Item                                                                                                                  | Where                                            |
| --- | --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| P0  | Model remove missing `request_id` → 400                                                                               | `api.ts` `models.remove`                         |
| P0  | Graph empty-state + unified workspace selector + index-status/rebuild action                                          | `GraphPage.tsx`, `useWorkspaceSelector` vs store |
| P1  | Light theme: tokenize sidebar/fields/cards/tables/snippets/buttons; dedupe `.light`; add `--err/--warn/--ok`          | `main.tsx`, `layoutStyles.ts`, `SecurityPage`    |
| P1  | `AuthWarningBanner` → `apiFetch` (kills per-page 401 noise)                                                           | `AuthWarningBanner.tsx`                          |
| P1  | GlobalSearch result click does nothing                                                                                | `GlobalSearch.tsx`                               |
| P2  | Graph3D: memoize graphData (no remount on interaction), full legend, Escape/role=dialog, dark-lock cleanup            | `Graph3D.tsx`                                    |
| P2  | Gateway Metrics offline state; `gatewayFetch` 401 parity                                                              | `api.ts`, `GatewayMetricsPage`                   |
| P2  | Single-source `NavPage` + route paths; drop duplicate page persistence                                                | navigation/store/App/Sidebar                     |
| P3  | Icon test 16→21; typed `Icons`; remove dead deps (`next-themes`, `useBreakpoint`, `ThemeProvider`, dup ErrorBoundary) | various                                          |
| P3  | Audit list `encodeURIComponent`; audit CSV export wired to `/audit/export`                                            | `api.ts`, `AuditPage`                            |

---

_Audit artifacts: live screenshot of the rendered 42k-node graph captured
during this session; network capture proving the workspace-selector
mismatch (`/api/v1/graph/brainiak-test` fetched while UI showed
"projects")._

---

## 9. Landing-page bug: wrong workspace tip (FIXED 2026-08-31)

**Found during this audit's follow-up:** the Tips page (all 3 locales)
recommended **"Start one workspace per repository"** — this contradicts the
actual Brainiak model.

**Correct model (user-confirmed):** a workspace is a **shared context space
for an ecosystem**. Repositories that share a database, belong to the same
ecosystem, or communicate with each other belong in the **same** workspace
— that is exactly how memories, facts and global knowledge flow between
them. Only genuinely independent repos should be isolated in their own
workspace.

**Fix shipped:** tip rewritten in EN/PT/ES to "Group repos by ecosystem,
not one-per-repo" with the correct guidance; landing commit `b246e52`,
production redeployed. The old text actively harmed the product's core
value proposition (cross-repo memory).

**Follow-up recommendation:** audit the rest of the landing/dashboard copy
for the same misconception (e.g., docs `workspace-isolation.md` marketing
phrasing) so every surface teaches the ecosystem model.

---

## 10. Graph performance: Obsidian-grade plan (researched)

**Current state (measured this audit):** `projects` workspace renders
42,386 nodes / 34,667 edges (~15 MB JSON) via **force-graph (Canvas2D)**
with d3-force on the main thread. Every node is a fake-3D radial-gradient
sphere painted per frame, every edge a per-frame stroke, physics + painting

- React all on one thread. Result: heavy, locked-feeling interaction.

### 10.1 What Obsidian actually does (researched, cited)

1. **Renderer = Pixi.js (WebGL).** Confirmed by an Obsidian Team moderator
   (forum: "Understanding the Graph View core"): _"Pixi.js is doing the
   rendering, everything else is custom; it used to be done with D3, but
   that was not performant enough."_ The lesson is not "use Pixi" — it is
   **decouple physics from rendering and move rendering to the GPU**.
2. **d3 was the bottleneck, not the idea.** Obsidian kept the force model
   but replaced the renderer. Our equivalent bottleneck is Canvas2D's
   CPU-bound immediate-mode painting (a draw call per node/edge per frame),
   which degrades linearly with element count, while WebGL batches
   thousands of sprites into a few draw calls.
3. **Physics off the main thread** (the real unlock): run the simulation in
   a **Web Worker** so pan/zoom/hover stay 60 fps regardless of simulation
   cost. The academic benchmark (Horak et al. 2018, "Comparing Rendering
   Performance of Common Web Technologies for Large Graphs") shows
   SVG/Canvas collapse past ~1k–5k elements while WebGL sustains
   interactive framerates.
4. **Level-of-detail & progressive disclosure**: Obsidian renders labels
   only when zoomed in, fades small nodes, and offers force/orphan filters.
   Data richness comes from _on-demand detail_, not from drawing
   everything always.
5. **GPU picking** via color-indexed hit maps (render nodes to an offscreen
   buffer where each node = unique color; read one pixel on click) — O(1)
   hover/click at any node count.

### 10.2 Recommended architecture for Brainiak (keep data richness)

| Layer            | Choice                                                                                                 | Why                                                                               |
| ---------------- | ------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------- |
| Renderer         | **WebGL batched sprites** — `@react-three/fiber` (Points/instanced mesh) or PixiJS `ParticleContainer` | thousands of nodes = 1–2 draw calls; GPU zoom/pan is a matrix op, not a re-stroke |
| Physics          | **d3-force in a Web Worker**                                                                           | simulation never blocks the UI; identical layout quality                          |
| Transfer         | Worker receives the raw graph, posts back only **x/y positions per tick** (Float32Array, transferable) | main thread never touches the 15 MB JSON; zero-copy handoff                       |
| LOD              | labels above a zoom threshold; nodes fade by `edge_count` percentile; orphan-hiding toggle             | Obsidian-style richness on demand                                                 |
| Picking          | color-index GPU picking (or R3F raycast)                                                               | O(1) hover at 100k nodes                                                          |
| Progressive load | render first ~5k nodes immediately, stream the rest                                                    | instant first paint on big workspaces                                             |
| Fallback         | keep the current Canvas2D path behind a capability check                                               | WebView2 supports WebGL2, but belt-and-suspenders                                 |

**Incremental migration path (no big-bang):**

1. **P0 quick wins on the current renderer** (hours): flat circles instead
   of radial gradients above ~2k nodes; disable per-frame link width
   effects; stop the engine after settle (`cooldownTicks` tuning);
   memoize `graphData` (fixes the remount-on-interaction bug in §6.2).
   Expected 2–3× smoother at 42k.
2. **P1 — Web Worker physics** (1 PR): move d3-force to a worker feeding
   tick positions back. UI unblocks immediately, even before the renderer
   swap.
3. **P1 — WebGL renderer swap**: add `GraphWebGL.tsx` alongside
   `Graph3D.tsx` behind a view-tab feature flag. Same data contract
   (`G3Node/G3Edge`) so `GraphPage` stays untouched. Default to WebGL when
   available.
4. **P2 — Obsidian-class features**: LOD labels, orphan/force filters, GPU
   picking, neighborhood-highlight dimming, search-to-node fly-to.

**Effort:** P0 hours; P1 ≈ 1–2 days each; P2 ≈ 2–3 days.
**Success metric:** 60 fps pan/zoom and <100 ms hover at 50k nodes on the
`projects` workspace, with the same node/edge counts as today.

### 10.3 References

- Obsidian forum — "Understanding the Graph View core" (Pixi.js rendering;
  D3 deemed not performant enough): forum.obsidian.md/t/understanding-the-graph-view-core/41020
- Horak et al. 2018 — "Comparing Rendering Performance of Common Web
  Technologies for Large Graphs": imld.de/cnt/uploads/Horak-2018-Graph-Performance.pdf
- vasturiano/force-graph (current Canvas2D engine; color-indexed picking,
  two-canvas hit testing): github.com/vasturiano/force-graph ·
  3D sibling (Three.js/WebGL): github.com/vasturiano/3d-force-graph
- PixiJS renderers overview (WebGL/WebGPU batched engines):
  pixijs.com/8.x/guides/components/renderers
- Springer 2025 — "Graph visualization efficiency of popular web-based
  libraries" (fps floor at 1k nodes, edge ratio 5):
  link.springer.com/article/10.1186/s42492-025-00193-y
