# Sprint 35: Local AI Gateway — Observability & Dashboard

> **Date:** 2026-06-19
> **Sprint:** 35
> **Theme:** Create telemetry, metrics, model benchmark, and local dashboard for the gateway
> **Duration:** 2 weeks
> **Dependencies:** Sprint 34 (Tool Runtime)
> **Status:** ✅ Complete (2026-06-19, 24 new tests)
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P6 (§3.25, §3.26, §3.27, §3.28)

---

## 1. Executive Summary

Sprint 35 creates the **observability layer** — local telemetry that measures cost, speed, security, and quality of every gateway request. This includes a model benchmark system and a local dashboard for monitoring.

**Goal:** Brainiak measures cost, speed, security, and quality.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Local telemetry persistence | All request metrics stored |
| G2 | Provider metrics normalizer | Usage normalized across providers |
| G3 | Model benchmark | Rankings by real usage (latency, cost, stability) |
| G4 | Local dashboard endpoints | Metrics accessible via internal API |

---

## 3. Technical Specification

### GW-3501: Local Telemetry

**Priority:** P6 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/telemetry/metrics.rs` — NEW
- `crates/brainiak-gateway/src/telemetry/storage.rs` — NEW
- `crates/brainiak-storage/src/lib.rs` — add telemetry table

**Solution:** Store per-request:
```txt
request_id, conversation_id, workspace_id, provider, model_requested,
model_served, status_code, ttft_ms, total_latency_ms, input_tokens,
output_tokens, reasoning_tokens, cache_read_tokens, cache_write_tokens,
tokens_per_second, retry_count, rate_limit_count, error_type,
websearch_provider, websearch_used, context_tokens_injected,
skills_injected, tools_injected, secrets_redacted
```

**Acceptance:**
- [ ] Telemetry table created in SQLite
- [ ] All listed metrics captured per request
- [ ] TTFT (time to first token) measured
- [ ] Tokens/s calculated
- [ ] Retry and rate limit counts tracked
- [ ] Unit tests for telemetry capture

---

### GW-3502: Provider Metrics Normalizer

**Priority:** P6 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/telemetry/normalization.rs` — NEW

**Solution:** Each provider has different usage formats. Normalize:
```rust
CanonicalUsage {
    prompt_tokens,
    completion_tokens,
    total_tokens,
    reasoning_tokens,
    cached_input_tokens,
    cache_creation_tokens,
    provider_raw_usage,
}
```

Store raw internally, return only `usage` compatible to Copilot.

**Acceptance:**
- [ ] Usage normalized across all providers
- [ ] Raw usage stored internally
- [ ] Copilot receives only standard `usage` fields
- [ ] Reasoning tokens tracked separately
- [ ] Cache tokens tracked (read vs creation)
- [ ] Unit tests for each provider's usage format

---

### GW-3503: Model Benchmark

**Priority:** P6 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/telemetry/benchmark.rs` — NEW

**Solution:** Create rankings by real usage:
```txt
best_for_debugging, best_for_large_context, best_for_low_latency,
best_for_low_cost, best_for_tool_calls, best_for_web_search,
most_stable, highest_error_rate
```

Statistics:
```txt
p50 latency, p95 latency, average tokens/s, error rate,
rate limit rate, cost per 1k requests, average injected context
```

**Acceptance:**
- [ ] Benchmark rankings generated from telemetry data
- [ ] p50/p95 latency calculated
- [ ] Error rate and rate limit rate tracked
- [ ] Cost per 1k requests estimated
- [ ] Rankings queryable by category
- [ ] Unit tests for benchmark calculations

---

### GW-3504: Local Dashboard Endpoints

**Priority:** P6 — MEDIUM
**Story Points:** 5
**Owner:** Full-stack

**Files:**
- `crates/brainiak-gateway/src/routes/metrics.rs` — NEW
- `apps/dashboard/src/pages/GatewayDashboardPage.tsx` — NEW

**Solution:** Internal endpoints (not exposed externally):
```txt
GET /dashboard
GET /metrics/models
GET /metrics/providers
GET /metrics/redactions
GET /metrics/conversations
GET /metrics/context
GET /metrics/errors
```

Dashboard page shows:
- Request volume over time
- Latency charts (p50, p95)
- Token usage by provider/model
- Error rate
- Redaction count
- Model benchmark rankings

**Acceptance:**
- [ ] Internal metrics endpoints created
- [ ] Dashboard page shows request volume and latency
- [ ] Token usage visible by provider/model
- [ ] Error rate visible
- [ ] Redaction count visible
- [ ] Model benchmark rankings displayed
- [ ] Endpoints not exposed externally (localhost only)

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/telemetry/mod.rs` | NEW — telemetry module |
| `crates/brainiak-gateway/src/telemetry/metrics.rs` | NEW — metrics capture |
| `crates/brainiak-gateway/src/telemetry/storage.rs` | NEW — telemetry storage |
| `crates/brainiak-gateway/src/telemetry/normalization.rs` | NEW — usage normalization |
| `crates/brainiak-gateway/src/telemetry/benchmark.rs` | NEW — model benchmark |
| `crates/brainiak-gateway/src/routes/metrics.rs` | NEW — metrics endpoints |
| `apps/dashboard/src/pages/GatewayDashboardPage.tsx` | NEW — dashboard page |
| `crates/brainiak-storage/src/lib.rs` | Add telemetry table |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3501: Local telemetry | 5 | Backend |
| GW-3502: Provider metrics normalizer | 5 | Backend |
| GW-3503: Model benchmark | 5 | Backend |
| GW-3504: Local dashboard endpoints | 5 | Full-stack |
| **Total** | **20** | — |

## 6. Expected Outcome

```txt
Brainiak measures cost, speed, security, and quality.
Dashboard shows real-time metrics and model rankings.
```
