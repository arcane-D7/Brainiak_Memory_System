# UX / Design Audit Report: Brainiak Memory System — Sprint 20

> **Date:** 2026-06-13
> **Auditor:** SE: UX Designer (Accessibility & Frontend Specialist)
> **Scope:** Dashboard React 19 + Vite SPA, Tauri 2 Desktop App
> **Previous Audit:** audits/UX-DESIGN-AUDIT.md (v0.3.0, 2026-06-12)
> **Sprint Under Review:** Sprint 20 (Security Hardening Phase 2)
> **Version Audited:** v0.3.0-sprint20

---

## Executive Summary

Sprint 20 was a security-hardening sprint with zero frontend feature work. No new UI pages, no new components, no accessibility fixes landed. The Dashboard remains at the same maturity level as v0.3.0. All 15 UX findings from the previous audit remain unaddressed. The only material frontend delta is the force-graph (2D Canvas) replacement of the WebGL/Three.js library — a ~1.3MB bundle reduction.

**Overall Grade: C+ (unchanged from v0.3.0)**

### Sprint 20 Delta Summary
| Area | v0.3.0 Status | Sprint 20 Status | Change |
|------|---------------|-------------------|--------|
| Accessibility (WCAG AA) | 8 HIGH findings | All 8 persist | ❌ No change |
| Design System | Ad-hoc tokens | Ad-hoc tokens | ❌ No change |
| i18n | resources: {} | Still resources: {} | ❌ No change |
| Bundle Size | ~500KB WebGL | 2D Canvas, ~1.3MB saved | ✅ Improved |
| Sprint 19 UX Issues | 15 findings | 15 findings, 0 fixed | ❌ No change |

---

## 1. Accessibility Assessment (WCAG 2.1 AA)

### 1.1 Keyboard Accessibility — HIGH SEVERITY
- GlobalSearch results remain keyboard-inaccessible (non-focusable div elements)
- Sidebar workspace select unlabeled
- No :focus-visible styles on nav-item, btn, btn-ghost, btn-danger
- Graph NodeModal lacks focus-trap implementation

### 1.2 Screen Reader Support — HIGH SEVERITY
- No aria-live regions for dynamic content
- Emoji-only status indicators without role="img" or aria-label
- Canvas2D force-graph has no textual alternative
- Table headers lack scope="col"

### 1.3 Color & Contrast — MEDIUM-HIGH
- --t3 text contrast fails WCAG AA (~3.5:1, requires 4.5:1)
- prefers-reduced-motion not respected for animations
- Color-only status indicators in AuditPage

### 1.4 Form Labels — MEDIUM
- Placeholder-only inputs in SettingsPage and SecurityPage
- Error messages not programmatically associated

---

## 2. Design System Consistency

### 2.1 Visual Hierarchy
- OKLCH color tokens used consistently across all pages
- Light theme fully implemented
- Issues: undefined --blue/--purple vars, mixed CSS approaches, unsystematic font sizing

### 2.2 Atomic Design
- Hierarchy correctly mapped but molecules/organisms don't reuse Button atom
- Missing templates layer (empty directory)
- No Input, Select, Card, or DataTable atoms

### 2.3 Component Reusability
- No Card, StatStrip, or Table components — pages copy-paste patterns
- No Storybook

---

## 3. Information Architecture
- 17 pages in flat sidebar is overwhelming
- No breadcrumbs, favorites, or recently used
- PageHead prefix (sys.01–sys.11) is cryptic
- Knowledge page is 1500+ lines (monolithic)
- Settings page has no grouping tabs
- Empty states are mixed quality

---

## 4. Responsiveness — NOT IMPLEMENTED
- useBreakpoint hook exists but unused
- Sidebar is fixed-width (212px) with no collapse
- No mobile navigation
- Tables overflow on narrow viewports

---

## 5. State Management
- Zustand with persist middleware, correct selectors
- No React Query — bare fetch in useEffect
- api.ts silently ignores errors (.catch(() => {}))
- No loading skeleton states

---

## 6. Loading & Error States
- PageFallback shows "Loading…" text only
- No skeleton placeholders → CLS
- Inconsistent error display patterns
- No global error toast system
- No retry mechanism on API failures
- No confirmation dialog on workspace/provider deletion

---

## 7. Frontend Performance
- Graph library reduced from Three.js to Canvas2D (~1.3MB savings)
- Code splitting via React.lazy for all pages
- No bundle analysis configured
- Unused i18n dependencies inflate bundle
- No request deduplication or caching

---

## 8. Desktop UX (Tauri v2)
- No system tray UI specification
- No window management controls
- ThemeProvider.tsx is a no-op
- Dashboard lacks native feel

