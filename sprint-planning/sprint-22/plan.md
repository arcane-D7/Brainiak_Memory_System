# Sprint 22 — Dashboard UX: Responsive, Accessibility, Internationalization

> **Date:** 2026-06-12
> **Sprint:** 22
> **Theme:** Dashboard UX — Responsive breakpoints, a11y fixes, dark/light theme toggle, i18n, and error boundaries
> **Duration:** 2 weeks
> **Dependencies:** Sprint 21 (Dashboard v0.2 stabilisation)
> **Status:** Complete

---

## Meta

| Field | Value |
|-------|-------|
| Date | 2026-06-12 |
| Commit | TBD |
| Status | Complete |
| Audit Source | Internal UX audit (June 2026), Biome lint report, health-check outputs |

---

## 1. Executive Summary

The Brainiak Desktop Dashboard currently has **five critical UX gaps** identified in the June 2026 internal audit:

1. **No responsive breakpoints** — 17 pages rendered with a fixed 212px sidebar break below ~900px viewport, making the app unusable on tablets and small laptops.
2. **14 Biome `biome-ignore` suppressions for a11y** — 13 instances of `noArrayIndexKey` and 4 instances of `a11y/noStaticElementInteractions` are silenced rather than fixed, violating WCAG 2.1 AA targets.
3. **No theme toggle** — `theme: "dark"` is hardcoded; no light mode, no system-preference detection, causing eye-strain in bright environments.
4. **No i18n** — Every UI string is hardcoded English, blocking LATAM and EU adoption.
5. **Opaque error states** — React crashes render a blank white screen; no user-friendly fallback or stack-trace disclosure.

This sprint closes all five gaps, making the dashboard **responsive, accessible, theme-aware, localised, and resilient**.

---

## 2. Goals & Objectives

| # | Goal | Measurable Outcome |
|---|------|-------------------|
| 1 | Add mobile / tablet / desktop breakpoints | Sidebar collapses to icon-only (tablet) and hamburger (mobile); 0 horizontal scroll at 360px |
| 2 | Eliminate all `biome-ignore` a11y suppressions | 0 `noArrayIndexKey` and 0 `a11y/noStaticElementInteractions` lint errors without ignores |
| 3 | Implement dark / light / system theme toggle | `next-themes` provider, localStorage persistence, `prefers-color-scheme` support |
| 4 | Add English, Portuguese, Spanish i18n | `react-i18next` with lazy namespaces, language selector in Settings |
| 5 | Add Error Boundary with friendly UX | `react-error-boundary` fallback with user message + expandable stack trace |

---

## 3. Technical Specification

### 3.1 Responsive Breakpoints & `useBreakpoint()` Hook

**Files to create**

```
apps/dashboard/src/hooks/useBreakpoint.ts
apps/dashboard/src/components/ResponsiveShell.tsx
apps/dashboard/src/components/MobileNav.tsx
apps/dashboard/src/components/Sidebar.tsx          (refactor)
```

**`useBreakpoint.ts`** (new file, ~40 lines):

```typescript
// apps/dashboard/src/hooks/useBreakpoint.ts
import { useState, useEffect } from "react";

export type Breakpoint = "mobile" | "tablet" | "desktop";

const BP_TABLET = 900;
const BP_MOBILE = 640;

export function useBreakpoint(): Breakpoint {
  const [bp, setBp] = useState<Breakpoint>(() => getBp(window.innerWidth));

  useEffect(() => {
    const onResize = () => setBp(getBp(window.innerWidth));
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  return bp;
}

function getBp(w: number): Breakpoint {
  if (w < BP_MOBILE) return "mobile";
  if (w < BP_TABLET) return "tablet";
  return "desktop";
}
```

**`ResponsiveShell.tsx`** (new file, ~60 lines):

