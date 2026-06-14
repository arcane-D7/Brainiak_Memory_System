# Sprint 28: AI Transparency & Production Polish

> **Date:** 2026-06-14
> **Sprint:** 28
> **Theme:** Complete AI transparency, consent controls, and Dashboard production polish
> **Duration:** 2 weeks
> **Dependencies:** Sprint 27 (Agent Control & Missing Pages)
> **Status:** ⏳ Planned
> **Audit Reference:** docs/audit/audit-sprint-26+/responsible-ai-control-audit.md, docs/audit/audit-sprint-26+/ux-control-audit.md, docs/audit/audit-sprint-26+/feature-completeness-audit.md

---

## 1. Executive Summary

With security policies and agent controls in place from Sprints 26-27, Sprint 28 focuses on AI transparency, consent, and production polish. The audits found that users cannot see which AI model processes their data, cannot override PII redaction, cannot rotate provider secrets, and have no data retention controls.

**Target:** Dashboard feature coverage from 75% → 85%

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Wire PII override to backend | Override button actually works | UX #9, RAI |
| G2 | Provider secret rotation UI | Masked view + rotate button | SEC, Feature |
| G3 | AI transparency: model identity + confidence reasoning + payload preview | Users can see what LLM receives | RAI #1-5 |
| G4 | AI consent toggles (intent, embeddings) | Opt-out available for both | RAI #6-8 |
| G5 | Keyboard shortcuts for Approval Queue | Alt+A approve, Alt+D deny | RAI #28 |
| G6 | Data retention TTL settings + workspace export | TTL config + export button | SEC #34, #33 |
| G7 | Provider request log in Dashboard | Recent LLM calls visible with tokens/latency | RAI #17 |

---

## 3. Technical Specification

### UX-2801: Wire PII Override to Backend

**Files:** ContextPackPage.tsx, brainiak-api

**Problem:** PII override button is a // TODO stub. Users can see redacted content but cannot unredact.

**Solution:** POST /api/context/pii-override {workspace, file, line, pii_type}. Store overrides in SQLite. Respect on next context pack generation.

**Acceptance:** PII override button works. Overrides persist. Audit logged.

### UX-2802: Provider Secret Rotation UI

**Files:** ProvidersPage.tsx

**Problem:** Provider secrets encrypted at rest but no way to view (masked) or rotate from Dashboard.

**Solution:** Masked view (sk-****...****), copy button, rotate button (generates new key, encrypts, stores).

**Acceptance:** Masked view. Copy button. Rotate generates new key. Audit logged.

### RAI-2801: AI Transparency in Dashboard

**Files:** ContextPackPage.tsx

**Problem:** No model identity, intent reasoning, or LLM payload preview.

**Solution:** Model badge (provider+model). Intent matching keywords display. Payload preview expandable.

**Acceptance:** Model shown. Keywords shown. Payload preview.

### RAI-2802: AI Consent Toggles

**Files:** SettingsPage.tsx

**Problem:** No opt-out for intent classification or embeddings.

**Solution:** Toggles: "Use AI intent classification", "Auto-compute embeddings". Default ON. Persist to backend.

**Acceptance:** Toggles work. Disabling stops classification/embedding.

### RAI-2803: Keyboard Shortcuts for Approval Queue

**Files:** ApprovalQueue.tsx

**Solution:** Alt+A = approve first pending. Alt+D = deny first pending. Show shortcuts in button labels.

**Acceptance:** Shortcuts work. Visual hints visible.

### UX-2803: Data Retention TTL + Export

**Files:** SettingsPage.tsx, brainiak-storage

**Problem:** No retention controls. No data export.

**Solution:** TTL fields (days, 0=forever) for episodes, facts, conversations, telemetry. Cleanup job. Export workspace button (JSON).

**Acceptance:** TTLs configurable. Cleanup runs on schedule. Export downloads JSON.

### UX-2804: Provider Request Log

**Files:** AuditPage.tsx or new ProviderLogPage.tsx

**Problem:** Provider audit logging exists (Sprint 23) but no Dashboard view.

**Solution:** New tab/section showing recent LLM calls: provider, model, tokens, latency, finish_reason, error. Filter by provider, date.

**Acceptance:** LLM calls visible. Filterable. Token counts shown.

---

## 4. Story Points

| Ticket | Points |
|--------|--------|
| UX-2801: PII override API | 5 |
| UX-2802: Provider secret rotation | 5 |
| RAI-2801: AI transparency | 8 |
| RAI-2802: AI consent toggles | 5 |
| RAI-2803: Keyboard shortcuts | 3 |
| UX-2803: Data retention + export | 8 |
| UX-2804: Provider request log | 5 |
| **Total** | **39** |

## 5. Deferred to Post-v1.0

| Ticket | Reason |
|--------|--------|
| MCP Tool Inspector page | Lower priority |
| Desktop/Tauri native features | Platform-specific |
| Multi-language AI classifier | Backend complexity |
| ARIA-live for streaming AI | Accessibility debt |
| Session management/MFA | Enterprise feature |
