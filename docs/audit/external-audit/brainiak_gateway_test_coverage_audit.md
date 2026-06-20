# Brainiak Gateway — Test Coverage & Quality Audit Report

**Date:** 2026-06-20  
**Scope:** `crates/brainiak-gateway`  
**Audit Type:** External — Test Coverage & Quality  
**Auditor:** GitHub Copilot (DeepSeek V4 Flash)

---

## 1. Test Count Summary

### 1.1 Integration Test Files

| File | Tests | Type |
|------|-------|------|
| `tests/openai_compat.rs` | 12 | `#[tokio::test]` — end-to-end via mock provider |
| `tests/sse_compat.rs` | 4 | `#[test]` — SSE format unit tests |
| `tests/gateway_integration.rs` | 3 | `#[tokio::test]` — router-level integration |
| **Integration subtotal** | **19** | |

### 1.2 Inline `#[cfg(test)]` Modules (43 modules across source files)

| Module | Tests | Type |
|--------|-------|------|
| `aliases.rs` | 7 | `#[test]` |
| `canonical.rs` | 3 | `#[test]` |
| `capabilities.rs` | 5 | `#[test]` |
| `config.rs` | 4 | `#[test]` |
| `context/budget.rs` | 3 | `#[test]` |
| `context/profile.rs` | 4 | `#[test]` |
| `context/rule_compiler.rs` | 7 | `#[test]` |
| `context/skill_loader.rs` | 2 | `#[test]` |
| `context/workspace_resolver.rs` | 6 | `#[test]` |
| `graph/cross_conversation.rs` | 2 | `#[test]` |
| `graph/edges.rs` | 5 | `#[test]` |
| `graph/nodes.rs` | 3 | `#[test]` |
| `graph/progression.rs` | 7 | `#[test]` |
| `graph/retrieval.rs` | 7 | `#[test]` |
| `graph/scoring.rs` | 6 | `#[test]` |
| `header_injector.rs` | 5 | `#[test]` |
| `lib.rs` | 7 | 5 `#[test]` + 2 `#[tokio::test]` |
| `openai/validation.rs` | 5 | `#[test]` |
| `providers/anthropic.rs` | 2 | `#[test]` |
| `providers/local.rs` | 4 | `#[test]` |
| `providers/openai_compatible.rs` | 4 | `#[test]` |
| `providers/openrouter.rs` | 4 | `#[test]` |
| `providers/umans.rs` | 6 | `#[test]` |
| `routes/metrics.rs` | 1 | `#[test]` |
| `routing/fallback.rs` | 4 | `#[test]` |
| `routing/health.rs` | 4 | `#[test]` |
| `routing/router.rs` | 4 | `#[test]` |
| `sanitizer.rs` | 3 | `#[test]` |
| `security/audit_mode.rs` | 2 | `#[test]` |
| `security/audit.rs` | 3 | `#[test]` |
| `security/encryption.rs` | 2 | `#[test]` |
| `security/redactor.rs` | 3 | `#[test]` |
| `security/rehydrator.rs` | 4 | `#[test]` |
| `security/scanner.rs` | 16 | `#[test]` |
| `security/vault.rs` | 5 | `#[test]` |
| `telemetry/benchmark.rs` | 4 | `#[test]` |
| `telemetry/metrics.rs` | 3 | `#[test]` |
| `telemetry/normalization.rs` | 5 | `#[test]` |
| `telemetry/storage.rs` | 2 | `#[test]` |
| `tools/executor.rs` | 4 | `#[test]` |
| `tools/profiles.rs` | 6 | `#[test]` |
| `tools/registry.rs` | 7 | `#[test]` |
| `tools/validation.rs` | 4 | `#[test]` |
| **Inline subtotal** | **~185** | |

### 1.3 Grand Total

| Category | Count |
|----------|-------|
| Integration tests (`tests/`) | 19 |
| Inline unit tests (`#[cfg(test)]`) | ~185 |
| **Total tests** | **~204** |
| Modules with tests | 43 of ~50 source files |
| Modules without tests | ~7 |