```typescript
// apps/dashboard/src/components/ResponsiveShell.tsx
import React from "react";
import { useBreakpoint } from "../hooks/useBreakpoint";
import { Sidebar } from "./Sidebar";
import { MobileNav } from "./MobileNav";

export const ResponsiveShell: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => {
  const bp = useBreakpoint();

  return (
    <div className="grid h-screen w-screen bg-bg-primary text-fg-primary
                    grid-cols-1 grid-rows-[auto_1fr]
                    md:grid-cols-[4rem_1fr]
                    lg:grid-cols-[14rem_1fr]">
      {/* Mobile hamburger (top bar) */}
      {bp === "mobile" && (
        <MobileNav className="col-span-full" />
      )}

      {/* Sidebar: icon-only on tablet, full on desktop */}
      {bp !== "mobile" && (
        <aside className="border-r border-border-secondary overflow-y-auto">
          <Sidebar collapsed={bp === "tablet"} />
        </aside>
      )}

      <main className="overflow-y-auto p-4 md:p-6">{children}</main>
    </div>
  );
};
```

**`Sidebar.tsx` refactor** (existing file, key diff):

```typescript
// Add `collapsed?: boolean` prop
interface SidebarProps {
  collapsed?: boolean;
}

// Replace fixed width class `w-[212px]` with:
//   collapsed ? "w-16" : "w-56"  (Tailwind 4 semantic naming)
// Omit text labels when collapsed, show tooltips on hover.
```

---

### 3.2 Accessibility Fixes (`noArrayIndexKey`, `a11y/noStaticElementInteractions`)

**Audit findings:**

| Rule | Occurrences | Location pattern |
|------|-------------|----------------|
| `noArrayIndexKey` | 13 | `*.tsx` list renders using `key={index}` |
| `a11y/noStaticElementInteractions` | 4 | `<div onClick={…}>` without `role`, `tabIndex`, keyboard handler |

**Remediation:**

1. **Stable keys** — Replace `key={index}` with a stable identifier (`id`, `slug`, or SHA of the item). If the array is filtered / reordered, generate a deterministic hash.

2. **Interactive elements** — When a non-semantic element must be clickable:

```typescript
// BEFORE (biome-ignore suppression)
{/* biome-ignore a11y/noStaticElementInteractions: <explanation> */}
<div onClick={handleClick}>…</div>

// AFTER
<button
  type="button"
  className="…"          /* reset button styles via Tailwind */
  onClick={handleClick}
  aria-label={t("openDetails")}
>
  …
</button>
```

3. **`GlobalSearch` keyboard navigation** (new hook):

```typescript
// apps/dashboard/src/components/GlobalSearch.tsx
function GlobalSearch() {
  const { t } = useTranslation("common");
  const [open, setOpen] = useState(false);
  const [highlighted, setHighlighted] = useState(0);
  const results = useSearch(query);

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setHighlighted((i) => Math.min(i + 1, results.length - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setHighlighted((i) => Math.max(i - 1, 0));
      } else if (e.key === "Enter") {
        openResult(results[highlighted]);
      } else if (e.key === "Escape") {
        setOpen(false);
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [results, highlighted]);

  return (
    <div role="dialog" aria-modal="true" aria-label={t("searchModalTitle")}>
      {/* input + result list */}
    </div>
  );
}
```

4. **Focus trap in modals** — Use a new `FocusTrap.tsx` component (based on `tabbable` logic or a lightweight internal hook) so `Tab`/`Shift+Tab` cycles within the modal, and focus returns to the trigger element on close.

---

### 3.3 Theme Toggle (`next-themes`)

**Files to modify / create**

```
apps/dashboard/src/providers/ThemeProvider.tsx    (new wrapper)
apps/dashboard/src/components/ThemeToggle.tsx       (new button)
apps/dashboard/src/styles/themes.css              (light variants)
apps/dashboard/src/pages/Settings.tsx              (add selector)
```

**Install**

```bash
cd apps/dashboard
pnpm add next-themes
```

