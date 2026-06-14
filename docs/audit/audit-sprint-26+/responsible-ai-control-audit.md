# Responsible AI & User Empowerment Audit

**Date:** 2026-06-14
**Auditor:** SE: Responsible AI
**Scope:** Dashboard/pages + backend crates — AI transparency, consent & control, privacy, subagent control, bias, accessibility

---

## Executive Summary

**AI Transparency Score: 42 / 100** — 🔴 Requires urgent attention

| Dimension | Score | Status |
|-----------|-------|--------|
| AI Transparency | 5/25 | 🔴 Critical gaps |
| AI Consent & Control | 8/25 | 🔴 Critical gaps |
| Privacy & Data | 10/25 | 🟡 Partial |
| Subagent Control | 12/25 | 🟡 Partial |
| Bias & Fairness | 4/10 | 🔴 Critical gaps |
| Accessibility for AI | 3/10 | 🔴 Critical gaps |

**Key Finding:** The backend implements strong policy primitives, but the dashboard either hides these controls or does not wire them to the backend. Users cannot see which AI model is being used, cannot cancel running agents, cannot configure subagent tool permissions, and the HITL approval queue is in-memory only (not persisted).

---

## 1. AI Transparency (Score: 5/25)

| # | What users SHOULD see | Current State | Gap |
|---|----------------------|---------------|-----|
| 1 | Which AI model is being used | ❌ Not shown in ContextPackPage | Model identity hidden |
| 2 | Intent classifier confidence + reasoning | ⚠️ Confidence % shown, no keyword reasoning | Confidence is black-box |
| 3 | LLM payload preview (what will be sent) | ❌ No preview | Users blind to what LLM receives |
| 4 | Token usage per provider | ❌ Not shown | No cost visibility |
| 5 | Budget enforcement — what was dropped and why | ❌ `tokens_dropped` not rendered | Users don't know what was excluded |

## 2. AI Consent & Control (Score: 8/25)

| # | Control | Status | Gap |
|---|---------|--------|-----|
| 6 | Opt-out of intent classification | ❌ Not possible | Default-on, no toggle |
| 7 | Opt-out of automatic embeddings | ❌ Not possible | No consent |
| 8 | Control which providers receive data | ❌ No provider allowlist UI | All providers receive everything |
| 9 | Cancel a running agent | ❌ No cancellation mechanism | Agents run to completion or fail |
| 10 | Set max steps per agent | ⚠️ Exists in `ManagedAgentProfile` | Not exposed in Dashboard |
| 11 | Configure per-agent context budget | ⚠️ Exists in backend | Not in Dashboard |

## 3. Privacy & Data (Score: 10/25)

| # | Control | Status | Gap |
|---|---------|--------|-----|
| 12 | Privacy notice visible | ✅ In Settings page | Good |
| 13 | Telemetry opt-in/opt-out | ⚠️ Toggle exists, may not persist | Not wired to backend |
| 14 | Clear telemetry data | ❌ Button is no-op (clears local state only) | Broken |
| 15 | Control conversation import per source | ❌ Auto-imports all detected sources | No per-source consent |
| 16 | See and override PII redaction | ⚠️ PII results shown, override is stub | Override not wired |
| 17 | See what data was sent to LLM providers | ❌ No provider request log in Dashboard | No visibility |

## 4. Subagent Control (Score: 12/25)

| # | Control | Status | Gap |
|---|---------|--------|-----|
| 18 | See all 4 agent roles | ❌ Only ContextLibrarian + SafeCoder visible | ErrorLogSummarizer + PatchReviewer hidden |
| 19 | Create custom agent profiles | ❌ Not possible in Dashboard | CLI-only |
| 20 | Set tool allow/deny per subagent | ❌ No UI | Policy exists in backend |
| 21 | Set provider per subagent | ❌ No UI | Configuration exists |
| 22 | View agent run history | ❌ No page | `AgentRunResult` exists in backend |

## 5. Bias & Fairness (Score: 4/10)

| # | Issue | Status |
|---|-------|--------|
| 23 | Intent classifier in non-English | ⚠️ PT/ES/FR/DE keywords added in Sprint 25 |
| 24 | Custom intent categories | ❌ Hardcoded — 8 intents only |
| 25 | Language preference setting | ❌ Not available |
| 26 | Non-Latin script support (CJK, Arabic) | ❌ Not supported |

## 6. Accessibility for AI Features (Score: 3/10)

| # | Issue | Status |
|---|-------|--------|
| 27 | AI features keyboard-navigable | ❌ GlobalSearch results not keyboard-accessible |
| 28 | ARIA-live for streaming AI responses | ❌ No live region for streaming |
| 29 | Keyboard shortcuts for approval | ❌ No shortcuts for approve/deny |
| 30 | Error states in AI features are clear | ❌ Generic string errors |

---

## Top 5 Critical Gaps

| # | Gap | Priority |
|---|-----|----------|
| 1 | No agent cancellation — agents run to completion with no user override | 🔴 P0 |
| 2 | Agent run history hidden — Full step traces exist in backend, never surfaced | 🔴 P0 |
| 3 | HITL approval queue is in-memory — Lost on restart | 🔴 P0 |
| 4 | Model identity hidden — Users don't know which AI is processing their data | 🔴 P0 |
| 5 | PII override is a stub — Users can see redacted content but cannot unredact | 🟡 P1 |

---

## Recommendations

### P0 (Sprint 26)
1. Add agent cancellation (tokio::select! with abort handle)
2. Create Agent Run History page showing step traces
3. Persist HITL approval queue to SQLite
4. Show active model name/version in ContextPackPage

### P1 (Sprint 27)
5. Wire PII override to backend
6. Add provider request log in Dashboard
7. Wire telemetry toggle to backend
8. Expose all 4 agent roles in SubagentsPage

### P2 (Sprint 28)
9. Add opt-out toggles for intent classification and embeddings
10. Add keyboard shortcuts for approval queue
11. Add ARIA-live for streaming AI responses
12. Add structured AI error messages with retry suggestions