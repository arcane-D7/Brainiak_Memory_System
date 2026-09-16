# Sprint 91 — Interactive Orb: per-project visual exploration (HTML/CSS/JS)

## Sprint Metadata

| Field                 | Value                                              |
| --------------------- | -------------------------------------------------- |
| **Sprint Name**       | Interactive Orb — canvas-2D per-project exploration UI |
| **Sprint Goal**       | Replace the heavy 3D galaxy with a light, per-project, single-kind-at-a-time orb explorer built in pure HTML/CSS/JS (canvas 2D, zero new deps), with sequential navigation and a node context modal. |
| **Duration Estimate** | ~1 week                                            |
| **Priority**          | P0                                                  |
| **Sprint Type**       | UX + Architecture                                   |
| **Primary Owner**     | Brainiak core team                                  |
| **Source**            | User request 2026-09-16: "um orb por projeto, um tipo de node por vez, modal de contexto com abrir documento, navegação sequencial" (inspired by HorizonX Working Orb) |
| **Depends On**        | Sprint 88 (bare shell, view host), Graph3DPage learnings (perf constraints) |
| **Status**            | ✅ Complete                                       |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Design Contract (from the approved proposal)

- **Pure HTML/CSS/JS**: canvas 2D orb, no WebGL, no new dependencies.
- **One kind at a time**: a single active mode (Files / Symbols / Themes / Memories / Docs), never mixing kinds in one render.
- **One orb per project**: level 0 = project orbs (others fade out, the chosen orb opens fullscreen).
- **Node click → context modal** with "open document" (second modal) and "show related" (sequential navigation into the edge's mode).
- **Sequential navigation**: breadcrumb stack + back/forward, keyboard-driven.
- **Perf**: deterministic hash layout, LOD sampling ≥ ~2.5k particles, RAF on demand, CPU idle ≈ 0%, dark Restrained theme with 1 accent per mode, ease-out expo motion.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### O91-001 — Orbit engine: node kinds + deterministic layout

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | O91-001                   |
| **Title**            | nodeKinds catalog + orbitLayout (canvas 2D math) |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Status**           | ✅ Complete             |

#### Context

The orb renders one kind at a time. `nodeKinds.ts` defines the mode catalog (label, OKLCH accent, data source, LOD cap). `orbitLayout.ts` computes deterministic positions from a node id hash (stable across reloads; nodes never "teleport" on mode switch). Pure functions, no React.

#### Acceptance Criteria

- [ ] `nodeKinds.ts`: Files (default) / Symbols / Themes / Memories / Docs modes, each with 1 accent color, source selector, LOD cap, keyboard list label.
- [ ] `orbitLayout.ts`: stable hashed positions (same id → same position), O(N), returns typed arrays; unit tests for stability and bounds.
- [ ] No new dependencies; canvas 2D only.
- [ ] Run the health check command successfully.

### O91-002 — OrbitCanvas engine (canvas 2D)

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | O91-002                   |
| **Title**            | OrbitCanvas: tilted rings, particles, RAF-on-demand, hit test |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Status**           | ✅ Complete             |

#### Context

The visual engine: ghosted sphere, tilted orbital rings, particles tracing them (HorizonX concept), LOD sampling, hover hit-test, click emission, slow idle rotation with pause on interaction, RAF only when there is state to draw. Accessible: `role="application"`, `aria-label`, keyboard list overlay.

#### Acceptance Criteria

- [ ] Ghosted sphere + 2-3 tilted rings + particles with per-mode accent; size weight ∝ meaning (small files, larger symbols), no mixing kinds.
- [ ] LOD: deterministic sample ≥ ~2.5k particles; badge shows true count + "sample" note.
- [ ] RAF on demand: idle cost ≈ 0%; rotation pauses on hover/interaction; no layout thrash (typed arrays, `will-change`).
- [ ] Hover tooltip (mono, truncated), click → `onSelectNode(id)`, ESC clears.
- [ ] Canvas `role="application"` + aria-label; keyboard list (hidden `<ul>`) for Tab/Enter.
- [ ] Unit tests: hit test returns expected node id; LOD keeps =< cap.
- [ ] Run the health check command successfully.

### O91-003 — Navigation store + ProjectOrbGrid

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | O91-003                   |
| **Title**            | useOrbitStore (navigate stack) + project orb grid (level 0) |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | L                         |
| **Status**           | ✅ Complete             |

#### Context

`useOrbitStore` holds the sequential navigation stack (`{mode, rootNodeId|null}`), level (workspace → project → node), selection, and mode. `ProjectOrbGrid` renders one orb per project on the current workspace: orbs vary in size ∝ count, ring color by dominant language (techstack), project name as rotating tag (not centered card), assymetric purposeful layout. Click on an orb = others fade out, choosen orb opens fullscreen.

#### Acceptance Criteria

- [ ] Store: `level`, `stack`, `current`, `goProject`, `goMode`, `focusNode`, `back`, `forward`, `reset` — all navigable and persistent in React state, unit-tested.
- [ ] Grid: as many orbs as projects (or single orb for a workspace without projects); real counts ready from graph per kind.
- [ ] Fade-out/scale of unselected orbs (200ms ease-out-expo), fullscreen open of selected orb.
- [ ] Empty state teaches: "No projects yet — discover projects" with action; loading skeleton per orb.
- [ ] Run the health check command successfully.

### O91-004 — NodeContextModal + document modal

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | O91-004                   |
| **Title**            | Context modal (resume + open doc + related) + doc modal |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Status**           | ✅ Complete             |

#### Context

Clicking a node opens a context modal (focus trap, ESC/backdrop close): node name, kind, path, edge count, summary. Actions: "Open document" (second modal with file/document content from the API), "Show memories about" (sequential navigation: root node + memories mode), "Show related" (edge kind → next mode with root context). Breadcrumb at top of the page mirrors the stack.

#### Acceptance Criteria

- [ ] Modal: `role="dialog"`, `aria-modal`, focus trap (reuse `useFocusTrap`), ESC + backdrop close, no double tooltip-over-selected.
- [ ] "Open document": second modal with content (mono, scrollable, syntax-ish highlightless), error state if file missing.
- [ ] "Show memories"/"Show related": pushes `{mode, rootNodeId}` on the stack; orb re-renders with that mode only; back returns to previous mode.
- [ ] Breadcrumb: truncation mono + `title`, max 3 levels visible with `…`, clickable crumbs, back/forward buttons.
- [ ] Empty/error states inside modal for missing summary/doc.
- [ ] Run the health check command successfully.

### O91-005 — OrbitPage + routing + accessibility polish

| Field                | Value                     |
| -------------------- | ------------------------- |
| **Ticket ID**        | O91-005                   |
| **Title**            | /orbit route, shell nav entry, a11y/impeccable final pass |
| **Priority**         | P0                        |
| **Type**             | Feature                   |
| **Estimated Effort** | M                         |
| **Status**           | ✅ Complete             |

#### Context

Adds `/orbit` route + nav entry ("Orbit") alongside Code Galaxy, wraps in the existing lazy Suspense + ErrorBoundary pattern, `PageHead` with `sys.*` prefix. Final pass applies the impeccable product-register rules: no AI tells, no em-dashes in copy, mono uppercase labels, consistent component vocabulary, WCAG contrast verified against the dark theme.

#### Acceptance Criteria

- [ ] Route `/orbit` lazy-loaded in `App.tsx`; nav entry in `Sidebar` + `navigation.ts`; `PageHead` prefix consistent.
- [ ] Keyboard: Tab traverses nodes (hidden list), Enter opens modal, ESC closes, arrows pan/zoom where applicable.
- [ ] Impeccable audit passed (score recorded in this ticket), fixes applied pre-commit.
- [ ] Copy follows product register: no em-dashes, no restated headings, labels earn their place.
- [ ] Run the health check command successfully.

---

## Delivery Record

| Item               | Result                                                                 |
| ------------------ | ---------------------------------------------------------------------- |
| **O91-001**        | `nodeKinds.ts` + `orbitLayout.ts` + 2 test files (26 tests total)      |
| **O91-002**        | `OrbitCanvas.tsx`: tilted rings, particles, RAF-on-demand, hit test, visibilitychange pause, mini-orb 1/3 cadence |
| **O91-003**        | `useOrbitStore.ts` + `ProjectOrbGrid.tsx` (+ store tests)              |
| **O91-004**        | `NodeContextModal.tsx` + `DocModal`, focus trap, related/memories push |
| **O91-005**        | `OrbitPage.tsx` (route `/orbit`), nav entry, a11y pass                 |
| **Health Check**   | ALL PASSED twice (pre- and post-impeccable fixes): CHECK, RUST-TEST (1738), CLIPPY, BOUNDARY, AUDIT, TSC, DASH-TEST (98 incl. 26 orb), BIOME, JS AUDIT |
| **Impeccable Audit** | **16/20 Good** (A11y 3, Perf 3, Theming 4, Responsive 3, Anti-Patterns 3). P1 focus-visible rings, P2 RAF cadence + visibility pause, P2 modal flex overflow applied pre-commit. |