**`ThemeProvider.tsx`** (~30 lines):

```typescript
// apps/dashboard/src/providers/ThemeProvider.tsx
import { ThemeProvider as NextThemeProvider } from "next-themes";
import React from "react";

export const ThemeProvider: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => {
  return (
    <NextThemeProvider
      attribute="class"
      defaultTheme="system"
      enableSystem
      enableColorScheme
      themes={["light", "dark"]}
    >
      {children}
    </NextThemeProvider>
  );
};
```

**`themes.css`** — Add light CSS variables:

```css
/* apps/dashboard/src/styles/themes.css */
@layer base {
  :root {
    --bg-primary:   #ffffff;
    --bg-secondary: #f3f4f6;
    --fg-primary:   #111827;
    --fg-secondary: #6b7280;
    --accent:       #2563eb;
    --border:       #e5e7eb;
  }

  .dark {
    --bg-primary:   #0b0f19;
    --bg-secondary: #151c2c;
    --fg-primary:   #f9fafb;
    --fg-secondary: #9ca3af;
    --accent:       #3b82f6;
    --border:       #1f2937;
  }
}
```

**`tailwind.config.ts`** — Reference custom properties:

```typescript
// tailwind.config.ts — extend theme.colors
export default {
  theme: {
    extend: {
      colors: {
        "bg-primary":   "var(--bg-primary)",
        "bg-secondary": "var(--bg-secondary)",
        "fg-primary":   "var(--fg-primary)",
        "fg-secondary": "var(--fg-secondary)",
        accent:         "var(--accent)",
        border:         "var(--border)",
      },
    },
  },
};
```

---

### 3.4 Internationalization (`react-i18next`)

**Files to create**

```
apps/dashboard/src/i18n/index.ts
apps/dashboard/src/i18n/locales/en/common.json
apps/dashboard/src/i18n/locales/pt/common.json
apps/dashboard/src/i18n/locales/es/common.json
```

**Install**

```bash
pnpm add react-i18next i18next i18next-http-backend
```

**`i18n/index.ts`** (~50 lines):

```typescript
// apps/dashboard/src/i18n/index.ts
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import HttpApi from "i18next-http-backend";

const cachedLang = localStorage.getItem("brainiak-lang") ?? "en";

i18n
  .use(HttpApi)
  .use(initReactI18next)
  .init({
    lng: cachedLang,
    fallbackLng: "en",
    interpolation: { escapeValue: false },
    backend: {
      loadPath: "/locales/{{lng}}/{{ns}}.json",
    },
    ns: ["common"],
    defaultNS: "common",
  });

export default i18n;
```

**Lazy namespace loading:**

```typescript
// Inside a heavy page component (e.g., AuditPage.tsx)
import { useTranslation } from "react-i18next";

export default function AuditPage() {
  const { t } = useTranslation(["common", "audit"]);
  // "audit" namespace chunks load only when this component mounts
  …
}
```

**`Settings.tsx` language selector**

```typescript
// apps/dashboard/src/pages/Settings.tsx
import { useTranslation } from "react-i18next";

export default function Settings() {
  const { i18n, t } = useTranslation("common");

  return (
    <label className="flex items-center gap-2">
      <span>{t("settings.language")}</span>
      <select
        value={i18n.language}
        onChange={(e) => {
          i18n.changeLanguage(e.target.value);
          localStorage.setItem("brainiak-lang", e.target.value);
        }}
        className="…"
      >
        <option value="en">English</option>
        <option value="pt">Português</option>
        <option value="es">Español</option>
      </select>
    </label>
  );
}
```

---

### 3.5 Error Boundary with User-Friendly UX

**Files to create**

```
apps/dashboard/src/components/ErrorFallback.tsx
apps/dashboard/src/components/ErrorBoundary.tsx
```

**Install**

```bash
pnpm add react-error-boundary
```

