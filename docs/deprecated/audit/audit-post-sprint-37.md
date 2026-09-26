# Brainiak Gateway — Post-Sprint 37 Comprehensive Audit Report

**Audit date:** 2026-06-20
**Auditors:** 10 parallel AI audit agents (DeepSeek V4 Flash)
**Scope:** Full `brainiak-gateway` crate + `brainiak-storage` + `brainiak-policy` + `brainiak-core`
**Reference:** [External 10/10 Readiness Report](external-audit/brainiak_gateway_10_10_readiness_report.md)
**Baseline:** Sprint 37 complete — 775 tests passing, clippy clean

---

## Executive Summary

The Brainiak Gateway has **excellent module architecture** but **near-zero runtime orchestration**. Sprints 29–37 built all the right components — scanner, redactor, vault, rehydrator, context compiler, conversation graph, tool runtime, telemetry, smart routing, provider adapters, encryption, audit mode — but **none of them are connected to the actual `/v1/chat/completions` request path**.

The current runtime is still a 5-step pass-through pipeline:

```
validate → canonical → PassThroughProvider → sanitize (non-stream only) → return
```

The required production pipeline has 20 steps. **Only 5 are wired. 13 are completely not wired. 2 are partial.**

### Score Summary

| Area | External Report Estimate | Actual Audit Score | Delta |
|------|:---:|:---:|:---:|
| Architecture | 8.5/10 | **8.5/10** | — |
| Module Design | 8.0/10 | **8.0/10** | — |
| Security Model | 8.5/10 | **5.0/10** | ↓ 3.5 |
| Provider Capability Layer | 7.0/10 | **5.5/10** | ↓ 1.5 |
| Context/Graph Engine | 7.5/10 | **2.0/10** | ↓ 5.5 |
| Runtime Integration | 4.0/10 | **3.5/10** | ↓ 0.5 |
| Copilot BYOK Readiness | 4.5/10 | **4.0/10** | ↓ 0.5 |
| Telemetry & Observability | — | **4.2/10** | new |
| Tool Runtime | — | **4.0/10** | new |
| Policy & Safety | — | **5.9/10** | new |
| Storage & Persistence | — | **5.0/10** | new |
| Test Coverage | — | **6.5/10** | new |
| Copilot Compatibility | — | **7.0/10** | new |
| **Overall Gateway Readiness** | — | **4.7/10** | — |

The external report was **optimistic** about security and context/graph because it assumed modules were wired. They are not. The actual runtime integration score is even lower than estimated.

---

## 1. Runtime Integration Audit

**Score: 3.5/10**

### Current Flow (Actual)

```mermaid
flowchart LR
    A["Copilot BYOK<br/>POST /v1/chat/completions"] --> B["validate_chat_request"]
    B --> C["openai_to_canonical"]
    C --> D["PassThroughProvider::new<br/>(uses state.provider_config)"]
    D --> E{stream?}
    E -->|Yes| F["provider.stream_chat"]
    F --> G["build_sse_stream<br/>(format as SSE chunks)"]
    G --> H["Return SSE response"]
    E -->|No| I["provider.chat"]
    I --> J["sanitize_response<br/>(strip extras, normalize usage)"]
    J --> K["Return JSON response"]
```

### Desired Flow (from External Report)

```mermaid
flowchart LR
    A["Copilot BYOK"] --> B["1. Accept + parse request"]
    B --> C["2. Assign request_id + trace_id"]
    C --> D["3. Convert to canonical"]
    D --> E["4. Resolve model alias"]
    E --> F["5. Resolve provider + upstream model"]
    F --> G["6. Resolve workspace / project / profile"]
    G --> H["7. Classify task type"]
    H --> I["8. Run policy precheck"]
    I --> J["9. Redact secrets + sensitive data"]
    J --> K["10. Compile context under token budget"]
    K --> L["11. Select allowed tool profile"]
    L --> M["12. Build provider request (adapter)"]
    M --> N["13. Inject provider-specific headers"]
    N --> O["14. Call upstream provider"]
    O --> P["15. Execute tool loop if tool calls"]
    P --> Q["16. Capture telemetry"]
    Q --> R["17. Sanitize provider response"]
    R --> S["18. Rehydrate placeholders safely"]
    S --> T["19. Persist conversation graph"]
    T --> U["20. Return strict Copilot-compatible"]
```

### Gap Analysis: 20 Pipeline Steps