---

## 9. Graph Visualization UX
- 2D Canvas migration solved major problems
- Not keyboard-accessible
- No zoom controls for keyboard users
- Node label truncation at 24 chars unconditionally
- No LOD system for 1000+ nodes

---

## 10. Internationalization
- Framework installed but resources: {} — zero translations
- No RTL considerations
- Date formats not localized

---

## 11. Test Coverage
- Atom tests exist and pass
- No integration tests for pages or user flows
- No accessibility tests (axe-core)

---

### Security Cross-Review (by SE: Security)

**Date:** 2026-06-13

#### 🔴 HIGH: Keyboard-Inaccessible GlobalSearch Is a Physical Security Risk
The UX audit flags that GlobalSearch results are keyboard-inaccessible (UX-S20-001). From a security perspective, this is a **physical access risk** — a user who cannot use a mouse (e.g., due to injury, disability, or working in a constrained environment like a secure facility with mouse-disabled kiosks) cannot navigate the search interface. This may force them to rely on less secure alternatives (e.g., manually editing files instead of using the dashboard's safe abstractions). **Mitigation:** Fix keyboard navigation (tabIndex, role="listbox", arrow keys) in Sprint 21. Test with keyboard-only navigation before release.

#### 🟡 HIGH: No Confirmation Dialogs on Destructive Actions (UX-S20-006)
The audit notes missing confirmation dialogs for workspace/provider deletion. This is a **security-UX intersection** — accidental deletion of a workspace destroys audit logs, API keys, and policy settings. An attacker who gains brief access to an unlocked machine can destroy evidence. **Mitigation:** Add confirmation dialogs with secondary text explaining the scope of deletion (e.g., "This will delete 3 projects, 12 conversations, and all audit logs. This action cannot be undone.") Require typing the workspace name for confirmation.

#### 🟡 HIGH: `api.ts` Silent Errors Hide Security Events
The `.catch(() => {})` anti-pattern in dashboard API calls swallows security-relevant errors — 401 Unauthorized, 403 Forbidden, and TLS certificate failures are all invisible. If an attacker revokes a session or a certificate is compromised, the user has no indication. **Mitigation:** Implement a global error handler that: (1) logs all errors to the terminal panel, (2) forces re-authentication on 401, (3) shows a blocking modal for TLS/certificate errors, and (4) never silently ignores `.catch()`.

#### 🟡 MEDIUM: `useBreakpoint` Dead Code Could Hide Responsive Security UI
The unused `useBreakpoint` hook means the dashboard has no responsive layout. On mobile or narrow viewports, security-critical UI elements (e.g., the auth warning banner, confirmation dialogs) may be clipped or unreachable. **Mitigation:** Either implement responsive breakpoints or set a minimum window size that guarantees all security UI is visible.

#### 🟡 MEDIUM: No `aria-live` for Dynamic Security Notifications
Toast messages (`keySaved`, `settingsSaved`) are not announced to screen readers. Security-critical events (e.g., "API key saved", "Security audit complete", "Policy updated") are invisible to assistive technology users. **Mitigation:** Add `aria-live="polite"` regions for all dynamic notifications, with special priority for security-related messages.

#### 🟢 LOW: i18n `resources: {}` Means Security Messages Are Untranslatable
All hardcoded English strings include error messages and security warnings. Non-English speakers may misunderstand security prompts. **Mitigation:** Extract security-critical strings (auth warnings, confirmation text, error messages) as the first i18n batch.

#### 🟢 LOW: Graph Keyboard-Inaccessibility Hides Topology Information
The Canvas2D graph is invisible to screen readers. Security-relevant graph information (e.g., "this workspace has 5 external dependencies") is not accessible. **Mitigation:** Provide a data-table fallback for the graph with semantic markup.

**Security Verdict:** The UX accessibility gaps create **exclusionary security** — security controls that only work for some users are inherently broken. The missing confirmation dialogs and silent API errors are directly exploitable. Sprint 21 should prioritize UX-S20-001, UX-S20-006, and fixing silent `.catch()` patterns.

### AI Architecture Cross-Review (by ai-architect) — 2026-06-13

#### Executive Summary
The UX/Design Audit comprehensively documents accessibility failures, design system gaps, and frontend architecture issues. From an AI architecture perspective, these UX gaps are not merely cosmetic — they materially block users from safely and effectively interacting with AI-powered features. The missing keyboard navigation prevents assistive-technology users from triggering AI context packs; the lack of `aria-live` means screen-reader users are blind to streaming LLM responses; and the English-only interface excludes non-English-speaking developers from AI assistance. This cross-review reframes UX findings through the lens of AI feature usability, safety, and inclusivity.

#### AI Feature Accessibility Gaps (High Severity)

**1. `GlobalSearch` Keyboard Trap — AI Memory Search Is Inaccessible (Severity: HIGH)**
- The UX Audit correctly identifies that `GlobalSearch` results are non-focusable `<div>` elements. The AI-specific impact: GlobalSearch is the primary entry point for semantic memory search (`search_workspace_memory`) and episode retrieval. A keyboard-only user **cannot access AI-generated memory content** at all. This renders the entire episodic memory system unusable for a significant accessibility demographic.
- **Mitigation:** In `GlobalSearch.tsx`, wrap results in `<ul role="listbox">` with `<li role="option" tabIndex={-1}>`, implement arrow-key navigation, and ensure Enter triggers the same `onClick` handler that opens AI-powered detail panels.

**2. No `aria-live` — Streaming LLM Responses Are Invisible to Screen Readers (Severity: HIGH)**
- The audit flags missing `aria-live` generally. The AI-specific concern is acute: the `ConversationsPage` and `TerminalPanel` both display LLM-generated content. Without `aria-live="polite"`, screen-reader users:
  - Don't know when an AI agent starts responding
  - Don't hear the response as it streams
  - Can't tell when the agent has finished or encountered an error
- **Mitigation:** Wrap all AI response containers in `<div aria-live="polite" aria-atomic="false" aria-relevant="additions text">`. For the TerminalPanel, use `role="log"` with `aria-live="polite"`. Consider using `react-aria-live` for programmatic announcement of agent state transitions ("Agent thinking...", "Agent responded with 3 tool calls", "Agent encountered an error").

**3. No Confirmation Dialogs — Destructive AI Actions Without Safeguards (Severity: HIGH)**
- The audit notes missing confirmation dialogs for workspace/provider deletion. The AI-specific addition: **managed agent runs are not confirmed either**. A keyboard user could accidentally double-tap Enter on the SubagentsPage and launch an autonomous agent that performs up to 10 tool calls (including potential file writes) with no confirmation step.
- **Mitigation:** Require `aria-modal="true"` confirmation dialogs before launching any managed agent, with explicit keyboard-trap implementation using `react-focus-trap` or similar.

**4. `ContextPackPage` Missing Explainability UI — AI Decisions Are Opaque (Severity: MEDIUM-HIGH)**
- The UX Audit describes `ContextPackPage` as "nested cards — powerful but overwhelming." The AI architecture perspective: this page displays an AI-generated context pack, but the UI does not expose:
  - Which intent classifier result was used (or its confidence)
  - Which files were dropped by budget enforcement and why
  - Whether PII was redacted and what was found
  - Which LLM provider generated the pack (if any provider call was involved)
- A user (including a sighted one) cannot audit or understand the AI's decision-making process.
- **Mitigation:** Add an expandable "AI Details" section to `ContextPackPage` showing: classified intent, confidence, budget breakdown, PII audit panel, and provider attribution.

**5. AI Dashboard Pages Not Memoized — Unnecessary Re-render During Agent Runs (Severity: MEDIUM)**
- The UX Audit correctly flags that `App` and `PageContent` are not memoized. The AI-specific impact: when an agent runs and streams logs to the TerminalPanel, the unmemoized `App` component re-renders on every log update. This causes:
  - Unnecessary React reconciliation across all 17 lazy-loaded page chunks
  - Force-graph canvas redraws (compounding the unmemoized `Graph3D` issue the Performance Audit flagged)
  - Jank during AI streaming that degrades the perceived responsiveness of agent interactions
- **Mitigation:** Wrap `App` in `React.memo` with a stable key, and ensure `PageContent` only re-renders when `page` changes, not when unrelated store slices (logs, workspaces) update.

**6. Settings Page No Grouping — AI Provider Configuration Is Unapproachable (Severity: MEDIUM)**
- The UX Audit notes Settings has no grouping. The AI-specific concern: provider configuration (OpenAI, Anthropic, Ollama, NVIDIA NIM, etc.) is the most complex and error-prone part of the UI. Without grouping, a user configuring their first LLM provider sees a flat wall of inputs with no guidance on:
  - Which provider models support embeddings vs. chat
  - Which fields are required vs. optional per provider
  - How to test connectivity before saving
  - What certificate pinning means or how to configure it
- **Mitigation:** Group Settings into tabs: "General", "AI Providers", "Memory & Search", "Security", "Dashboard". The "AI Providers" tab should have per-provider accordion sections with inline test buttons and `aria-describedby` helper text.

**7. i18n Empty — AI Features Are Unusable for Non-English Speakers (Severity: HIGH)**
- The audit correctly flags `resources: {}`. The AI-specific impact is worse than for a static app: AI-powered features like intent classification and context pack generation are already English-biased in the backend. A Japanese developer using Brainiak experiences double exclusion:
  1. The `LexicalIntentClassifier` miscategorizes their Japanese task descriptions.
  2. The Dashboard UI is entirely in English, with no localization for AI-specific terms ("context pack", "embedding", "token budget", "policy reserve").
- **Mitigation:** Prioritize extracting AI-specific UI strings first — these are the terms users must understand to use the product effectively. Translate the Intent Labels ("implementation", "bug", "optimization", etc.) and expose them via the i18n pipeline so the classifier can return localized labels.

**8. Empty States Lack Guidance — AI Features Are Discoverable Only to Power Users (Severity: MEDIUM)**
- The audit notes poor empty states. The AI-specific concern: pages like `ContextPackPage`, `MemoryBrowserPage`, `EventMemoryPage`, and `KnowledgePage` are fundamentally about AI-generated content. When empty, they offer no guidance on:
  - How to index a workspace for the first time
  - How to record a memory event
  - How to run a managed agent
  - How to trigger semantic search
- A new user has no path to activate AI features.
- **Mitigation:** Design empty states with AI-specific onboarding CTAs: "Index your first workspace to enable AI context packs", "Record an event to build episodic memory", "Configure an AI provider to enable managed agents."

**9. TerminalPanel Animation — Motion Sensitivity During AI Streaming (Severity: MEDIUM)**
- The UX Audit flags `fadeSlideUp` without `prefers-reduced-motion`. The AI-specific concern: the TerminalPanel is where users watch AI agent execution in real time. The `fadeSlideUp` animation triggers every time the panel opens (on every page navigation if the user toggles it). For a motion-sensitive user who needs to frequently check AI agent logs, this causes repeated vestibular disruption.
- **Mitigation:** Respect `prefers-reduced-motion` for the TerminalPanel and all AI status animations (`dot-live` pulse, loading spinners, etc.).

**10. No Keyboard Shortcuts — Power Users Can't Trigger AI Features Quickly (Severity: MEDIUM)**
- The audit notes missing `Cmd+K`. The AI-specific addition: power users should be able to trigger context pack generation, agent launch, and semantic search via keyboard shortcuts. For an AI-augmented coding tool, keyboard-driven AI invocation is a core productivity feature.
- **Mitigation:** Add `Cmd/Ctrl+Shift+P` for AI command palette (inspired by VS Code), `Cmd/Ctrl+Shift+K` for quick context pack generation, `Cmd/Ctrl+Shift+M` for memory search.

#### Design System Gaps Affecting AI Features

| Missing Component | AI Feature Impacted |
|-------------------|---------------------|
| `Skeleton` | AI loading states (context pack preparing, agent thinking) |
| `Card` | Context pack result display (currently nested `<div>` soup) |
| `Modal` (focus-trapped) | Agent approval dialogs, provider error details |
| `Badge` with icons | AI status indicators ("Embedding", "Classifying", "Agent Running") |
| `Progress` | Token budget usage visualization |
| `Tooltip` | AI term explanations ("RRF", "BM25", "Token Budget") |

#### Accessibility → AI Safety Mapping

The UX accessibility gaps have direct implications for AI safety:
- A user who cannot see color-only status indicators (WCAG 1.4.1) may not notice when an agent is in a "denied" state vs. "running" state.
- A user who cannot perceive motion (WCAG 2.3.3) may not notice the `dot-live` pulse that indicates an agent is still active.
- A user who cannot navigate by keyboard (WCAG 2.1.1) cannot reach the agent approval dialog if it does appear, leaving autonomous AI actions unreviewed.

**Conclusion:** The UX Audit's call to action — "Fix keyboard navigation, contrast, and motion in Sprint 21" — should be treated as an **AI safety prerequisite**, not just a cosmetic polish item.

#### Recommendations
1. **Block all new AI Dashboard features on accessibility gates** — require axe-core + keyboard-only tests for any new agent/chat/context-pack UI before merge.
2. **Add AI-specific ARIA patterns** — `aria-live` for streaming responses, `role="status"` for agent state, `aria-modal` for approval dialogs.
3. **Group Settings by AI/non-AI** — separate "AI Providers" into its own tab with inline connectivity testing.
4. **Design AI empty states with onboarding CTAs** — guide users to activate indexing, memory recording, and agent configuration.
5. **Extract and translate AI terminology first** — prioritize i18n for terms users must understand to use AI features safely.