**`ErrorBoundary.tsx`** (~40 lines):

```typescript
// apps/dashboard/src/components/ErrorBoundary.tsx
import { ErrorBoundary as ReactErrorBoundary } from "react-error-boundary";
import { ErrorFallback } from "./ErrorFallback";

export function ErrorBoundary({ children }: { children: React.ReactNode }) {
  return (
    <ReactErrorBoundary
      FallbackComponent={ErrorFallback}
      onError={(error, info) => {
        // Report to Sentry / telemetry
        console.error("Dashboard error:", error, info);
      }}
    >
      {children}
    </ReactErrorBoundary>
  );
}
```

**`ErrorFallback.tsx`** (~80 lines):

```typescript
// apps/dashboard/src/components/ErrorFallback.tsx
import React, { useState } from "react";
import { useTranslation } from "react-i18next";

interface FallbackProps {
  error: Error;
  resetErrorBoundary: () => void;
}

export const ErrorFallback: React.FC<FallbackProps> = ({
  error,
  resetErrorBoundary,
}) => {
  const { t } = useTranslation("common");
  const [showTech, setShowTech] = useState(false);

  return (
    <div
      role="alert"
      className="flex flex-col items-center justify-center min-h-screen p-6
                 bg-bg-primary text-fg-primary"
    >
      <h1 className="text-2xl font-semibold mb-2">
        {t("errorBoundary.title")}
      </h1>
      <p className="mb-6 text-center max-w-md">
        {t("errorBoundary.description")}
      </p>
      <button
        type="button"
        onClick={resetErrorBoundary}
        className="px-4 py-2 rounded bg-accent text-white mb-4"
      >
        {t("errorBoundary.retry")}
      </button>
      <button
        type="button"
        onClick={() => setShowTech((s) => !s)}
        className="text-sm underline"
      >
        {showTech ? t("errorBoundary.hideTech") : t("errorBoundary.showTech")}
      </button>
      {showTech && (
        <pre className="mt-4 p-4 rounded bg-bg-secondary text-xs overflow-auto
                         max-w-full w-[48rem] border border-border">
          {error.stack}
        </pre>
      )}
    </div>
  );
};
```

**Wrap the root**

```typescript
// apps/dashboard/src/main.tsx
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { ThemeProvider } from "./providers/ThemeProvider";
import App from "./App";

import "./i18n";           // initialise i18n before render
import "./styles/themes.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <ThemeProvider>
        <App />
      </ThemeProvider>
    </ErrorBoundary>
  </StrictMode>
);
```

---

## 4. Files to Modify / Files to Create

### New Files

| # | Path | Purpose |
|---|------|---------|
| 1 | `apps/dashboard/src/hooks/useBreakpoint.ts` | Responsive breakpoint hook |
| 2 | `apps/dashboard/src/components/ResponsiveShell.tsx` | Grid layout that switches at breakpoints |
| 3 | `apps/dashboard/src/components/MobileNav.tsx` | Hamburger top-bar for mobile |
| 4 | `apps/dashboard/src/components/ThemeToggle.tsx` | Sun / moon toggle button |
| 5 | `apps/dashboard/src/components/FocusTrap.tsx` | Modal focus management |
| 6 | `apps/dashboard/src/components/ErrorBoundary.tsx` | Wrapper around `react-error-boundary` |
| 7 | `apps/dashboard/src/components/ErrorFallback.tsx` | User-friendly fallback UI |
| 8 | `apps/dashboard/src/providers/ThemeProvider.tsx` | `next-themes` configuration |
| 9 | `apps/dashboard/src/i18n/index.ts` | i18n initialisation |
| 10 | `apps/dashboard/src/i18n/locales/en/common.json` | English strings |
| 11 | `apps/dashboard/src/i18n/locales/pt/common.json` | Portuguese strings |
| 12 | `apps/dashboard/src/i18n/locales/es/common.json` | Spanish strings |
| 13 | `apps/dashboard/src/styles/themes.css` | CSS variables for light / dark |