| # | Step | Status | Evidence |
|---|------|--------|----------|
| 1 | Accept raw OpenAI-compatible request | ✅ **WIRED** | `chat_completions.rs:40-42` — Axum extracts `Json(request)` |
| 2 | Assign `request_id` + `trace_id` | ⚠️ **PARTIAL** | `request_id` generated via `Uuid::new_v4()`; no `trace_id` |
| 3 | Convert to canonical request | ✅ **WIRED** | `chat_completions.rs:53` — `openai_to_canonical(&request)` |
| 4 | Resolve model alias | ❌ **NOT WIRED** | `aliases.rs:18` — `resolve_alias()` exists, never called from chat handler |
| 5 | Resolve provider + upstream model | ❌ **NOT WIRED** | `config.rs:90` — `GatewayConfig::resolve_alias()` exists, `gateway_config` field never read |
| 6 | Resolve workspace / project / profile | ❌ **NOT WIRED** | `context/workspace_resolver.rs` — module exists, zero references from handler |
| 7 | Classify task type | ❌ **NOT WIRED** | `routing/router.rs:14` — `TaskType` enum exists, never called |
| 8 | Run policy precheck | ❌ **NOT WIRED** | No `PolicyEngine` struct exists |
| 9 | Redact secrets + sensitive data | ❌ **NOT WIRED** | `security/redactor.rs:66` — `Redactor::redact()` exists, never called from handler |
| 10 | Compile context under token budget | ❌ **NOT WIRED** | `context/mod.rs` — all modules exist, zero references from handler |
| 11 | Select allowed tool profile | ❌ **NOT WIRED** | `tools/profiles.rs` — profiles exist, handler passes `canonical.tools` directly |
| 12 | Build provider request (adapter) | ⚠️ **PARTIAL** | Adapters exist but handler uses `PassThroughProvider` directly |
| 13 | Inject provider-specific headers | ❌ **NOT WIRED** | `header_injector.rs:79` — `inject_headers()` exists, never called |
| 14 | Call upstream provider | ✅ **WIRED** | `chat_completions.rs:61/75` — calls `provider.chat()` / `stream_chat()` |
| 15 | Execute tool loop if tool calls | ❌ **NOT WIRED** | `tools/executor.rs` — executor exists, no tool loop in handler |
| 16 | Capture telemetry | ❌ **NOT WIRED** | `telemetry/metrics.rs:134` — `MetricsCollector::record()` exists, never called |
| 17 | Sanitize provider response | ✅ **WIRED** (non-stream) | `chat_completions.rs:78` — `sanitize_response()` called for non-streaming only |
| 18 | Rehydrate placeholders safely | ❌ **NOT WIRED** | `security/rehydrator.rs` — `Rehydrator` exists, never called |
| 19 | Persist conversation graph | ❌ **NOT WIRED** | `graph/mod.rs` — all modules exist, no persistence call |
| 20 | Return strict Copilot-compatible response | ✅ **WIRED** | Returns sanitized JSON or SSE stream |

**Summary:** 5 WIRED, 2 PARTIAL, 13 NOT WIRED

### Key Finding: `GatewayPipeline` Does Not Exist

`GatewayPipeline` is referenced **0 times** in the Rust source code. There is no pipeline orchestrator struct. The chat handler is a free function with inline procedural logic.

---

## 2. Security & Secret Firewall Audit

**Score: 5.0/10**

### Module Inventory

| Module | File | Purpose | Wired into Runtime? |
|--------|------|---------|:---:|
| SecretScanner | `scanner.rs` | Regex + entropy detection of 16 secret types | ❌ |
| Redactor | `redactor.rs` | Replaces secrets with `<SECRET_REF:...>` placeholders | ❌ (only in ToolExecutor) |
| SecretVault | `vault.rs` | Memory-only key-value store for secret mapping | ❌ |
| Rehydrator | `rehydrator.rs` | Replaces placeholders with originals in response | ❌ |
| PolicyAuditLogger | `audit.rs` | Logs redaction/rehydration/block events | ❌ |
| AuditMode | `audit_mode.rs` | Controls which artifacts are persisted | ❌ |
| LocalEncryption | `encryption.rs` | XOR placeholder with HMAC-SHA256 (documented) | ❌ |
| Response Sanitizer | `sanitizer.rs` | Strips provider extras from responses | ✅ |
| Auth Middleware | `lib.rs` | Bearer token auth with constant-time comparison | ✅ |
| MetricsCollector | `telemetry/metrics.rs` | In-memory ring buffer of per-request metrics | ✅ (in state, never called) |

**8 of 11 security modules are not wired into the runtime request path.**

### Secret Type Coverage

| Secret Type | Scanner Pattern? | Redacted? | Tested? |
|-------------|:---:|:---:|:---:|
| OpenAI Key (`sk-...`) | ✅ | ✅ | ✅ |
| Anthropic Key (`sk-ant-...`) | ✅ | ✅ | ✅ |
| OpenRouter Key (`sk-or-...`) | ✅ | ✅ | ✅ |
| Umans Key (`sk-umans-...`) | ✅ | ✅ | ❌ |
| GitHub Token (`ghp_...`) | ✅ | ✅ | ✅ |
| JWT (`eyJ...`) | ✅ | ✅ | ✅ |
| Private Key (PEM) | ✅ | ✅ (NeverStore) | ✅ |
| Database URL | ✅ | ✅ | ✅ |
| AWS Access Key | ✅ | ✅ | ✅ |
| AWS Secret Key | ✅ | ✅ | ❌ |
| Google API Key | ✅ | ✅ | ✅ |
| Azure Key | ✅ | ✅ | ❌ |
| Stripe Key | ✅ | ✅ | ✅ |
| Supabase Key | ✅ | ✅ | ❌ |
| Password in URL | ✅ | ✅ | ✅ |
| High-entropy strings | ✅ | ✅ | ✅ |
| **`.env` file content** | **❌** | **❌** | **❌** |

