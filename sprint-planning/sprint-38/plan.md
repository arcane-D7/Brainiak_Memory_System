# Sprint 38: GatewayPipeline — Vertical Slice Integration

> **Date:** 2026-06-20
> **Sprint:** 38
> **Theme:** Create the central pipeline orchestrator and wire the first vertical slice end-to-end
> **Duration:** 2 weeks
> **Dependencies:** Sprint 37 (Compatibility Hardening)
> **Status:** ✅ Complete
> **Audit Reference:** [Post-Sprint 37 Audit](../audit/audit-post-sprint-37.md) — Runtime Integration 3.5/10

---

## 1. Executive Summary

This is the **most critical sprint** in the gateway roadmap. The Post-Sprint 37 audit found that 13 of 20 pipeline steps are completely not wired. The `chat_completions.rs` handler is still a 5-step pass-through: validate → canonical → PassThroughProvider → sanitize → return.

This sprint creates the `GatewayPipeline` struct — the central orchestrator that owns all sub-modules — and wires the first vertical slice:

```
Copilot → Brainiak Gateway → alias resolution → provider adapter → secret redaction
→ provider-specific headers → response sanitizer → telemetry → Copilot response
```

This proves the core value: Brainiak controls what goes out, how providers are called, and what comes back.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Create `GatewayPipeline` struct | Pipeline orchestrator exists and owns all sub-modules | Runtime #1 |
| G2 | Wire alias resolution into chat handler | `resolve_alias()` called before provider selection | Runtime #4 |
| G3 | Wire provider adapter selection | `PassThroughProvider` replaced by adapter dispatch | Runtime #5, #12 |
| G4 | Wire secret redaction before provider calls | `Redactor::redact()` called on every request | Security C1 |
| G5 | Wire telemetry recording | `MetricsCollector::record()` called on every request | Telemetry #4 |
| G6 | Wire streaming sanitizer | `sanitize_stream_chunk()` called in streaming path | Copilot #5 |
| G7 | Expand `GatewayState` | Add Storage, Redactor, Vault, Rehydrator fields | Runtime #1 |

---

## 3. Tickets

### UX-3801: Create `GatewayPipeline` Struct

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs` (new)
- `crates/brainiak-gateway/src/lib.rs` (add `pub mod pipeline`)

**Description:**

Create the central pipeline orchestrator:

```rust
pub struct GatewayPipeline {
    config: GatewayConfig,
    alias_resolver: AliasResolver,
    workspace_resolver: WorkspaceResolver,
    redactor: Redactor,
    vault: SecretVault,
    rehydrator: Rehydrator,
    context_compiler: ContextCompiler,
    provider_router: ProviderRouter,
    tool_runtime: ToolRuntime,
    sanitizer: ResponseSanitizer,
    telemetry: MetricsCollector,
    graph_store: ConversationGraphStore,
    audit_logger: PolicyAuditLogger,
}

impl GatewayPipeline {
    pub async fn execute(&self, request: ChatCompletionRequest) -> Result<Response>;
    pub async fn execute_stream(&self, request: ChatCompletionRequest) -> Result<impl Stream>;
}
```

The `execute()` method implements all 20 pipeline steps in order. The chat handler delegates to `pipeline.execute(request)` instead of inlining logic.

**Acceptance Criteria:**
- `GatewayPipeline` struct exists with all sub-module fields
- `execute()` method implements steps 1-20 in order
- `execute_stream()` method implements streaming variant
- Chat handler calls `pipeline.execute()` instead of inline logic
- `PassThroughProvider` is only used in explicit debug mode

---

### UX-3802: Wire Alias Resolution + Provider Adapter Selection

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/providers/mod.rs` (add `select_adapter()` factory)

**Description:**

After canonical conversion, the pipeline must:
1. Call `aliases::resolve_alias()` to resolve the model alias
2. Select the appropriate provider adapter based on the resolved provider kind
3. Use the adapter's `adapt_request()` to build the provider-specific request

```rust
fn select_adapter(kind: &ModelProviderKind) -> Box<dyn ProviderAdapter> {
    match kind {
        ModelProviderKind::Umans => Box::new(UmansAdapter::new()),
        ModelProviderKind::OpenRouter => Box::new(OpenRouterAdapter::new()),
        ModelProviderKind::Anthropic => Box::new(AnthropicAdapter::new()),
        ModelProviderKind::OpenAiCompatible => Box::new(OpenAiCompatibleAdapter::new()),
        ModelProviderKind::Local => Box::new(LocalAdapter::new()),
    }
}
```

**Acceptance Criteria:**
- `resolve_alias()` is called on every request
- Provider adapter is selected based on resolved provider kind
- `adapt_request()` is called to build provider-specific request
- `PassThroughProvider` is not used in production path
- `state.gateway_config` is read and used

---

### UX-3803: Wire Secret Redaction Before Provider Calls

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/security/redactor.rs`

**Description:**

Before forwarding to the provider, the pipeline must:
1. Create a request-scoped `SecretVault`
2. Call `Redactor::redact()` on all message content, tool definitions, and context
3. Store the vault for later rehydration
4. Clear the vault after the request completes

```rust
// In pipeline.execute():
let vault = SecretVault::new(request_id.clone());
let redactor = Redactor::new(vault.clone());
let redacted_canonical = redactor.redact(&canonical, &request_id)?;
// ... send redacted_canonical to provider ...
```

**Acceptance Criteria:**
- `Redactor::redact()` is called on every request before provider call
- Secrets are replaced with `<SECRET_REF:...>` placeholders
- Vault is request-scoped and cleared after response
- A prompt containing `sk-...` reaches provider only with placeholders
- Integration test proves redaction works end-to-end

---

### UX-3804: Wire Telemetry Recording

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/telemetry/metrics.rs`