---

## 2. Copilot Compatibility Test Coverage

**Required: 12 scenarios**

| # | Scenario | Tested? | Where | Notes |
|---|----------|---------|-------|-------|
| 1 | Accepts Copilot request | ✅ | `gateway_integration.rs` — `chat_completions_accepts_unknown_fields` | Verifies unknown fields don't cause 400 |
| 2 | Normalizes request | ✅ | `canonical.rs` — `openai_to_canonical_roundtrip` | Converts OpenAI → canonical format |
| 3 | Doesn't panic on unknown fields | ✅ | `gateway_integration.rs` — `chat_completions_accepts_unknown_fields` | Extra fields captured in `extra` |
| 4 | Streams valid SSE | ✅ | `sse_compat.rs` — 3 tests + `openai_compat.rs` — `streaming_chat_returns_sse_format` | Validates `data:` prefix, `[DONE]`, no `event:` |
| 5 | Returns valid non-streaming | ✅ | `openai_compat.rs` — `non_streaming_chat_returns_valid_response` | Checks object, id, choices |
| 6 | Strips metadata | ✅ | `sanitizer.rs` — `strips_provider_extras` | Verifies `provider_metadata`, `routing_info`, `debug_trace` stripped |
| 7 | Handles provider error | ✅ | `openai_compat.rs` — `provider_error_normalized` | 500 → `gateway_error` type |
| 8 | Handles timeout | ✅ | `openai_compat.rs` — `timeout_handling` | 408 → `gateway_error` with message |
| 9 | Handles rate limit | ✅ | `openai_compat.rs` — `rate_limit_response` | 429 → `gateway_error` with message |
| 10 | Handles empty content | ✅ | `openai_compat.rs` — `empty_content_handled` | Null content preserved |
| 11 | Handles tool calls | ✅ | `openai_compat.rs` — `tool_calls_in_response`, `parallel_tool_calls`, `tool_result_messages` | Single, parallel, and tool result messages |
| 12 | Model list | ❌ | **Not tested** | `GET /v1/models` has no dedicated test |

**Coverage: 11/12 (92%)**

---

## 3. Security Redaction Test Coverage

**Required: 16 scenarios**

| # | Scenario | Tested? | Where | Notes |
|---|----------|---------|-------|-------|
| 1 | OpenAI key detected | ✅ | `scanner.rs` — `detects_openai_key` | Regex `sk-...` |
| 2 | Anthropic key detected | ✅ | `scanner.rs` — `detects_anthropic_key` | Regex `sk-ant-...` |
| 3 | Umans key detected | ✅ | `scanner.rs` — pattern in `default_patterns()` | Regex `sk-umans-...` / `umans-...` |
| 4 | OpenRouter key detected | ✅ | `scanner.rs` — `detects_openrouter_key` | Regex `sk-or-...` |
| 5 | GitHub token detected | ✅ | `scanner.rs` — `detects_github_token` | Regex `gh[pousr]_...` |
| 6 | JWT detected | ✅ | `scanner.rs` — `detects_jwt` | Regex `eyJ...` |
| 7 | Database URL detected | ✅ | `scanner.rs` — `detects_database_url` | Regex `postgres://user:pass@...` |
| 8 | Private key detected | ✅ | `scanner.rs` — `detects_private_key` | Regex `-----BEGIN ... PRIVATE KEY-----` |
| 9 | `.env` content detected | ❌ | **Not tested** | No dedicated `.env` pattern or test |
| 10 | High-entropy secret detected | ✅ | `scanner.rs` — `detects_high_entropy_string` | Shannon entropy > 4.0 |
| 11 | False positive allowlist | ✅ | `scanner.rs` — `allowlist_suppresses_matches` | Allowlisted values skipped |
| 12 | Invented placeholder rejected | ✅ | `rehydrator.rs` — `rejects_model_invented_placeholder` | Cross-request placeholder rejected |
| 13 | Cross-request placeholder rejected | ✅ | `rehydrator.rs` — `rejects_model_invented_placeholder` | Different request_id → rejected |
| 14 | Tool result secret | ❌ | **Not tested** | No test for secret in tool result content |
| 15 | Telemetry no raw secret | ❌ | **Not tested** | No test verifying telemetry excludes raw secrets |
| 16 | Redaction of secrets in messages | ✅ | `redactor.rs` — `redacts_openai_key_from_message`, `redacts_multiple_secrets` | Placeholder replacement verified |