### Critical Security Gaps

| # | Gap | Severity | Impact |
|---|-----|:---:|--------|
| C1 | No redaction in chat completions handler | **CRITICAL** | Secret exfiltration to 3rd-party providers |
| C2 | No rehydration pipeline | **CRITICAL** | Broken Copilot BYOK flow |
| C3 | No streaming redaction | **CRITICAL** | Secrets in streaming responses sent to Copilot |
| H1 | `.env` content not detected | HIGH | `.env` files pasted into prompts bypass scanning |
| H2 | Encryption is XOR placeholder, not AES-256-GCM | HIGH | No real confidentiality for stored secrets |
| H3 | No security module lifecycle in GatewayState | HIGH | Feature cannot be toggled on |
| H4 | No per-request vault cleanup | HIGH | Memory leak of secret mappings |

### What's Good

- **Rehydrator** (⭐ 9/10) — Best module: authorized placeholder set, model-invented rejection, policy checks
- **Audit Mode** (⭐ 9/10) — `save_prompt_before_redaction` always returns `false`
- **Auth Middleware** (⭐ 10/10) — Constant-time comparison, env-var gated
- **Scanner** (⭐ 8/10) — 16 regex patterns, Shannon entropy, allowlist, deduplication
- **Vault** (⭐ 8/10) — Memory-only, HMAC-SHA256 fingerprinting, thread-safe

---

## 3. Provider Adapters Audit

**Score: 5.5/10**

### Provider Adapter Inventory

| Provider Adapter | Trait Implemented? | `adapt_request()` | `parse_response()` | Wired into Runtime? |
|---|---|---|---|---|
| `UmansAdapter` | No trait — standalone struct | ✅ | ✅ (no-op) | ❌ |
| `OpenRouterAdapter` | No trait — standalone struct | ✅ | ✅ (no-op) | ❌ |
| `OpenAiCompatibleAdapter` | No trait — standalone struct | ✅ | ✅ (no-op) | ❌ |
| `AnthropicAdapter` | No trait — standalone struct | ✅ (full conversion) | ✅ (full conversion) | ❌ |
| `LocalAdapter` | No trait — standalone struct | ✅ (thin wrapper) | ✅ (no-op) | ❌ |
| `PassThroughProvider` | No trait (different shape) | N/A | N/A | ✅ **(the only one used)** |

**Critical finding:** `PassThroughProvider` is the only provider wired into runtime. All 5 adapters are dead code.

### Provider Feature Matrix

| Feature | Umans | OpenRouter | OpenAI-Compatible | Anthropic | Local |
|---|:---:|:---:|:---:|:---:|:---:|
| Streaming | ✅ | ✅ | ✅ | ✅ | ✅ |
| Tools | ✅ | ✅ | ✅ | ✅ | ✅ |
| JSON schema | ✅ | ✅ | ✅ | ❌ | ❌ |
| Reasoning effort | ✅ | ❌ | ❌ | ✅ | ❌ |
| Web search | ✅ | ❌ | ❌ | ❌ | ❌ |
| Prompt cache | ❌ | ❌ | ❌ | ✅ | ❌ |
| Provider routing | ❌ | ✅ | ❌ | ❌ | ❌ |
| Custom headers | ✅ | ✅ | ✅ | ✅ | ❌ |
| Message format conversion | No | No | No | **Full** | No |

### Routing & Fallback

| Module | Exists? | Wired? |
|--------|:---:|:---:|
| `ProviderRouter` (task type, privacy, health, scoring) | ✅ | ❌ |
| `FallbackManager` (rate limit, 5xx, timeout, network error) | ✅ | ❌ |
| `HealthChecker` (error rate, latency, consecutive errors) | ✅ | ❌ |
| `HeaderInjector` (web search, reasoning effort, defaults) | ✅ | ❌ |
| `UsageNormalizer` (OpenAI, Anthropic, OpenRouter, Umans) | ✅ | ❌ |

All routing modules are well-designed but **never called** from the chat handler.

---

## 4. Context & Graph Engine Audit

**Score: 2.0/10**

### Context Compiler Module Inventory

| Module | Purpose | Wired into Runtime? |
|--------|---------|:---:|
| `WorkspaceResolver` | Resolve workspace from alias or prompt | ❌ |
| `ProfilesConfig` | Load project profiles from YAML | ❌ |
| `SkillLibrary` | Load skills from `~/.brainiak/skills/` | ❌ |
| `RuleCompiler` | 6 priority-ordered rule sections | ❌ |
| `BudgetManager` | Token budget enforcement | ❌ |

