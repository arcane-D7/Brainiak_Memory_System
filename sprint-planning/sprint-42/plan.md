# Sprint 42: Smart Routing, Fallback & Error Normalization

> **Date:** 2026-06-20
> **Sprint:** 42
> **Theme:** Wire smart routing, fallback, health checking, and fix error status codes
> **Duration:** 2 weeks
> **Dependencies:** Sprint 41 (Tool Runtime)
> **Status:** ✅ Complete
> **Audit Reference:** Provider Adapters 5.5/10, Copilot Compatibility 7.0/10
> **Completed:** 2026-06-20 — All 7 tickets implemented, 915 tests passing, 6/6 health check gates green.

---

## 1. Executive Summary

The audit found that all routing modules (`ProviderRouter`, `FallbackManager`, `HealthChecker`) are well-designed but never called from the chat handler. Additionally, rate limits return 500 instead of 429 and timeouts return 500 instead of 408, breaking Copilot's retry logic.

This sprint wires smart routing, fallback, and health checking into the pipeline, and fixes error status code propagation.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Wire `ProviderRouter` into pipeline | Provider selected based on task type, privacy, health | Provider #1 |
| G2 | Wire `FallbackManager` into pipeline | Fallback triggers on rate limit, 5xx, timeout | Provider #2 |
| G3 | Wire `HealthChecker` into pipeline | Provider health tracked and used in routing | Provider #3 |
| G4 | Fix rate limit status code (429) | Copilot receives 429 for rate limits | Copilot #1 |
| G5 | Fix timeout status code (408) | Copilot receives 408 for timeouts | Copilot #2 |
| G6 | Add missing telemetry fields | `streaming`, `secrets_detected`, `placeholders_rehydrated`, `policy_decision` | Telemetry #1 |
| G7 | Wire `TelemetryStore` to SQLite | Telemetry persists across restart | Storage #2 |
| G8 | Add missing dashboard endpoints | `/request-log`, `/tool-events`, `/routing-decisions` | Telemetry #2 |

---

## 3. Tickets

### UX-4201: Wire `ProviderRouter` into Pipeline

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/routing/router.rs`

**Description:**

Replace direct provider selection with smart routing:

```rust
// Step 5: Resolve provider via smart routing
let routing_request = RoutingRequest {
    task_type: &task_type,
    privacy_level: self.classify_privacy(&canonical),
    required_context: context.total_token_estimate,
    requires_web: self.needs_web_search(&canonical),
    requires_tools: !canonical.tools.is_empty(),
    requires_json_schema: canonical.response_format.is_some(),
    latency_target: None,
    cost_target: None,
};
let routing_decision = self.provider_router.route(&routing_request)?;
let provider_id = routing_decision.selected_provider;
let adapter = self.select_adapter(&provider_id);
```

**Acceptance Criteria:**
- Provider is selected based on task type, privacy, health, and capabilities
- Secret-heavy requests route to local provider
- Web search requests route to providers that support web search
- Routing decision is logged

---

### UX-4202: Wire `FallbackManager` into Pipeline

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/routing/fallback.rs`

**Description:**

Wrap provider calls with fallback logic:

```rust
// Step 14: Call upstream provider with fallback
let result = self.call_with_fallback(&adapter, &provider_request, &routing_decision).await;

async fn call_with_fallback(&self, adapter, request, decision) -> Result<Response> {
    match adapter.chat(request).await {
        Ok(response) => Ok(response),
        Err(Error::RateLimit) => {
            let fallback = self.fallback_manager.trigger_rate_limit(&decision.selected_provider)?;
            self.call_with_fallback(&fallback_adapter, request, &fallback_decision).await
        }
        Err(Error::Server5xx) => { /* fallback on 5xx */ }
        Err(Error::Timeout) => { /* fallback on timeout */ }
        Err(e) => Err(e),
    }
}
```

**Acceptance Criteria:**
- Fallback triggers on rate limit (429)
- Fallback triggers on 5xx errors
- Fallback triggers on timeout
- Fallback events are recorded and logged
- `retry_count` telemetry field is populated

---