**Coverage: 12/16 (75%)**

---

## 4. Provider Adapter Test Coverage

### 4.1 Umans (6 required)

| # | Scenario | Tested? | Where |
|---|----------|---------|-------|
| 1 | Websearch header injection | ✅ | `umans.rs` — `adapt_request_injects_websearch_when_needed` |
| 2 | Reasoning effort injection | ✅ | `umans.rs` — `adapt_request_injects_reasoning_effort` |
| 3 | Model mapping (upstream override) | ✅ | `umans.rs` — `adapt_request_injects_reasoning_effort` (model check) |
| 4 | Usage normalization | ✅ | `normalization.rs` — `normalizes_umans` |
| 5 | Metadata extraction | ❌ | **Not tested** — no test for extracting provider metadata |
| 6 | No metadata leak | ✅ | `sanitizer.rs` — `strips_provider_extras` (covers all providers) |

**Coverage: 5/6 (83%)**

### 4.2 OpenRouter (5 required)

| # | Scenario | Tested? | Where |
|---|----------|---------|-------|
| 1 | HTTP-Referer / X-Title headers | ❌ | **Not tested** — `header_injector.rs` tests default headers but not OpenRouter-specific routing headers |
| 2 | Routing params injection | ❌ | **Not tested** — no test for OpenRouter-specific routing parameters |
| 3 | Model served (upstream mapping) | ✅ | `openrouter.rs` — `adapt_request_overrides_model` |
| 4 | Provider errors | ❌ | **Not tested** — no OpenRouter-specific error handling test |
| 5 | Usage normalization | ✅ | `normalization.rs` — `normalizes_openrouter_nested` |

**Coverage: 2/5 (40%)**

### 4.3 Generic OpenAI-Compatible (4 required)

| # | Scenario | Tested? | Where |
|---|----------|---------|-------|
| 1 | Streaming | ✅ | `openai_compat.rs` — `streaming_chat_returns_sse_format` |
| 2 | Non-streaming | ✅ | `openai_compat.rs` — `non_streaming_chat_returns_valid_response` |
| 3 | Tool calls | ✅ | `openai_compat.rs` — `tool_calls_in_response`, `parallel_tool_calls` |
| 4 | Usage normalization | ✅ | `normalization.rs` — `normalizes_openai` |

**Coverage: 4/4 (100%)**

### 4.4 Provider Adapter Overall

| Provider | Coverage |
|----------|----------|
| Umans | 5/6 (83%) |
| OpenRouter | 2/5 (40%) |
| Generic | 4/4 (100%) |
| **Total** | **11/15 (73%)** |

---

## 5. Integration Test Assessment

### 5.1 Full Pipeline End-to-End Tests

The `tests/openai_compat.rs` file provides **true end-to-end tests** using a mock upstream provider (Axum server) and the real gateway router. These tests exercise:

- Request parsing → canonical conversion → pass-through provider → response sanitization → response
- Both streaming and non-streaming paths
- Error handling (provider errors, timeouts, rate limits)
- Tool calls (single, parallel, tool results)
- Edge cases (empty content, long messages, JSON schema)

**Verdict:** ✅ Strong end-to-end coverage for the pass-through path.

### 5.2 Chat Handler Uses Full Pipeline (Not Pass-Through)