### Conversation Graph Module Inventory

| Module | Purpose | Wired into Runtime? |
|--------|---------|:---:|
| `GraphNode` (17 node types) | SHA-256 content hashing | ❌ |
| `GraphEdge` (11 edge types) | Relationship tracking | ❌ |
| `Scorer` | Deterministic scoring formula | ❌ |
| `Retriever` | Security-filtered, score-ranked retrieval | ❌ |
| `ProgressionManager` | 9-state lifecycle tracking | ❌ |
| `CrossConversationRetriever` | Same-project, pinned decisions | ❌ |
| Storage (SQLite) | `conversation_nodes` + `conversation_edges` tables | ✅ (schema exists) |

### Key Findings

- **`CompiledContext` struct does not exist** — no unified return type for the compiler pipeline
- **`GatewayState` has no `Storage` field** — can't persist or query graph data
- **`chat_completions()` handler** does exactly 4 things: validate, convert format, forward to provider, sanitize — zero context/graph calls
- **Comment in `lib.rs`:** *"Sprint 29 — no enrichment, redaction, or context compilation yet"* — stale through Sprint 37
- Skills load from `~/.brainiak/skills/` ✅ (not Copilot native discovery)
- `CompiledRules` has `total_token_estimate` ✅ but the other 8 expected fields on `CompiledContext` don't exist

---

## 5. Tool Runtime Audit

**Score: 4.0/10**

### Module Inventory

| Module | Purpose | Wired into Runtime? |
|--------|---------|:---:|
| `ToolRegistry` | 10 categories, tool definitions, profile filtering | ❌ |
| `ToolProfile` | Readonly/Coder/Troubleshooter/WebDebug | ❌ |
| `ProfileManager` | YAML-loadable dynamic profiles | ❌ |
| `ToolValidator` | 7 validation checks | ❌ |
| `ToolExecutor` | Validate → approve → execute → redact | ❌ (`#[allow(dead_code)]`) |

### Validation Check Coverage

| # | Check | Implemented? | Tested? |
|---|-------|:---:|:---:|
| 1 | Tool exists | ✅ | ✅ |
| 2 | Args match schema | ⚠️ Partial (required-only) | ✅ basic |
| 3 | Workspace boundary | ✅ | ✅ |
| 4 | Path safety | ✅ | ✅ |
| 5 | Secret policy | ✅ | ✅ |
| 6 | Destructive action | ✅ | ✅ |
| 7 | Approval required | ✅ | ✅ |

### Tool Loop Analysis

| Aspect | Status |
|--------|--------|
| Provider returns `tool_calls` | ✅ Supported in types |
| Parse tool call from response | ⚠️ Parsed but not acted upon |
| Validate tool call | ✅ Code exists, never invoked |
| Execute tool locally | ⚠️ Code exists but dead (`#[allow(dead_code)]`) |
| Redact tool result | ✅ Code exists, only called from dead code |
| Send tool result back to provider | ❌ Not implemented |
| Continue loop (multi-turn) | ❌ Not implemented |
| Streaming `tool_calls` delta | ❌ Not implemented |

**The multi-turn tool call loop is entirely absent from `chat_completions.rs`.**

### Default Restrictions

| Restriction | Enforced? | Notes |
|-------------|:---:|-------|
| No write outside workspace | ✅ | In validator (never invoked) |
| No shell without policy | ⚠️ | Stub only — returns mock |
| No .env exfiltration | ✅ | In validator (never invoked) |
| No raw private keys | ✅ | In validator (never invoked) |
| No git push without approval | ⚠️ | Test-only registration |
| No deployment without approval | ❌ | Never registered |
| No deletion without approval | ⚠️ | Test-only registration |
| `apply_patch` | ⚠️ | No-op stub |

---

## 6. Telemetry & Observability Audit

**Score: 4.2/10**

### Telemetry Field Coverage

