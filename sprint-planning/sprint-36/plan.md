# Sprint 36: Local AI Gateway — Smart Routing & Fallback

> **Date:** 2026-06-19
> **Sprint:** 36
> **Theme:** Create intelligent provider router with fallback policies and health checks
> **Duration:** 2 weeks
> **Dependencies:** Sprint 35 (Observability & Dashboard)
> **Status:** ✅ Complete (2026-06-19, 24 new tests)
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P7 (§3.29, §3.30)

---

## 1. Executive Summary

Sprint 36 creates the **smart routing layer** — Brainiak automatically selects the best provider/model for each request based on task type, required capabilities, latency targets, cost targets, and provider health. Fallback policies handle rate limits, errors, and timeouts.

**Goal:** Brainiak chooses the best provider/model for each case automatically.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Provider router | Best provider selected per request |
| G2 | Fallback policies | Automatic failover on rate limit/error/timeout |
| G3 | Provider health checks | Health status tracked and used in routing |

---

## 3. Technical Specification

### GW-3601: Provider Router

**Priority:** P7 — LOW
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/routing/router.rs` — NEW

**Solution:** Select provider/model based on:
```txt
task_type, required_capabilities, latency target, cost target,
privacy level, context size, tool support, websearch required,
provider health, rate limits
```

Examples:
```txt
simple question -> fast cheap model
debug complex -> strong coding model
web research -> model/provider with websearch
secret-heavy request -> local-only or redacted remote
large context -> model with long context
```

**Acceptance:**
- [ ] Router selects provider based on task type and capabilities
- [ ] Latency and cost targets considered
- [ ] Privacy level respected (secret-heavy → local-only)
- [ ] Provider health factored into routing
- [ ] Routing decision logged in telemetry
- [ ] Unit tests for routing logic

---

### GW-3602: Fallback Policies

**Priority:** P7 — LOW
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/routing/fallback.rs` — NEW

**Solution:** Configurable fallback:
```yaml
fallbacks:
  umans-kimi-debug:
    on_rate_limit: openrouter/kimi
    on_5xx: openrouter/deepseek
    on_timeout: fast-local-summary
```

All provider switches saved in telemetry.

**Acceptance:**
- [ ] Fallback policies configurable per model
- [ ] Rate limit triggers fallback
- [ ] 5xx errors trigger fallback
- [ ] Timeouts trigger fallback
- [ ] All fallback events logged in telemetry
- [ ] Unit tests for fallback logic

---

### GW-3603: Provider Health Checks

**Priority:** P7 — LOW
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/routing/health.rs` — NEW

**Solution:** Track provider health:
- Periodic health check pings
- Error rate tracking (from telemetry)
- Rate limit tracking
- Average latency tracking
- Availability percentage

Health status: `healthy`, `degraded`, `unhealthy`

**Acceptance:**
- [ ] Health checks run periodically
- [ ] Error rate and rate limit count tracked
- [ ] Average latency tracked
- [ ] Health status used by router
- [ ] Unhealthy providers avoided in routing
- [ ] Unit tests for health tracking

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/routing/mod.rs` | NEW — routing module |
| `crates/brainiak-gateway/src/routing/router.rs` | NEW — provider router |
| `crates/brainiak-gateway/src/routing/fallback.rs` | NEW — fallback policies |
| `crates/brainiak-gateway/src/routing/health.rs` | NEW — health checks |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3601: Provider router | 8 | Backend |
| GW-3602: Fallback policies | 5 | Backend |
| GW-3603: Provider health checks | 5 | Backend |
| **Total** | **18** | — |

## 6. Expected Outcome

```txt
Brainiak chooses the best provider/model for each case.
Fallbacks work automatically.
Provider health is tracked and used in routing.
```