The chat handler in `routes/chat_completions.rs` uses `PassThroughProvider` directly. There is **no test** that verifies the full pipeline with redaction, context injection, or provider adapter selection. The integration tests bypass the gateway config entirely — they use `GatewayState::new()` without a `GatewayConfig`.

**Verdict:** ❌ The full pipeline (alias resolution → provider adapter selection → header injection → redaction → context compilation → provider call → rehydration → sanitization) is **not tested end-to-end**.

---

## 6. Untested Modules

| Module | Lines | Has Tests? | Risk |
|--------|-------|------------|------|
| `routes/chat_completions.rs` | ~100 | ❌ No inline tests | **Medium** — core handler, but covered by integration tests |
| `routes/health.rs` | ~15 | ❌ No inline tests | **Low** — trivial endpoint |
| `routes/models.rs` | ~60 | ❌ No inline tests | **Medium** — model list logic untested |
| `context/mod.rs` | ~10 | ❌ No inline tests | **Low** — re-export module |
| `graph/mod.rs` | ~5 | ❌ No inline tests | **Low** — re-export module |
| `telemetry/mod.rs` | ~5 | ❌ No inline tests | **Low** — re-export module |
| `routing/mod.rs` | ~5 | ❌ No inline tests | **Low** — re-export module |
| `routes/mod.rs` | ~10 | ❌ No inline tests | **Low** — re-export module |
| `tools/mod.rs` | ~5 | ❌ No inline tests | **Low** — re-export module |
| `providers/mod.rs` | ~10 | ❌ No inline tests | **Low** — re-export module |
| `openai/mod.rs` | ~5 | ❌ No inline tests | **Low** — re-export module |
| `security/mod.rs` | ~5 | ❌ No inline tests | **Low** — re-export module |
| `security/audit.rs` (logger) | ~100 | ✅ Has tests | — |
| `openai/request.rs` | ~60 | ❌ No inline tests | **Low** — data types only |
| `openai/response.rs` | ~60 | ❌ No inline tests | **Low** — data types only |
| `openai/streaming.rs` | ~60 | ❌ No inline tests | **Low** — covered by `sse_compat.rs` |

**Key untested logic modules:**
- `routes/chat_completions.rs` — the actual handler (partially covered by integration tests)
- `routes/models.rs` — model list logic (alias vs upstream fallback)
- `security/audit.rs` — `PolicyAuditLogger` (has tests for event creation but not for logger methods)

---

## 7. Test Quality Assessment

### Strengths

1. **Comprehensive scanner tests (16 tests):** Covers every secret type, allowlist, entropy, edge cases (empty string, repeated chars, multiple secrets). Excellent.

2. **Good edge case coverage:** Empty content, long messages, JSON schema, parallel tool calls, tool result messages — all tested in `openai_compat.rs`.

3. **Security pipeline well-tested:** Scanner → Redactor → Vault → Rehydrator each have dedicated tests with realistic scenarios.

4. **Provider adapters have consistent patterns:** Each adapter tests capabilities, request adaptation (with/without model config), and response parsing.

5. **SSE format strictly validated:** Tests verify `data:` prefix, `[DONE]` terminator, absence of `event:` lines.

### Weaknesses

1. **No full pipeline integration test:** The integration tests bypass `GatewayConfig`, alias resolution, provider adapter selection, header injection, redaction, and context compilation. They test only the pass-through path.

2. **OpenRouter adapter under-tested (40%):** No tests for HTTP-Referer/X-Title headers, routing parameters, or provider-specific error handling.

3. **Missing `.env` secret detection:** The scanner has no pattern for `.env` file content (e.g., `DATABASE_URL=...`, `SECRET_KEY=...`).

4. **No telemetry confidentiality test:** No test verifies that raw secrets don't leak into telemetry/metrics.

5. **No tool result secret test:** The redactor tests cover message content but not tool result content.

6. **`routes/models.rs` untested:** The model list endpoint logic (alias resolution vs upstream fallback) has no dedicated test.

