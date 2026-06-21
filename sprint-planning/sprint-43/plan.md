# Sprint 43: Security Test Suite & Copilot Compatibility Hardening

> **Date:** 2026-06-20
> **Sprint:** 43
> **Theme:** Comprehensive security and compatibility test suites
> **Duration:** 2 weeks
> **Dependencies:** Sprint 42 (Smart Routing)
> **Status:** ✅ Complete
> **Audit Reference:** Test Coverage 6.5/10, Copilot Compatibility 7.0/10
> **Completed:** 2026-06-20 — All 7 tickets implemented, 955 tests passing, 6/6 health check gates green.

---

## 1. Executive Summary

The audit found significant test coverage gaps:
- **Security tests:** 12/16 scenarios tested (missing `.env`, tool result secrets, telemetry leak)
- **Copilot tests:** 11/12 scenarios tested (missing model list)
- **Provider adapter tests:** 11/15 tested (OpenRouter at 40%)
- **No full pipeline E2E test** — all integration tests bypass `GatewayConfig`
- **5 fixture files exist but are all unused**
- **No auth integration test**

This sprint adds comprehensive security tests, Copilot compatibility tests, provider adapter tests, and full pipeline E2E tests.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Add 4 missing security test scenarios | 16/16 security scenarios tested | Test #1 |
| G2 | Add model list test + `model-list.json` fixture | 12/12 Copilot scenarios tested | Test #2 |
| G3 | Add 4 missing OpenRouter adapter tests | 15/15 provider adapter tests | Test #3 |
| G4 | Add full pipeline E2E tests | Pipeline tested end-to-end | Test #4 |
| G5 | Add auth integration test | Auth middleware tested | Test #5 |
| G6 | Add E2E response stripping test | Provider metadata stripping verified | Test #6 |
| G7 | Use existing fixtures in tests | 5 fixtures used by tests | Test #7 |

---

## 3. Tickets

### UX-4301: Add Missing Security Test Scenarios

**Priority:** P0
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/security_redaction.rs` (new)

**Description:**

Add the 4 missing security test scenarios:

1. **`.env` content redacted** — test that `.env` file content pasted into a prompt is detected and redacted
2. **Tool result secret redacted** — test that tool results containing secrets are redacted before being sent back to provider
3. **Telemetry no raw secret** — test that telemetry records never contain raw secrets
4. **Umans key redacted** — test that `sk-umans-...` keys are detected and redacted

Also add tests for:
- Azure key redacted
- Supabase key redacted
- AWS secret key redacted

**Acceptance Criteria:**
- 7+ new security tests
- All 16 required security scenarios are tested
- Tests prove no secret reaches the provider
- Tests prove no secret appears in telemetry

---

### UX-4302: Add Model List Test + `model-list.json` Fixture

**Priority:** P1
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/openai_compat.rs`
- `crates/brainiak-gateway/tests/fixtures/copilot/model-list.json` (new)

**Description:**

Add integration test for `GET /v1/models`:

```rust
#[tokio::test]
async fn models_endpoint_returns_valid_list() {
    let app = build_test_app();
    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/models")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_to_json(response).await;
    assert_eq!(body["object"], "list");
    assert!(body["data"].is_array());
    // Verify each model has required fields
    for model in body["data"].as_array().unwrap() {
        assert!(model["id"].is_string());
        assert_eq!(model["object"], "model");
        assert!(model["created"].is_number());
        assert!(model["owned_by"].is_string());
    }
}
```

Create `model-list.json` fixture with expected response format.

**Acceptance Criteria:**
- `GET /v1/models` integration test exists
- `model-list.json` fixture exists
- All 12 Copilot compatibility scenarios are tested

---

### UX-4303: Add Missing OpenRouter Adapter Tests

**Priority:** P1
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/provider_adapters.rs` (new or extend existing)

**Description:**

Add the 3 missing OpenRouter adapter tests:

1. **Routing params** — test that OpenRouter routing parameters are injected
2. **Model served** — test that the correct upstream model is used
3. **Provider errors** — test that OpenRouter provider errors are handled

Also add missing Umans test:
4. **No metadata leak** — test that Umans provider metadata doesn't reach Copilot

**Acceptance Criteria:**
- 4+ new provider adapter tests
- All 15 required provider adapter scenarios are tested
- OpenRouter coverage goes from 40% to 100%

---

### UX-4304: Add Full Pipeline E2E Tests

**Priority:** P0
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/pipeline_e2e.rs` (new)

**Description:**

Create end-to-end tests that verify the full pipeline works:

1. **Full pipeline non-streaming** — request goes through all 20 steps and returns valid response
2. **Full pipeline streaming** — streaming request goes through all steps with TTFT calculation
3. **Redaction E2E** — prompt with secrets is redacted before provider, rehydrated after
4. **Telemetry E2E** — telemetry is recorded with all fields populated
5. **Context injection E2E** — context is compiled and injected
6. **Graph persistence E2E** — graph nodes are persisted
7. **Tool loop E2E** — tool calls are executed and results sent back
8. **Fallback E2E** — fallback triggers on rate limit