### UX-4203: Wire `HealthChecker` into Pipeline

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/routing/health.rs`

**Description:**

Track provider health and feed it into routing:

```rust
// After every provider call:
self.health_checker.record_result(&provider_id, &result);
// In routing:
let healthy_providers = self.health_checker.list_healthy();
// Only route to healthy providers
```

**Acceptance Criteria:**
- Provider health is tracked (error rate, latency, consecutive errors)
- Unhealthy providers are excluded from routing
- Degraded providers get lower priority
- `rate_limit_count` telemetry field is populated

---

### UX-4204: Fix Rate Limit Status Code (429)

**Priority:** P0
**Type:** Bug Fix
**Files:**
- `crates/brainiak-gateway/src/providers/pass_through.rs`
- `crates/brainiak-gateway/src/lib.rs` (extend `GatewayError`)

**Description:**

Make `PassThroughProvider` and provider adapters propagate upstream HTTP status codes:

```rust
pub enum GatewayError {
    BadRequest(String),
    Unauthorized(String),
    RateLimit(String),
    Timeout(String),
    ProviderError(String),
    Internal(String),
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let (status, error_type, message) = match self {
            GatewayError::RateLimit(msg) => (StatusCode::TOO_MANY_REQUESTS, "rate_limit_error", msg),
            GatewayError::Timeout(msg) => (StatusCode::REQUEST_TIMEOUT, "timeout_error", msg),
            GatewayError::BadRequest(msg) => (StatusCode::BAD_REQUEST, "invalid_request_error", msg),
            GatewayError::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, "auth_error", msg),
            GatewayError::ProviderError(msg) => (StatusCode::BAD_GATEWAY, "provider_error", msg),
            GatewayError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, "gateway_error", msg),
        };
        (status, Json(json!({"error": {"message": message, "type": error_type}}))).into_response()
    }
}
```

**Acceptance Criteria:**
- Rate limits return 429 with `"type": "rate_limit_error"`
- Timeouts return 408 with `"type": "timeout_error"`
- Copilot can properly retry on 429 and 408

---

### UX-4205: Add Missing Telemetry Fields

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/telemetry/metrics.rs`

**Description:**

Add the 4 missing fields to `RequestMetrics`:

```rust
pub struct RequestMetrics {
    // ... existing 26 fields ...
    pub streaming: bool,                    // NEW
    pub secrets_detected: u32,              // NEW
    pub placeholders_rehydrated: u32,       // NEW
    pub policy_decision: String,            // NEW
}
```

Also rename `cache_read_tokens` to `cached_input_tokens` for consistency with `CanonicalUsage`.

**Acceptance Criteria:**
- All 4 missing fields are added
- Fields are populated from the pipeline
- `streaming` is set based on request type
- `secrets_detected` comes from scanner
- `placeholders_rehydrated` comes from rehydrator
- `policy_decision` comes from PolicyEngine

---

### UX-4206: Wire `TelemetryStore` to SQLite

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/telemetry/storage.rs`
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

Instantiate `TelemetryStore` at startup and call `append_telemetry()` on every request:

```rust
// At startup:
let storage = Storage::open(&storage_path)?;
let telemetry_store = TelemetryStore::new(storage.clone());
state.telemetry_store = Some(Arc::new(telemetry_store));

// In pipeline after recording metrics:
if let Some(store) = &self.telemetry_store {
    store.append_telemetry(&metrics)?;
}
```

**Acceptance Criteria:**
- `TelemetryStore` is instantiated at startup
- `append_telemetry()` is called on every request
- Telemetry persists across restart
- Dashboard endpoints return real data

---

### UX-4207: Add Missing Dashboard Endpoints

**Priority:** P2
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/routes/metrics.rs`
- `crates/brainiak-gateway/src/lib.rs`

**Description:**

Add the 3 missing dashboard endpoints:

- `GET /request-log` — paginated, filterable raw request log
- `GET /tool-events` — tool call history with success/failure counts
- `GET /routing-decisions` — which provider/model was chosen and why

**Acceptance Criteria:**
- 3 new endpoints are functional
- `/request-log` supports pagination and filtering
- `/tool-events` shows tool call history
- `/routing-decisions` shows routing reasoning

---

## 4. Pipeline Step Mapping

| Step | Sprint 42 Status |
|------|:---:|
| (All 20 steps wired by end of Sprint 42) | ✅ |

**Sprint 42 completes the final step (smart routing was already partially wired in Sprint 38). All 20 steps are now wired.**

---

## 5. Acceptance Criteria

```
ProviderRouter selects providers based on task type, privacy, and health. ✅
FallbackManager triggers on rate limits, 5xx, and timeouts. ✅
HealthChecker tracks provider health and feeds into routing. ✅
Rate limits return 429 with "rate_limit_error" type. ✅
Timeouts return 408 with "timeout_error" type. ✅
All 4 missing telemetry fields are added and populated. ✅
TelemetryStore persists to SQLite. ✅
3 missing dashboard endpoints are functional. ✅
All 20 pipeline steps are wired. ✅
All existing tests still pass. ✅ (915 tests)
Health check: 6/6 gates pass. ✅
```

---

## 6. Completion Summary

**Sprint 42 completed on 2026-06-20.**

### Tickets Delivered

| Ticket | Description | Commit |
|--------|-------------|--------|
| UX-4204 | Fix Rate Limit Status Code (429) | `e001c34` |
| UX-4205 | Add Missing Telemetry Fields | `e001c34` |
| UX-4201 | Wire ProviderRouter into Pipeline | `72d71c9` |
| UX-4202 | Wire FallbackManager into Pipeline | `72d71c9` |
| UX-4203 | Wire HealthChecker into Pipeline | `72d71c9` |
| UX-4206 | Wire TelemetryStore to SQLite | `dde6bd5` |
| UX-4207 | Add Missing Dashboard Endpoints | `be9d912` |

### Metrics

- **Tests:** 915 passing (up from 893 at Sprint 41 close)
- **Health Check:** 6/6 gates green
- **Pipeline Steps:** All 20 steps wired
- **New Endpoints:** 3 (`/request-log`, `/tool-events`, `/routing-decisions`)