### Modified Files

| # | Path | Changes |
|---|------|---------|
| 1 | `apps/dashboard/src/components/Sidebar.tsx` | Add `collapsed?: boolean` prop, replace fixed `w-[212px]`, remove text labels when collapsed |
| 2 | `apps/dashboard/src/components/GlobalSearch.tsx` | Add `role="dialog"`, `aria-modal="true"`, keyboard (↑↓ Enter Escape) handlers, focus restoration |
| 3 | `apps/dashboard/src/pages/Settings.tsx` | Add language `<select>` and theme toggle |
| 4 | `apps/dashboard/src/main.tsx` | Import `ErrorBoundary`, `ThemeProvider`, `i18n` |
| 5 | `apps/dashboard/src/App.tsx` | Replace static layout with `<ResponsiveShell>` |
| 6 | `apps/dashboard/tailwind.config.ts` | Extend `colors` map to reference CSS variables |
| 7 | `apps/dashboard/src/components/WorkspaceList.tsx` | Replace `key={index}` with `key={ws.id}` |
| 8 | `apps/dashboard/src/components/ConversationList.tsx` | Replace `key={index}` with `key={conv.uuid}` |
| 9 | `apps/dashboard/package.json` | Add deps: `next-themes`, `react-i18next`, `i18next`, `i18next-http-backend`, `react-error-boundary` |
| 10 | `apps/dashboard/biome.json` | Set `a11y.noArrayIndexKey: "error"` and `a11y.noStaticElementInteractions: "error"` (zero tolerance) |

---

## 5. Acceptance Criteria (Testable Checklist)

### Responsive
- [ ] Viewport 360×640: sidebar is hidden; hamburger menu opens a drawer overlaying the main content.
- [ ] Viewport 768×1024: sidebar shows icons only (no text labels); tooltips visible on hover.
- [ ] Viewport 1440×900: sidebar shows full 14rem width with text labels and expand/collapse chevron.
- [ ] Resize window across breakpoints; layout transitions without horizontal scroll or CLS > 0.05.

### Accessibility
- [ ] `pnpm biome check` reports **0** `noArrayIndexKey` errors.
- [ ] `pnpm biome check` reports **0** `a11y/noStaticElementInteractions` errors.
- [ ] All `biome-ignore` lines referencing the two rules above are removed.
- [ ] GlobalSearch modal: `↑` / `↓` cycles results; `Enter` opens highlighted result; `Escape` closes modal and returns focus to search trigger button.
- [ ] Modal open: `Tab` cycles only within modal elements; `Shift+Tab` reverse-cycles; closing restores focus to trigger.
- [ ] Run axe DevTools on Dashboard index; 0 critical or serious issues.

### Theme
- [ ] Load dashboard with `prefers-color-scheme: light` (system settings): UI renders light palette automatically.
- [ ] Click theme toggle: switches between light and dark instantly, no flash of unstyled content.
- [ ] Reload page: previously selected theme (or system) persists via localStorage.
- [ ] `theme` attribute on `<html>` matches active theme (`class="light"` or `class="dark"`).

### i18n
- [ ] Default language is English; `localStorage` key `brainiak-lang` equals `"en"`.
- [ ] Change to Portuguese in Settings; UI strings switch without reload; `localStorage` updates to `"pt"`.
- [ ] Change to Spanish; verify at least 30 unique keys render translated text.
- [ ] Lazy namespace: navigate to Audit page, network tab shows `audit.json` fetched once and cached.
- [ ] RTL languages: HTML `dir` attribute does not break layout (preparation for future Arabic / Hebrew).

### Error Boundary
- [ ] Throw an error inside a nested component: `ErrorFallback` displays user-friendly message, not blank screen.
- [ ] Click "Retry" button: error boundary resets and re-mounts children.
- [ ] Click "Show technical details": stack trace visible in `<pre>` block.
- [ ] Verify `console.error` captured by telemetry hook (stub or Sentry).