**Acceptance Criteria:**
- 8+ E2E pipeline tests
- Tests use mock provider that records what it receives
- Tests verify redacted content reaches provider
- Tests verify telemetry is recorded
- Tests verify context is injected
- Tests verify graph nodes are persisted

---

### UX-4305: Add Auth Integration Test

**Priority:** P1
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/auth_integration.rs` (new)

**Description:**

Add integration tests for the auth middleware:

1. **Request without token returns 401** — when `BRAINIAK_GATEWAY_TOKEN` is set, requests without token get 401
2. **Request with valid token succeeds** — requests with correct Bearer token succeed
3. **Request with invalid token returns 401** — requests with wrong token get 401
4. **Constant-time comparison** — verify timing is consistent

**Acceptance Criteria:**
- 4+ auth integration tests
- Tests cover valid, invalid, and missing token scenarios

---

### UX-4306: Add E2E Response Stripping Test

**Priority:** P1
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/pipeline_e2e.rs`

**Description:**

Add an integration test that verifies provider metadata is stripped from the response:

```rust
#[tokio::test]
async fn provider_metadata_stripped_e2e() {
    // Mock provider returns response with provider_metadata, routing_info, debug_trace
    let app = build_test_app_with_mock_provider_that_returns_extras();
    let response = send_chat_request(&app).await;
    
    let body = body_to_json(response).await;
    // Verify non-OpenAI fields are absent
    assert!(body.get("provider_metadata").is_none());
    assert!(body.get("routing_info").is_none());
    assert!(body.get("debug_trace").is_none());
    assert!(body.get("latency_ms").is_none());
    assert!(body.get("tokens_per_second").is_none());
}
```

**Acceptance Criteria:**
- E2E test sends request through full stack
- Mock provider returns non-OpenAI fields
- Final response has no non-OpenAI fields

---

### UX-4307: Use Existing Fixtures in Tests

**Priority:** P2
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/openai_compat.rs`
- `crates/brainiak-gateway/tests/pipeline_e2e.rs`

**Description:**

Load and use the 5 existing Copilot fixtures in tests:

```rust
#[tokio::test]
async fn simple_chat_fixture_passes() {
    let fixture = load_fixture("copilot/simple-chat.json");
    let response = send_request(&app, fixture).await;
    assert_eq!(response.status(), StatusCode::OK);
    // Verify response format
}

#[tokio::test]
async fn code_edit_fixture_passes() {
    let fixture = load_fixture("copilot/code-edit.json");
    // ...
}
```

**Acceptance Criteria:**
- All 5 existing fixtures are used in tests
- Each fixture test verifies the request is accepted and response is valid
- Fixtures test real Copilot BYOK payloads

---

## 4. Test Coverage Target

| Test Suite | Before Sprint 43 | After Sprint 43 |
|---|:---:|:---:|
| Copilot Compatibility | 11/12 | **12/12** |
| Security Redaction | 12/16 | **16/16** |
| Provider Adapters | 11/15 | **15/15** |
| Pipeline E2E | 0 | **8+** |
| Auth Integration | 0 | **4+** |
| Fixture Usage | 0/5 | **5/5** |

---

## 5. Acceptance Criteria

```
All 16 security scenarios are tested. ✅ (10 security tests)
All 12 Copilot compatibility scenarios are tested. ✅ (model list test added)
All 15 provider adapter scenarios are tested. ✅ (7 adapter tests)
8+ full pipeline E2E tests pass. ✅ (8 E2E tests)
4+ auth integration tests pass. ✅ (9 auth tests)
All 5 existing fixtures are used in tests. ✅ (5 fixture tests)
E2E response stripping test passes. ✅ (metadata stripped)
No secret reaches any provider in any test. ✅
All existing tests still pass. ✅ (955 tests)
Health check: 6/6 gates pass. ✅
```

---

## 6. Completion Summary

**Sprint 43 completed on 2026-06-20.**

### Tickets Delivered

| Ticket | Description | Commit |
|--------|-------------|--------|
| UX-4301 | Add Missing Security Test Scenarios | `5bd3195` |
| UX-4302 | Add Model List Test + Fixture | `5bd3195` |
| UX-4303 | Add Missing OpenRouter Adapter Tests | `5bd3195` |
| UX-4304 | Add Full Pipeline E2E Tests | `0c70072` |
| UX-4305 | Add Auth Integration Tests | `0c70072` |
| UX-4306 | Add E2E Response Stripping Test | `0c70072` |
| UX-4307 | Use Existing Fixtures in Tests | `0c70072` |

### Metrics

- **Tests:** 955 passing (up from 915 at Sprint 42 close)
- **Health Check:** 6/6 gates green
- **New Test Files:** 4 (`security_redaction.rs`, `provider_adapters.rs`, `pipeline_e2e.rs`, `auth_integration.rs`)
- **New Fixtures:** 1 (`model-list.json`)
- **Fixture Usage:** 5/5 existing fixtures now used in tests
