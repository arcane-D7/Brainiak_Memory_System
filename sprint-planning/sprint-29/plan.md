# Sprint 29: Local AI Gateway — Minimum Compatible Gateway

> **Date:** 2026-06-19
> **Sprint:** 29
> **Theme:** Create OpenAI-compatible local gateway — the foundation of the Brainiak Local AI Gateway
> **Duration:** 2 weeks
> **Dependencies:** Sprint 28 (Critical Bug Fix — PII Override)
> **Status:** ✅ Complete
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P0 (§3.1, §3.2, §3.3)
> **Completed:** 2026-06-19 — 18 tests passing (14 unit + 4 integration), clippy clean, workspace compiles

---

## 1. Executive Summary

This sprint creates the **foundation** of the Brainiak Local AI Gateway: a new `brainiak-gateway` crate that exposes OpenAI-compatible endpoints, allowing GitHub Copilot BYOK to use Brainiak as a proxy. The gateway accepts OpenAI-format requests, forwards them to a configured provider, and returns strictly OpenAI-compatible responses.

**Goal:** Copilot can talk to Brainiak as a BYOK endpoint and receive valid responses in both streaming and non-streaming modes.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | OpenAI-compatible endpoints (`/v1/models`, `/v1/chat/completions`, `/health`) | Copilot connects without error |
| G2 | Canonical internal types (request/response/telemetry) | Clean separation between Copilot format and provider format |
| G3 | Response sanitizer strips provider extras | Copilot receives only OpenAI-compatible fields |
| G4 | SSE streaming support | Streaming chat works end-to-end |
| G5 | Pass-through to provider (no enrichment yet) | Simple chat works through the gateway |

---

## 3. Technical Specification

### GW-2901: Create `brainiak-gateway` Crate

**Priority:** P0 — CRITICAL
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/Cargo.toml` — NEW
- `crates/brainiak-gateway/src/lib.rs` — NEW
- `Cargo.toml` (workspace) — add `brainiak-gateway` to members

**Solution:** Create a new crate with:
- Axum-based HTTP server
- Routes module structure:
```txt
crates/brainiak-gateway/src/
  lib.rs
  routes/
    mod.rs
    models.rs          — GET /v1/models
    chat_completions.rs — POST /v1/chat/completions
    health.rs          — GET /health
  openai/
    mod.rs
    request.rs         — OpenAI ChatCompletionRequest
    response.rs        — OpenAI ChatCompletionResponse
    streaming.rs       — SSE chunk format
    validation.rs      — validate incoming request
```

**Acceptance:**
- [ ] Crate compiles and is added to workspace
- [ ] `GET /health` returns 200 OK
- [ ] `GET /v1/models` returns a model list
- [ ] `POST /v1/chat/completions` accepts OpenAI-format JSON
- [ ] Unknown fields in request do not cause errors (graceful ignore)

---

### GW-2902: Canonical Internal Types

**Priority:** P0 — CRITICAL
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/canonical.rs` — NEW

**Solution:** Create canonical types that separate Copilot format from provider format:
```rust
BrainiakCanonicalRequest
BrainiakCanonicalMessage
BrainiakCanonicalTool
BrainiakCanonicalResponse
BrainiakProviderResult
BrainiakTelemetry
BrainiakPolicyEvent
```

Flow:
```txt
Copilot OpenAI Request
-> BrainiakCanonicalRequest
-> ProviderAdapterRequest
-> ProviderResponse
-> BrainiakCanonicalResponse
-> Copilot OpenAI Response
```

Internal data (latency, TTFT, tokens/s, provider metadata, routing info, redaction events) is stored internally but never sent to Copilot.

**Acceptance:**
- [ ] Canonical types defined for request, response, message, tool, telemetry
- [ ] Conversion functions: OpenAI → Canonical → Provider and back
- [ ] Telemetry fields captured but not exposed in response
- [ ] Unit tests for round-trip conversion

---

### GW-2903: Response Sanitizer

**Priority:** P0 — CRITICAL
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/sanitizer.rs` — NEW

**Solution:** Every provider response passes through the sanitizer:
1. Parse raw response
2. Extract telemetry (store internally)
3. Normalize usage fields
4. Strip provider-specific extras
5. Validate against OpenAI schema
6. Return to Copilot

Allowed fields to Copilot (non-streaming):
```json
{
  "id": "...",
  "object": "chat.completion",
  "created": 0,
  "model": "...",
  "choices": [],
  "usage": {}
}
```

For streaming, only send compatible chunks:
```txt
data: {"id":"...","object":"chat.completion.chunk","choices":[...]}
data: [DONE]
```

Never send in SSE: metrics, debug traces, provider_metadata, routing events, raw search results, out-of-schema warnings.

**Acceptance:**
- [ ] Provider can return extra metadata; Brainiak saves locally; Copilot receives only compatible schema
- [ ] Streaming chunks are strictly OpenAI-compatible
- [ ] No extra fields leak to Copilot
- [ ] Unit tests with provider responses containing extra fields

---

### GW-2904: Pass-Through Provider + Copilot BYOK Integration Test

**Priority:** P0 — CRITICAL
**Story Points:** 5
**Owner:** Full-stack

**Files:**
- `crates/brainiak-gateway/src/providers/mod.rs` — NEW (simple pass-through)
- `crates/brainiak-gateway/tests/copilot_byok_test.rs` — NEW

**Solution:** 
1. Create a simple pass-through provider that forwards requests to a configured upstream URL (OpenAI-compatible)
2. Wire the gateway: Copilot → Brainiak → Provider → Brainiak → Copilot
3. Test with Copilot BYOK configuration:
   - Set Brainiak gateway URL as BYOK endpoint
   - Send a simple chat request
   - Verify response is valid
   - Test streaming mode
   - Test non-streaming mode

**Acceptance:**
- [ ] Copilot connects to Brainiak as BYOK endpoint without error
- [ ] Non-streaming chat returns valid OpenAI response
- [ ] Streaming chat returns valid SSE chunks
- [ ] No extra fields break the chat
- [ ] Tool calls field accepted (pass-through, not executed yet)

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/Cargo.toml` | NEW — crate manifest |
| `crates/brainiak-gateway/src/lib.rs` | NEW — gateway server entry |
| `crates/brainiak-gateway/src/routes/models.rs` | NEW — /v1/models endpoint |
| `crates/brainiak-gateway/src/routes/chat_completions.rs` | NEW — /v1/chat/completions endpoint |
| `crates/brainiak-gateway/src/routes/health.rs` | NEW — /health endpoint |
| `crates/brainiak-gateway/src/openai/request.rs` | NEW — OpenAI request types |
| `crates/brainiak-gateway/src/openai/response.rs` | NEW — OpenAI response types |
| `crates/brainiak-gateway/src/openai/streaming.rs` | NEW — SSE streaming |
| `crates/brainiak-gateway/src/canonical.rs` | NEW — canonical internal types |
| `crates/brainiak-gateway/src/sanitizer.rs` | NEW — response sanitizer |
| `crates/brainiak-gateway/src/providers/mod.rs` | NEW — pass-through provider |
| `Cargo.toml` | Add brainiak-gateway to workspace members |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-2901: Create brainiak-gateway crate | 8 | Backend |
| GW-2902: Canonical internal types | 5 | Backend |
| GW-2903: Response sanitizer | 5 | Backend |
| GW-2904: Pass-through + Copilot BYOK test | 5 | Full-stack |
| **Total** | **23** | — |

## 6. Expected Outcome

```txt
Copilot talks to Brainiak.
Brainiak talks to provider.
Response comes back clean.
```