| # | Required Field | Present in `RequestMetrics`? | Captured? |
|---|---|:---:|:---:|
| 1 | `request_id` | ✅ | ❌ Never recorded |
| 2 | `conversation_id` | ✅ | ❌ |
| 3 | `workspace_id` | ✅ | ❌ |
| 4 | `provider` | ✅ | ❌ |
| 5 | `model_requested` | ✅ | ❌ |
| 6 | `model_served` | ✅ | ❌ |
| 7 | `status_code` | ✅ | ❌ |
| 8 | `streaming` | **❌ MISSING** | ❌ |
| 9 | `ttft_ms` | ✅ | ❌ Never calculated |
| 10 | `total_latency_ms` | ✅ | ❌ Never calculated |
| 11 | `input_tokens` | ✅ | ❌ Never populated |
| 12 | `output_tokens` | ✅ | ❌ |
| 13 | `reasoning_tokens` | ✅ | ❌ |
| 14 | `cached_input_tokens` | ⚠️ Renamed `cache_read_tokens` | ❌ |
| 15 | `cache_write_tokens` | ✅ | ❌ |
| 16 | `tokens_per_second` | ✅ | ❌ Never calculated |
| 17 | `retry_count` | ✅ | ❌ Always 0 |
| 18 | `rate_limit_count` | ✅ | ❌ Always 0 |
| 19 | `error_type` | ✅ | ❌ |
| 20 | `websearch_provider` | ✅ | ❌ |
| 21 | `websearch_used` | ✅ | ❌ |
| 22 | `context_tokens_injected` | ✅ | ❌ |
| 23 | `skills_injected` | ✅ | ❌ |
| 24 | `tools_injected` | ✅ | ❌ |
| 25 | `secrets_detected` | **❌ MISSING** | ❌ |
| 26 | `secrets_redacted` | ✅ | ❌ |
| 27 | `placeholders_rehydrated` | **❌ MISSING** | ❌ |
| 28 | `policy_decision` | **❌ MISSING** | ❌ |

**4 fields missing entirely. 24 fields present but never populated.**

### Runtime Integration

- `chat_completions.rs` does **not** call `state.metrics_collector.record()` anywhere
- `TelemetryStore` (SQLite persistence) is never instantiated or called
- TTFT and tokens/s are **never calculated** — streaming path has no timing instrumentation
- All dashboard endpoints return empty data (ring buffer is always empty)

### Dashboard Endpoints

| Endpoint | Functional? | Data |
|----------|:---:|------|
| `GET /dashboard` | ✅ | Empty (no metrics recorded) |
| `GET /metrics/models` | ✅ | Empty |
| `GET /metrics/providers` | ✅ | Empty |
| `GET /metrics/redactions` | ✅ | Empty |
| `GET /metrics/conversations` | ✅ | Empty |
| `GET /metrics/context` | ✅ | Empty |
| `GET /metrics/errors` | ✅ | Empty |
| `GET /request-log` | ❌ | Does not exist |
| `GET /tool-events` | ❌ | Does not exist |
| `GET /routing-decisions` | ❌ | Does not exist |

### What's Good

- **Usage Normalizer** (⭐ 9/10) — Covers OpenAI, Anthropic, OpenRouter, Umans with full field extraction
- **Benchmark System** (⭐ 7/10) — 8 ranking categories with multi-factor scoring
- **SQLite Schema** (⭐ 8/10) — 26 columns, proper indexes
- **Secrets Safety** (⭐ 9/10) — Only counts and IDs, no raw prompts

---

## 7. Copilot Compatibility Audit

**Score: 7.0/10**

### OpenAI Schema Compliance

| Field | In Response Type | Stripped? | Tested? |
|-------|:---:|:---:|:---:|
| `id`, `object`, `created`, `model` | ✅ | N/A (kept) | ✅ |
| `choices[].message.role/content/tool_calls` | ✅ | N/A (kept) | ✅ |
| `choices[].finish_reason` | ✅ | N/A (kept) | ✅ |
| `usage.prompt_tokens/completion_tokens/total_tokens` | ✅ | Normalized | ✅ |
| `system_fingerprint` | ✅ | Stripped (set to None) | ✅ |
| `provider_metadata` | ❌ Not in struct | Stripped | ✅ |
| `routing_info` | ❌ Not in struct | Stripped | ✅ |
| `debug_trace` | ❌ Not in struct | Stripped | ✅ |
| `reasoning_tokens` | ❌ Internal only | Not in response | ✅ |

### Streaming Compliance

| Requirement | Status |
|---|:---:|
| Only `data: {chunk}` lines | ✅ |
| No `event:` lines | ✅ |
| `data: [DONE]` terminator | ✅ |
| Double newlines between events | ✅ |
| Initial role chunk | ✅ |
| Final `finish_reason` chunk | ✅ |
| No custom chunk types | ✅ |
| Content-Type `text/event-stream` | ✅ |
| Cache-Control `no-cache` | ✅ |

### Test Coverage

| Scenario | Has Test? | Passes? |
|---|:---:|:---:|
| Accepts Copilot request (non-streaming) | ✅ | ✅ |
| Accepts Copilot request (streaming) | ✅ | ✅ |
| Normalizes unknown fields | ✅ | ✅ |
| Streams valid SSE | ✅ | ✅ |
| Returns valid non-streaming | ✅ | ✅ |
| Strips provider metadata | ✅ (unit only) | ✅ |
| Handles tool calls | ✅ | ✅ |
| Handles parallel tool calls | ✅ | ✅ |
| Handles empty content | ✅ | ✅ |
| Handles large context | ✅ | ✅ |
| Handles provider error (500) | ✅ | ✅ |
| Handles rate limit (429) | ✅ | ⚠️ Returns 500 instead of 429 |
| Handles timeout (408) | ✅ | ⚠️ Returns 500 instead of 408 |
| **Models endpoint** | ❌ | — |
| **Auth/Unauthorized (401)** | ❌ | — |
| **E2E response stripping** | ❌ | — |