---

## 6. Risks & Dependencies

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Tailwind v4 breaking changes for CSS variable syntax | Medium | High | Pin tailwind to `4.0.x`; verify in CI before merge |
| `next-themes` hydration mismatch (FOUC) | Medium | Medium | Use `suppressHydrationWarning` on `<html>`; store only in `localStorage`, not cookie |
| i18n lazy-loading causes test flakiness | Low | Low | Mock `i18next-http-backend` in Vitest with synchronous JSON imports |
| Removing `biome-ignore` exposes other lint cascades | Medium | Medium | Fix one file at a time; run `biome check` after each edit |
| Desktop `tauri.conf.json` `minWidth: 900` conflicts with mobile target | Low | High | Document in sprint; consider removing or lowering `minWidth` if mobile is a priority for desktop build |

### External Dependencies

- `next-themes@latest`
- `react-i18next@latest` + `i18next@latest` + `i18next-http-backend@latest`
- `react-error-boundary@latest`

### Internal Dependencies

- Sprint 21 Dashboard v0.2 stable (baseline)
- Sprint 15 Settings page skeleton (if Settings.tsx does not exist, create it as part of this sprint)

---

## 7. Story Point Estimates

| Task | Complexity | Points |
|------|------------|--------|
| 3.1 Responsive breakpoints + `useBreakpoint` + `ResponsiveShell` | Medium | 5 |
| 3.2 Accessibility fixes (13+4 biome ignores, focus traps, keyboard nav) | High | 8 |
| 3.3 Theme toggle (`next-themes`, CSS variables, Tailwind config) | Medium | 5 |
| 3.4 i18n scaffold + EN/PT/ES namespace files + Settings selector | Medium | 5 |
| 3.5 Error Boundary + fallback UX + telemetry integration | Low | 3 |
| Update `biome.json` rules to error-level zero tolerance | Low | 1 |
| Update `package.json` deps and lockfile; health-check verification | Low | 2 |
| **Total** | | **29 points** |

---

## 8. Health Check Gates

Before marking Sprint 22 complete, run `pwsh -File scripts/health-check.ps1` and verify:

- [ ] **CHECK**: `cargo check --workspace` passes.
- [ ] **RUST-TEST**: `cargo test --workspace` passes.
- [ ] **CLIPPY**: `cargo clippy --workspace -- -D warnings` passes (0 warnings).
- [ ] **TSC**: `tsc --noEmit` passes (apps/dashboard).
- [ ] **DASH-TEST**: `vitest run` passes (apps/dashboard).
- [ ] **BIOME**: `biome check` passes with **0** errors and **0** warnings.
- [ ] **TAURI** (with `-WithUI`): `cargo build -p brainiak-desktop` passes.

---

## 9. Cross-References

- **Sprint 18**: `brainiak-ast` crate — AST diagnostics feed into Error Boundary telemetry.
- **Sprint 14**: Content Egress Gateway — i18n lazy-loading uses the same lazy-chunk strategy.
- **Sprint 6**: MCP modularization — Dashboard MCP client calls should pass `Accept-Language` header based on active i18n locale.
- **Docs**: `docs/ux-audit/2026-06-dashboard-ux-audit.md` (source of the 5 issues).

---

## Delivery Notes

| # | Goal | Status |
|---|------|--------|
| 1 | Responsive breakpoints (useBreakpoint hook) | ✅ Implemented |
| 2 | a11y fixes (biome-ignore removals) | ⏭ Deferred to Sprint 23 — 30+ suppressions across 7 files |
| 3 | Theme toggle (dark/light/system) | ✅ Implemented |
| 4 | i18n (en/pt/es) | ✅ Implemented |
| 5 | Error Boundary with friendly UX | ✅ Implemented |