**Description:**

After the provider response, the pipeline must:
1. Create a `RequestMetrics` struct
2. Populate all fields from the canonical request + provider response
3. Calculate `total_latency_ms` using `std::time::Instant`
4. Call `state.metrics_collector.record(metrics)`

For streaming:
1. Record `request_start_time` at the beginning
2. Record `first_chunk_time` when the first content delta arrives
3. Calculate `ttft_ms = first_chunk_time - request_start_time`
4. Count tokens as chunks arrive
5. Calculate `tokens_per_second = output_tokens / generation_duration`
6. Record metrics when stream ends

**Acceptance Criteria:**
- `MetricsCollector::record()` is called on every request
- `total_latency_ms` is calculated for all requests
- `ttft_ms` is calculated for streaming requests
- `tokens_per_second` is calculated for streaming requests
- Token counts are populated from provider response
- Dashboard endpoints return non-empty data after requests

---

### UX-3805: Wire Streaming Sanitizer

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/sanitizer.rs`

**Description:**

The streaming path must call `sanitize_stream_chunk()` on each delta before emitting it to the SSE stream. Currently `build_sse_stream()` builds chunks from raw provider text deltas with no sanitization.

**Acceptance Criteria:**
- `sanitize_stream_chunk()` is called on every streaming delta
- Provider metadata cannot leak through streaming
- SSE format remains correct (`data: {chunk}\n\n`, `data: [DONE]`)

---

### UX-3806: Expand `GatewayState`

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/lib.rs`

**Description:**

Add the missing fields to `GatewayState`:

```rust
pub struct GatewayState {
    pub provider_config: RemoteModelProviderConfig,
    pub gateway_config: Option<GatewayConfig>,
    pub metrics_collector: Arc<MetricsCollector>,
    pub storage: Option<Arc<Storage>>,           // NEW
    pub pipeline: Option<Arc<GatewayPipeline>>,   // NEW
}
```

The `pipeline` field is `Option` to allow gradual migration — when `None`, the handler falls back to the old pass-through path. When `Some`, the handler delegates to `pipeline.execute()`.

**Acceptance Criteria:**
- `GatewayState` has `storage` and `pipeline` fields
- When `pipeline` is `Some`, chat handler delegates to `pipeline.execute()`
- When `pipeline` is `None`, chat handler falls back to old path (backward compatible)
- All existing tests still pass

---

### UX-3807: Add Pipeline Integration Tests

**Priority:** P1
**Type:** Test
**Files:**
- `crates/brainiak-gateway/tests/pipeline_integration.rs` (new)

**Description:**

Create integration tests that verify the full pipeline works end-to-end:

1. Test that a request goes through alias resolution
2. Test that secrets are redacted before provider call
3. Test that telemetry is recorded
4. Test that streaming path sanitizes chunks
5. Test that non-streaming path sanitizes response
6. Test that `PassThroughProvider` is not used when pipeline is active

**Acceptance Criteria:**
- 6+ integration tests covering the pipeline
- Tests use mock provider that records what it receives
- Tests verify redacted content reaches provider
- Tests verify telemetry is recorded

---

## 4. Pipeline Step Mapping

| Step | Sprint 38 Status | Implementation |
|------|:---:|----------------|
| 1. Accept request | ✅ Already wired | Axum handler |
| 2. Assign request_id | ✅ Already wired | Uuid::new_v4() |
| 3. Convert to canonical | ✅ Already wired | openai_to_canonical() |
| 4. Resolve model alias | ✅ **NEW** | aliases::resolve_alias() |
| 5. Resolve provider | ✅ **NEW** | select_adapter() |
| 6. Resolve workspace | ⏳ Sprint 39 | workspace_resolver |
| 7. Classify task type | ⏳ Sprint 39 | routing/router.rs |
| 8. Policy precheck | ⏳ Sprint 40 | PolicyEngine |
| 9. Redact secrets | ✅ **NEW** | Redactor::redact() |
| 10. Compile context | ⏳ Sprint 39 | ContextCompiler |
| 11. Select tool profile | ⏳ Sprint 41 | ToolProfile |
| 12. Build provider request | ✅ **NEW** | adapter.adapt_request() |
| 13. Inject headers | ✅ **NEW** | header_injector |
| 14. Call provider | ✅ Already wired | adapter.chat() |
| 15. Tool loop | ⏳ Sprint 41 | ToolExecutor |
| 16. Capture telemetry | ✅ **NEW** | MetricsCollector::record() |
| 17. Sanitize response | ✅ Already wired | sanitize_response() |
| 18. Rehydrate placeholders | ⏳ Sprint 39 | Rehydrator |
| 19. Persist graph | ⏳ Sprint 39 | graph_store |
| 20. Return response | ✅ Already wired | Return |

**Sprint 38 wires steps 4, 5, 9, 12, 13, 16 — bringing total from 5 to 11 of 20.**

---

## 5. Acceptance Criteria

```
GatewayPipeline struct exists and orchestrates 11 of 20 steps.
Chat handler delegates to pipeline.execute() when pipeline is configured.
Secret redaction runs before every provider call.
Telemetry is recorded on every request.
Streaming path sanitizes each chunk.
PassThroughProvider is only used in debug mode.
6+ pipeline integration tests pass.
All 775+ existing tests still pass.
Health check: 7/7 gates pass.
```