### Fixture Inventory

| Fixture | Exists? |
|---|:---:|
| `simple-chat.json` | ✅ |
| `streaming.json` | ✅ |
| `code-edit.json` | ✅ |
| `tool-call.json` | ✅ |
| `large-context.json` | ✅ |
| `model-list.json` | ❌ Missing |

### Critical Issues

1. **Rate limits return 500 instead of 429** — breaks Copilot retry logic
2. **Timeouts return 500 instead of 408** — breaks Copilot retry logic
3. **No `/v1/models` integration test**
4. **No auth integration test**
5. **`sanitize_stream_chunk()` is dead code** — streaming path builds chunks manually

---

## 8. Policy Engine & Safety Audit

**Score: 5.9/10**

### Policy Engine Assessment

**No unified `PolicyEngine` struct exists.** Policy evaluation is split across 3 independent subsystems:

| Subsystem | Location | What it evaluates |
|-----------|----------|-------------------|
| `brainiak-policy` crate | `crates/brainiak-policy/src/lib.rs` | MCP tool calls, file access, provider access |
| `ToolValidator` (gateway) | `tools/validation.rs` | Tool existence, schema, workspace, path, secrets, destructive, approval |
| Security redaction pipeline | `security/` | Secrets detection, redaction, vault, rehydration |

### Decision Coverage

| Required Decision | Present? | Notes |
|-------------------|:---:|-------|
| `ALLOW` | ✅ | Default audit event |
| `REDACT` | ✅ | Security redactor |
| `BLOCK` | ⚠️ | `Deny` variant covers this |
| `ASK_APPROVAL` | ⚠️ | `Ask` variant in `brainiak-core`, separate from gateway's `requires_approval` |
| `LOCAL_ONLY` | ❌ | Missing — no decision variant |
| `SUMMARIZE` | ❌ | Missing — no decision variant |

### Input Coverage

| Required Input | Used? |
|----------------|:---:|
| Content type | ❌ |
| File path | ✅ |
| Secret type | ✅ |
| Workspace | ✅ |
| Provider | ⚠️ (exists, not called) |
| Model | ❌ |
| Request mode | ❌ |
| Tool call | ✅ |
| Risk score | ❌ |
| User approval state | ⚠️ |

### Safety Defaults

| Default | Expected | Actual | Enforced? |
|---------|----------|--------|:---:|
| Bind address | `127.0.0.1` | `127.0.0.1` | ✅ |
| Raw prompt logging | `false` | `false` | ✅ |
| Raw response logging | `false` | `false` | ✅ |
| Secret storage | `memory_only` | `MemoryOnly` | ✅ |
| Remote providers redacted_only | `true` | ⚠️ Partial | ⚠️ Redactor exists but not wired to route handler |
| Destructive tools approval | `true` | `true` | ✅ |
| Dashboard localhost_only | `true` | `true` | ✅ |

### Critical Risks

| # | Risk | Severity |
|---|------|:---:|
| 1 | No unified PolicyEngine | HIGH |
| 2 | Missing `LOCAL_ONLY` and `SUMMARIZE` decisions | MEDIUM |
| 3 | No risk scoring system | HIGH |
| 4 | Redactor not wired to provider route | **CRITICAL** |
| 5 | `brainiak-policy` not integrated into gateway routing | **CRITICAL** |
| 6 | XOR encryption placeholder, not AES-256-GCM | HIGH |
| 7 | Audit log is memory-only | HIGH |
| 8 | No YAML policy configuration | MEDIUM |

---

## 9. Storage & Persistence Audit

**Score: 5.0/10**

### Required Stores Coverage

| Required Store | Exists? | Persistent? | Wired? |
|---|:---:|:---:|:---:|
| `telemetry` | ✅ | ✅ (SQLite) | ❌ TelemetryStore never instantiated |
| `policy_events` | ✅ (`policy_audit_log`) | ✅ (SQLite) | ❌ Logger is memory-only |
| `graph_nodes` | ✅ (`conversation_nodes`) | ✅ (SQLite) | ❌ Never called from runtime |
| `graph_edges` | ✅ (`conversation_edges`) | ✅ (SQLite) | ❌ Never called from runtime |
| `redaction_events` | ⚠️ (via `policy_audit_log`) | ✅ | ❌ |
| `requests` | ❌ | — | — |
| `responses` | ❌ | — | — |
| `provider_metrics` | ❌ | — | — |
| `model_benchmarks` | ❌ | — | — |
| `tool_events` | ❌ | — | — |

**4 of 10 required stores exist. 5 are completely missing. 1 is partial.**

### Key Findings

