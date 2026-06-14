# Audit Sprint 26+ — Dashboard User Control

**Date**: 2026-06-14
**Status**: 📌 Active
**Scope**: Comprehensive dashboard audit for user control over all system aspects

---

## Audit Reports

| Report | Auditor | Grade | Key Finding |
|--------|---------|-------|------------|
| [UX Control Audit](./ux-control-audit.md) | SE: UX Designer | **D+** | 14+ backend features have zero Dashboard UI; 3 dead UI controls |
| [Feature Completeness Audit](./feature-completeness-audit.md) | SE: Architect | **58%** | 5 HIGH-severity gaps: security, sync, subagents, audit, agents |
| [Security Control Audit](./security-control-audit.md) | SE: Security | **29%** | Policy engine invisible; passwords SHA-256; no audit filters |
| [Responsible AI Control Audit](./responsible-ai-control-audit.md) | SE: Responsible AI | **42/100** | No agent cancellation; HITL in-memory only; model identity hidden |

---

## Consolidated Findings

### Top 10 Critical Gaps Across All Audits

| # | Finding | Audits | Severity |
|---|---------|--------|----------|
| 1 | **No Policy Editor** — 12-field WorkspacePolicy is read-only static HTML | UX, Feature, Security | 🔴 CRITICAL |
| 2 | **No Sync Configuration page** (5 providers available, zero UI) | Feature, UX | 🔴 CRITICAL |
| 3 | **No confirmation dialogs** on ANY destructive action | UX, Security | 🔴 CRITICAL |
| 4 | **No per-record deletion UI** (episodes, facts, conversations) | UX, Security, Feature | 🔴 HIGH |
| 5 | **No agent run history or cancellation** | RAI, UX, Feature | 🔴 HIGH |
| 6 | **SHA-256 password hashing** instead of Argon2id in settings | Security | 🔴 HIGH |
| 7 | **HITL approval queue is in-memory only** (not SQLite-persisted) | RAI, Security | 🔴 HIGH |
| 8 | **No audit trail filters or export** | Security, Feature, UX | 🟡 HIGH |
| 9 | **3 dead UI controls** (PII override stub, telemetry no-op, clear-data no-op) | UX, RAI | 🟡 HIGH |
| 10 | **No subagent profile editing** in Dashboard (create/edit/delete) | Feature, RAI | 🟡 HIGH |

### Dashboard Feature Coverage: 58% → Target 85%

| Category | Current | Sprint 26 | Sprint 27 | Sprint 28 |
|----------|---------|-----------|-----------|-----------|
| Backend ↔ Dashboard parity | 58% | 65% | 75% | 85% |

---

## Detailed Breakdown by Audit Dimension

### UX Control Audit (Grade: D+)

| Category | Grade | Top Issues |
|----------|-------|-----------|
| Missing Controls | F | 14+ backend features without Dashboard UI |
| Dead UI | D | 3 controls that don't work (PII override, telemetry, clear data) |
| Data Visibility | C | PII results hidden, budget dropped files hidden |
| Destructive Actions | D | Zero confirmation dialogs anywhere |
| Policy Control | F | WorkspacePolicy (12 fields) is read-only HTML |

### Security Control Audit (Score: 29%)

| Category | Present | Partial | Missing |
|----------|---------|---------|---------|
| Auth & Access | 2 | 1 | 6 |
| Policy Management | 1 | 1 | 7 |
| Encryption & Secrets | 1 | 1 | 4 |
| Audit & Monitoring | 3 | 0 | 5 |
| Data Control | 3 | 0 | 4 |
| **Total** | **10** | **3** | **26** |

### Responsible AI Audit (Score: 42/100)

| Dimension | Score | Top Issues |
|-----------|-------|-----------|
| AI Transparency | 5/25 | Model identity hidden, no payload preview, no confidence reasoning |
| AI Consent & Control | 8/25 | No agent cancellation, no opt-out for classification/embeddings |
| Privacy & Data | 10/25 | PII override is stub, no provider request log |
| Subagent Control | 12/25 | Only 2/4 roles exposed, no custom profiles, no tool allow/deny UI |
| Bias & Fairness | 4/10 | Non-Latin scripts unsupported, intents hardcoded |
| Accessibility for AI | 3/10 | No ARIA-live for streaming, no keyboard shortcuts for approvals |