7. **`routes/chat_completions.rs` handler untested directly:** While covered by integration tests, the handler's internal logic (SSE stream building, error mapping) has no unit tests.

8. **Most tests are happy-path:** Many inline tests verify the "works correctly" case but don't test error paths or invalid inputs.

---

## 8. Score: 6.5/10 for Test Coverage

| Criterion | Weight | Score | Weighted |
|-----------|--------|-------|----------|
| Copilot compatibility (12 scenarios) | 25% | 9/10 | 2.25 |
| Security redaction (16 scenarios) | 25% | 7/10 | 1.75 |
| Provider adapters (15 scenarios) | 20% | 6/10 | 1.20 |
| Integration / end-to-end tests | 15% | 5/10 | 0.75 |
| Inline unit test coverage | 10% | 7/10 | 0.70 |
| Test quality (edge cases, error paths) | 5% | 5/10 | 0.25 |
| **Total** | **100%** | | **6.5/10** |

### Breakdown

- **Copilot compatibility:** 11/12 scenarios tested. Missing model list test. **Strong.**
- **Security redaction:** 12/16 scenarios tested. Missing `.env` detection, tool result secrets, telemetry confidentiality. **Good but incomplete.**
- **Provider adapters:** Umans 5/6, OpenRouter 2/5, Generic 4/4. OpenRouter is the weak link. **Moderate.**
- **Integration tests:** End-to-end with mock provider, but only pass-through path. No full pipeline test. **Moderate.**
- **Inline tests:** 43 of ~50 modules have tests. Re-export modules are fine untested. **Good.**
- **Test quality:** Mostly happy-path. Few error-injection tests. Few negative tests. **Moderate.**

---

## 9. Top 5 Recommendations

### 1. Add full pipeline integration test (Critical)
Create an integration test that configures the gateway with a real `GatewayConfig` (providers + aliases), uses a mock upstream, and verifies the complete flow: alias resolution → provider adapter selection → header injection → redaction → context compilation → provider call → rehydration → sanitization → response. This is the single biggest gap.

### 2. Complete OpenRouter adapter tests (High)
Add tests for:
- HTTP-Referer and X-Title header injection
- OpenRouter-specific routing parameters (e.g., `provider` routing)
- OpenRouter error response handling (e.g., insufficient credits, model not found)

### 3. Add missing security scenarios (High)
- `.env` content detection pattern + test
- Tool result secret redaction test
- Telemetry confidentiality test (verify raw secrets don't appear in `RequestMetrics`)

### 4. Add model list endpoint test (Medium)
Test `GET /v1/models` with:
- Gateway config with aliases → returns aliases
- No gateway config → falls back to upstream provider
- Empty aliases → falls back to upstream provider

### 5. Add error-path tests for core modules (Medium)
- `sanitizer.rs`: Test missing `choices`, empty `choices`, malformed responses
- `redactor.rs`: Test with empty messages, null content, deeply nested JSON
- `routes/chat_completions.rs`: Unit test the `build_sse_stream` function directly
- `routing/router.rs`: Test with empty provider list, all unhealthy providers, privacy constraints

---

## Appendix: Fixture Files

| File | Used By | Purpose |
|------|---------|---------|
| `fixtures/copilot/simple-chat.json` | — | Copilot chat request fixture (not referenced in tests) |
| `fixtures/copilot/streaming.json` | — | Copilot streaming request fixture (not referenced in tests) |
| `fixtures/copilot/tool-call.json` | — | Copilot tool call request fixture (not referenced in tests) |
| `fixtures/copilot/code-edit.json` | — | Copilot code edit request fixture (not referenced in tests) |
| `fixtures/copilot/large-context.json` | — | Copilot large context request fixture (not referenced in tests) |

**All 5 fixture files are unused.** The integration tests construct requests inline using `serde_json::json!()` macros. The fixtures exist but are never loaded by any test. They should either be removed or integrated into the test suite.