- **TelemetryStore never wired** — SQLite-backed adapter exists but `GatewayState` has no storage reference. All telemetry is lost on restart.
- **PolicyAuditLogger is memory-only** — Despite having a `policy_audit_log` table, the gateway's logger keeps events in a `Mutex<Vec>`.
- **No storage path configuration** — No env var, config key, or CLI arg for the DB path.
- **No data retention policies** — Tables grow unbounded.
- **Encrypted SQLite declared but not implemented** — `StoragePolicy::EncryptedSqlite` is an enum variant with a "not implemented" comment.
- 33 SQLite tables across 17 storage modules — comprehensive schema.
- Migration support via `add_column_if_not_exists` pattern.

---

## 10. Test Coverage & Quality Audit

**Score: 6.5/10**

### Test Count Summary

- **~204 total tests** across 43 modules with `#[cfg(test)]` + 3 integration test files
- **775 tests passing** across the full workspace (including other crates)

### Copilot Compatibility Test Coverage

| Scenario | Has Test? |
|---|:---:|
| Accepts Copilot request | ✅ |
| Normalizes request | ✅ |
| Doesn't panic on unknown fields | ✅ |
| Streams valid SSE | ✅ |
| Returns valid non-streaming | ✅ |
| Strips provider metadata | ✅ (unit only) |
| Handles provider error | ✅ |
| Handles timeout | ✅ (wrong status code) |
| Handles rate limit | ✅ (wrong status code) |
| Handles empty content | ✅ |
| Handles tool calls | ✅ |
| **Model list** | ❌ |

**11/12 scenarios tested.**

### Security Test Coverage

| Scenario | Has Test? |
|---|:---:|
| OpenAI key redacted | ✅ |
| Anthropic key redacted | ✅ |
| OpenRouter key redacted | ✅ |
| Umans key redacted | ❌ |
| GitHub token redacted | ✅ |
| JWT redacted | ✅ |
| Database URL redacted | ✅ |
| Private key blocked | ✅ |
| **.env content redacted** | ❌ |
| High-entropy secret detected | ✅ |
| False positive allowlist | ✅ |
| Invented placeholder rejected | ✅ |
| Cross-request placeholder rejected | ✅ |
| **Tool result secret redacted** | ❌ |
| **Telemetry no raw secret** | ❌ |

**12/16 scenarios tested.**

### Provider Adapter Test Coverage

| Provider | Tests | Coverage |
|---|---|---|
| Umans | 5/6 | websearch, reasoning_effort, model mapping, usage normalization, metadata extraction — missing: no metadata leak |
| OpenRouter | 2/5 | HTTP-Referer/X-Title, model served — missing: routing params, provider errors |
| Generic OpenAI | 4/4 | streaming, non-streaming, tool calls, usage normalization |

### Key Gaps

- **No full pipeline integration test** — all integration tests bypass `GatewayConfig` and test only the pass-through path
- **5 fixture files exist but are all unused** by any test
- **No E2E test proving redaction → provider → rehydration flow**
- **No test verifying telemetry is recorded**
- **No test verifying context is compiled**
- **No test verifying graph nodes are persisted**

---

## 11. Cross-Cutting Findings

### The #1 Problem: Orchestration Gap

Every audit agent independently arrived at the same conclusion:

> **The modules are well-designed but completely disconnected from the runtime.**

The `chat_completions.rs` handler is ~80 lines of procedural code that:
1. Validates the request
2. Converts to canonical format
3. Calls `PassThroughProvider` directly
4. Sanitizes the response (non-streaming only)
5. Returns

**13 of 20 pipeline steps are completely not wired.** The gateway is a library of high-quality parts waiting for someone to connect them.

### The #2 Problem: No `GatewayPipeline`

There is no central orchestrator. The chat handler should delegate to `pipeline.execute(request)` instead of inlining all logic. This is the single most impactful change needed.

### The #3 Problem: `GatewayState` is Incomplete

`GatewayState` has 3 fields:
- `provider_config` — ✅ used
- `gateway_config` — ❌ never read by chat handler
- `metrics_collector` — ❌ never called

It needs:
- `Storage` — for graph persistence and telemetry persistence
- `Redactor` + `Vault` + `Rehydrator` — for secret firewall
- `ContextCompiler` — for context compilation
- `ToolRegistry` + `ToolExecutor` — for tool runtime
- `ProviderRouter` + `HealthChecker` — for smart routing
- `PolicyEngine` — for policy decisions
- `PolicyAuditLogger` — for audit trail

### The #4 Problem: Streaming Path is Unsafe

The streaming path (`build_sse_stream`) receives raw text deltas from the provider and builds SSE chunks manually with:
- No sanitization (`sanitize_stream_chunk` exists but is dead code)
- No redaction
- No telemetry recording
- No TTFT calculation
- No tool call support

### The #5 Problem: Error Status Codes

Rate limits return 500 instead of 429. Timeouts return 500 instead of 408. This breaks Copilot's retry logic.

---

## 12. Consolidated Scorecard

