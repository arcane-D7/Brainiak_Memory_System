# Sprint 37: Local AI Gateway — Compatibility Hardening & Security

> **Date:** 2026-06-19
> **Sprint:** 37
> **Theme:** Harden OpenAI compatibility with test suite, Copilot fixtures, SSE validation, and operational security
> **Duration:** 2 weeks
> **Dependencies:** Sprint 36 (Smart Routing & Fallback)
> **Status:** ✅ Complete (2026-06-19, 36 new tests) — FINAL SPRINT
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P8 (§3.31, §3.32, §3.33) + P9 (§3.34, §3.35, §3.36)

---

## 1. Executive Summary

Sprint 37 hardens the gateway with a comprehensive compatibility test suite, real Copilot payload fixtures, SSE validation, and operational security (localhost binding, encrypted storage, audit mode). This is the final sprint of the Local AI Gateway roadmap.

**Goal:** Gateway is production-ready, fully tested, and secure.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | OpenAI compatibility test suite | All test cases pass |
| G2 | Copilot-specific fixtures | Real Copilot payloads tested |
| G3 | SSE compatibility validated | Streaming format strictly compliant |
| G4 | Localhost binding & auth | Gateway binds to 127.0.0.1 only |
| G5 | Encrypted local storage | Sensitive data encrypted at rest |
| G6 | Audit mode | Diagnostic mode for debugging |

---

## 3. Technical Specification

### GW-3701: OpenAI Compatibility Test Suite

**Priority:** P8 — LOW
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/tests/openai_compat.rs` — NEW

**Solution:** Create tests for:
```txt
non-streaming chat, streaming chat, tool calls, parallel tool calls,
tool result messages, json_schema response_format, empty content,
long messages, provider error normalization, invalid provider response,
rate limit response, timeout
```

**Acceptance:**
- [ ] All 12 test cases implemented
- [ ] Tests pass with mock provider
- [ ] Error normalization tested
- [ ] Edge cases (empty content, long messages) handled
- [ ] CI integration (tests run on every PR)

---

### GW-3702: Copilot-Specific Compatibility Tests

**Priority:** P8 — LOW
**Story Points:** 5
**Owner:** Full-stack

**Files:**
- `crates/brainiak-gateway/tests/fixtures/copilot/` — NEW directory
  - `simple-chat.json`
  - `code-edit.json`
  - `tool-call.json`
  - `streaming.json`
  - `large-context.json`

**Solution:** Capture real Copilot payloads and use as fixtures. Test:
```txt
Brainiak accepts fixture.
Brainiak normalizes.
Provider mock responds.
Brainiak returns schema accepted by Copilot.
```

**Acceptance:**
- [ ] 5 Copilot fixture files created
- [ ] Each fixture tested end-to-end
- [ ] Brainiak accepts and normalizes all fixtures
- [ ] Response schema validated against OpenAI spec
- [ ] No fixture causes an error

---

### GW-3703: SSE Compatibility Validation

**Priority:** P8 — LOW
**Story Points:** 3
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/openai/streaming.rs` — enhance
- `crates/brainiak-gateway/tests/sse_compat.rs` — NEW

**Solution:** Guarantee:
```txt
data: {...}
data: [DONE]
```

No custom events in the Copilot stream. Custom events only on internal channel:
```txt
/dashboard/events
```

**Acceptance:**
- [ ] SSE format strictly `data: {...}\ndata: [DONE]`
- [ ] No custom events in Copilot stream
- [ ] Custom events available on `/dashboard/events`
- [ ] Unit tests for SSE format validation

---

### GW-3704: Localhost Binding & Auth

**Priority:** P9 — LOW
**Story Points:** 3
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/lib.rs` — update server binding

**Solution:** 
- Gateway listens on `127.0.0.1` by default (NOT `0.0.0.0`)
- Optional local token: `BRAINIAK_GATEWAY_TOKEN`
- If token set, all requests must include `Authorization: Bearer <token>`

**Acceptance:**
- [ ] Gateway binds to 127.0.0.1 by default
- [ ] 0.0.0.0 binding requires explicit configuration
- [ ] Optional token auth implemented
- [ ] Requests without valid token rejected (when token configured)
- [ ] Unit tests for binding and auth

---

### GW-3705: Encrypted Local Storage

**Priority:** P9 — LOW
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/encryption.rs` — NEW

**Solution:** For sensitive data:
- SQLite + encryption for stored data
- OS keychain when possible (for API keys)
- Memory-only for secret mappings (from Sprint 31)

Never save (unless user explicitly enables):
```txt
private keys (complete), API keys (raw), .env (raw)
```

**Acceptance:**
- [ ] SQLite encryption implemented
- [ ] OS keychain integration for API keys (when available)
- [ ] Secret mappings remain memory-only
- [ ] Private keys and raw API keys never persisted by default
- [ ] User can explicitly enable storage for sensitive items
- [ ] Unit tests for encryption/decryption

---

### GW-3706: Audit Mode

**Priority:** P9 — LOW
**Story Points:** 3
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/audit_mode.rs` — NEW

**Solution:** Diagnostic mode:
```yaml
audit:
  save_raw_provider_response: true
  save_sanitized_response: true
  save_prompt_after_redaction: true
  save_prompt_before_redaction: false
```

By default, never save prompt with secrets.

**Acceptance:**
- [ ] Audit mode configurable
- [ ] Raw provider response saved when enabled
- [ ] Sanitized response saved when enabled
- [ ] Post-redaction prompt saved when enabled
- [ ] Pre-redaction prompt NEVER saved by default
- [ ] Audit mode data stored separately from production data
- [ ] Unit tests for audit mode

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/tests/openai_compat.rs` | NEW — compatibility test suite |
| `crates/brainiak-gateway/tests/fixtures/copilot/` | NEW — Copilot payload fixtures |
| `crates/brainiak-gateway/tests/sse_compat.rs` | NEW — SSE validation tests |
| `crates/brainiak-gateway/src/security/encryption.rs` | NEW — encrypted storage |
| `crates/brainiak-gateway/src/security/audit_mode.rs` | NEW — audit mode |
| `crates/brainiak-gateway/src/lib.rs` | Update server binding (localhost) |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3701: OpenAI compatibility test suite | 8 | Backend |
| GW-3702: Copilot-specific fixtures | 5 | Full-stack |
| GW-3703: SSE compatibility validation | 3 | Backend |
| GW-3704: Localhost binding & auth | 3 | Backend |
| GW-3705: Encrypted local storage | 5 | Backend |
| GW-3706: Audit mode | 3 | Backend |
| **Total** | **27** | — |

## 6. Expected Outcome

```txt
Gateway is production-ready.
All OpenAI compatibility tests pass.
Copilot fixtures work end-to-end.
Security is hardened (localhost, encryption, audit mode).
```

## 7. Roadmap Complete

This sprint completes the Local AI Gateway roadmap (Sprints 29-37). The Brainiak system is now:

```txt
Brainiak = Local AI Gateway
        + Context Compiler
        + Secret Firewall
        + Provider Adapter Layer
        + Tool Runtime
        + Conversation Graph
        + Observability Engine
        + Policy Controller
        + Smart Routing
        + Compatibility Hardening
```