---

## Recommended Sprint Plan

### Sprint 26: Security & Policy (CRITICAL) — 3 weeks

| Ticket | Description | Audit Source | Priority |
|--------|-------------|-------------|----------|
| UX-2601 | Policy Editor page (tool allow/deny, HITL toggle, provider approval, sensitivity levels) | UX, Security, Feature | 🔴 P0 |
| UX-2602 | Confirmation dialogs on ALL destructive actions (delete workspace, provider, backup, memory) | UX, Security | 🔴 P0 |
| UX-2603 | Per-record delete buttons (episodes, facts, conversations) | UX, Security, Feature | 🔴 P0 |
| SEC-2601 | Fix SHA-256 → Argon2id in settings password save | Security | 🔴 P0 |
| UX-2604 | Wire telemetry toggle to backend (`POST /telemetry/opt-in`) + add telemetry viewer in Settings | UX, RAI | 🔴 P0 |
| UX-2605 | Add Sync Configuration page (5 providers: Supabase, Turso, Neon, PlanetScale, MongoDB) | Feature | 🟡 P1 |
| UX-2606 | Upgrade Audit trail with filters (type, date range, workspace) + CSV export | Security, Feature | 🟡 P1 |

### Sprint 27: Missing Pages — 2 weeks

| Ticket | Description | Audit Source | Priority |
|--------|-------------|-------------|----------|
| UX-2701 | Agent Run History page (step traces, tool calls, provider usage) | RAI, Feature | 🔴 P0 |
| UX-2702 | Agent cancellation (tokio::select! with cancellation channel) | RAI | 🔴 P0 |
| UX-2703 | HITL approval queue → SQLite persistence (replace Mutex<Vec>) | RAI, Security | 🔴 P0 |
| UX-2704 | Subagent create/edit/delete UI with tool deny lists and provider assignments | Feature, RAI | 🟡 P1 |
| UX-2705 | Sandbox Tasks page (custom task CRUD with timeout/validation) | Feature | 🟡 P1 |
| UX-2706 | Per-workspace API key management in Security page | Security | 🟡 P1 |

### Sprint 28: Polish & Transparency — 2 weeks

| Ticket | Description | Audit Source | Priority |
|--------|-------------|-------------|----------|
| UX-2801 | PII override API (wire the stub to backend) | UX, RAI | 🟡 P1 |
| UX-2802 | Provider secret rotation UI (masked view + rotate button) | Security, Feature | 🟡 P1 |
| RAI-2801 | AI transparency: model identity in context pack, confidence reasoning, payload preview | RAI | 🟢 P2 |
| RAI-2802 | AI consent: opt-out toggles for intent classification and embeddings | RAI | 🟢 P2 |
| RAI-2803 | Keyboard shortcuts for Approval Queue (Alt+A approve, Alt+D deny) | RAI | 🟢 P2 |
| UX-2803 | Data retention TTL settings + workspace export | Security, Feature | 🟢 P2 |

---

## Dashboard Feature Coverage Progress

```
Before Sprint 26+: ~58% feature coverage
After Sprint 26:  ~65% (+ policy editor, confirmation dialogs, delete buttons, 
                         telemetry wire, sync page, audit filters)
After Sprint 27:  ~75% (+ agent history, agent cancel, HITL persistence,
                         subagent edit, sandbox tasks, API key management)
After Sprint 28:  ~85% (+ PII override, secret rotation, AI transparency,
                         consent toggles, keyboard shortcuts, retention)
```

---

## Backlog (Post-v1.0)

- MCP Tool Inspector page (31+ tools)
- Desktop/Tauri native features (tray menu, window state, context menus)
- Multi-language AI intent classifier (currently English + PT/ES/FR/DE keywords)
- Accessibility: ARIA-live for streaming AI responses