| Area | Score | Key Gap |
|------|:---:|--------|
| Architecture | 8.5/10 | Good — no changes needed |
| Module Design | 8.0/10 | Good — modules are well-structured |
| Runtime Integration | 3.5/10 | 13/20 steps not wired |
| Security Model | 5.0/10 | 8/11 modules not wired into runtime |
| Provider Capability Layer | 5.5/10 | 5 adapters exist but none used; no trait |
| Context/Graph Engine | 2.0/10 | No `CompiledContext` struct; no `Storage` in state |
| Tool Runtime | 4.0/10 | No tool loop; executor is dead code |
| Telemetry & Observability | 4.2/10 | 4 fields missing; 24 fields never populated |
| Copilot Compatibility | 7.0/10 | Rate limit/timeout status codes wrong |
| Policy & Safety | 5.9/10 | No unified PolicyEngine; redactor not wired |
| Storage & Persistence | 5.0/10 | 5/10 stores missing; TelemetryStore not wired |
| Test Coverage | 6.5/10 | No pipeline E2E tests; fixtures unused |
| **Overall Gateway Readiness** | **4.7/10** | **Needs full pipeline integration** |

---

## 13. Top 10 Recommendations (Priority Order)

| # | Priority | Recommendation | Impact |
|---|----------|----------------|--------|
| 1 | 🔴 P0 | Create `GatewayPipeline` struct — the central orchestrator | Unblocks all other wiring |
| 2 | 🔴 P0 | Wire alias resolution + provider adapter selection into chat handler | Replaces PassThroughProvider |
| 3 | 🔴 P0 | Wire secret redaction before provider calls | Prevents secret exfiltration |
| 4 | 🔴 P0 | Wire telemetry recording into every request | Enables observability |
| 5 | 🟡 P1 | Wire streaming sanitizer + streaming telemetry | Fixes streaming safety gap |
| 6 | 🟡 P1 | Wire context compilation before provider calls | Enables deterministic context |
| 7 | 🟡 P1 | Wire conversation graph persistence | Enables cross-conversation retrieval |
| 8 | 🟡 P1 | Wire tool runtime + multi-turn tool loop | Enables server-side tool execution |
| 9 | 🟡 P1 | Fix rate limit (429) and timeout (408) status codes | Fixes Copilot retry logic |
| 10 | 🟢 P2 | Replace XOR encryption with real AES-256-GCM | Enables production secret storage |

---

## 14. Definition of Done for 10/10

The Brainiak Gateway will be considered production-ready when:

- [ ] `GatewayPipeline` orchestrates all 20 steps
- [ ] No chat completion request bypasses the pipeline
- [ ] `PassThroughProvider` is only allowed in explicit debug mode
- [ ] All provider calls go through redaction, adapter, sanitizer, and telemetry
- [ ] Secrets are redacted before provider calls and safely rehydrated after
- [ ] Every request creates a telemetry record with all 28+ fields populated
- [ ] TTFT and tokens/s are calculated for streaming requests
- [ ] Context is compiled deterministically under token budget
- [ ] Conversation graph nodes are persisted on every request
- [ ] Tool calls are validated and executed locally by Brainiak
- [ ] Smart routing selects providers based on task type, privacy, and health
- [ ] Fallback triggers on rate limits, 5xx, and timeouts
- [ ] Rate limits return 429, timeouts return 408
- [ ] Policy decisions are visible in audit logs
- [ ] Dashboard shows real model speed, cost, and routing decisions
- [ ] All Copilot fixtures pass end-to-end through the full pipeline
- [ ] Security tests prove no secret reaches any provider
- [ ] Encryption uses real AES-256-GCM
- [ ] Storage persists across restarts
- [ ] The service is runnable from a documented CLI command

---

## Appendix: Audit Agent Reports

| Agent | Focus Area | Score | Report Location |
|-------|-----------|:---:|-----------------|
| Agent 1 | Runtime Integration | 3.5/10 | Inline above |
| Agent 2 | Security & Secret Firewall | 5.0/10 | Inline above |
| Agent 3 | Provider Adapters | 5.5/10 | Inline above |
| Agent 4 | Context & Graph Engine | 2.0/10 | `docs/audit/external-audit/context-compiler-graph-engine-report.md` |
| Agent 5 | Tool Runtime | 4.0/10 | Inline above |
| Agent 6 | Telemetry & Observability | 4.2/10 | Inline above |
| Agent 7 | Copilot Compatibility | 7.0/10 | Inline above |
| Agent 8 | Policy Engine & Safety | 5.9/10 | Inline above |
| Agent 9 | Storage & Persistence | 5.0/10 | `docs/audit/external-audit/storage-persistence-audit-report.md` |
| Agent 10 | Test Coverage & Quality | 6.5/10 | `docs/audit/external-audit/brainiak_gateway_test_coverage_audit.md` |

---

*Audit conducted on 2026-06-20 using 10 parallel AI audit agents. All findings are based on static code analysis of the codebase as of Sprint 37 completion.*
