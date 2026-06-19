# Sprint 30: Local AI Gateway — Provider Adapters & Capabilities

> **Date:** 2026-06-19
> **Sprint:** 30
> **Theme:** Create provider adapter layer with per-provider capabilities, custom headers, and model aliases
> **Duration:** 2 weeks
> **Dependencies:** Sprint 29 (Minimum Compatible Gateway)
> **Status:** ✅ Complete
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P1 (§3.4, §3.5, §3.6, §3.7)
> **Completed:** 2026-06-19 — 135 tests passing (131 unit + 4 integration), clippy clean, workspace compiles

---

## 1. Executive Summary

With the gateway foundation in place, Sprint 30 creates the **provider adapter layer** that allows each provider (Umans, OpenRouter, OpenAI-compatible, Anthropic, local) to have its own capabilities, custom headers, and model parameters — features the Copilot BYOK interface cannot expose natively.

**Goal:** Copilot uses provider features that it cannot expose natively (custom headers, reasoning effort, websearch provider, model aliases).

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Provider adapter layer with capabilities | Each provider declares its features |
| G2 | `brainiak.providers.yaml` configuration | Providers configured via YAML, not code |
| G3 | Custom headers per provider/model | Umans websearch provider header works |
| G4 | Model aliases | Copilot sees simple model names, Brainiak resolves internally |

---

## 3. Technical Specification

### GW-3001: Provider Adapter Layer

**Priority:** P1 — HIGH
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/providers/mod.rs` — expand
- `crates/brainiak-gateway/src/providers/openai_compatible.rs` — NEW
- `crates/brainiak-gateway/src/providers/umans.rs` — NEW
- `crates/brainiak-gateway/src/providers/openrouter.rs` — NEW
- `crates/brainiak-gateway/src/providers/anthropic.rs` — NEW
- `crates/brainiak-gateway/src/providers/local.rs` — NEW

**Solution:** Each adapter defines:
```rust
ProviderCapabilities {
    supports_streaming,
    supports_tools,
    supports_json_schema,
    supports_reasoning_effort,
    supports_web_search,
    supports_prompt_cache,
    supports_provider_routing,
    supports_custom_headers,
}
```

Each adapter implements:
- `fn adapt_request(canonical: &CanonicalRequest) -> ProviderRequest`
- `fn parse_response(raw: ProviderResponse) -> CanonicalResponse`
- `fn capabilities() -> ProviderCapabilities`

**Acceptance:**
- [ ] 5 provider adapters created (openai_compatible, umans, openrouter, anthropic, local)
- [ ] Each adapter declares its capabilities
- [ ] Request adaptation converts canonical → provider-specific format
- [ ] Response parsing converts provider → canonical format
- [ ] Unit tests for each adapter

---

### GW-3002: Provider Configuration YAML

**Priority:** P1 — HIGH
**Story Points:** 5
**Owner:** Backend

**Files:**
- `brainiak.providers.yaml` — NEW (project root)
- `crates/brainiak-gateway/src/config.rs` — NEW

**Solution:** Create `brainiak.providers.yaml`:
```yaml
providers:
  umans:
    base_url: "https://..."
    api_key_env: "UMANS_API_KEY"
    default_headers:
      X-Umans-Websearch-Provider: "native"
    models:
      kimi-debugger:
        upstream_model: "..."
        reasoning_effort: "medium"
        websearch_provider: "native"
        max_completion_tokens: 12000
      kimi-research:
        upstream_model: "..."
        reasoning_effort: "high"
        websearch_provider: "exa"

  openrouter:
    base_url: "https://openrouter.ai/api/v1"
    api_key_env: "OPENROUTER_API_KEY"
    default_headers:
      HTTP-Referer: "http://localhost"
      X-Title: "Brainiak Gateway"
```

Config loader reads YAML, validates, and provides provider configs to the gateway.

**Acceptance:**
- [ ] YAML file created with at least 2 providers (umans, openrouter)
- [ ] Config loader parses and validates YAML
- [ ] API keys read from environment variables (never hardcoded)
- [ ] Provider configs accessible at runtime
- [ ] Missing config gives clear error message

---

### GW-3003: Custom Headers & Provider-Specific Options

**Priority:** P1 — HIGH
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/providers/umans.rs` — implement header injection
- `crates/brainiak-gateway/src/header_injector.rs` — NEW

**Solution:** Support headers and options not exposed by Copilot:
- `X-Umans-Websearch-Provider: native` / `exa`
- `reasoning_effort` parameter
- `thinking` parameter
- `cache_control` parameter
- OpenRouter routing headers
- Provider-specific timeout
- `max_completion_tokens` per model

**Important:** The Umans websearch header should only be injected when the request actually has a web search tool or when the model/task policy requires online search.

Flow:
```txt
task requires web
-> inject compatible web tool
-> set X-Umans-Websearch-Provider
-> call provider
```

**Acceptance:**
- [ ] Custom headers injected per provider/model config
- [ ] Umans websearch provider header works (native + exa)
- [ ] reasoning_effort parameter passed to provider
- [ ] max_completion_tokens per model enforced
- [ ] Websearch header only injected when web search is needed
- [ ] Unit tests for header injection logic

---

### GW-3004: Model Aliases

**Priority:** P1 — HIGH
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/aliases.rs` — NEW
- `crates/brainiak-gateway/src/routes/models.rs` — update to serve aliases

**Solution:** Copilot sees simple model names:
```txt
brainiak/home_app/debug
brainiak/home_app/research
brainiak/llm-worker/fast
brainiak/global/minimal
```

Brainiak resolves internally:
```txt
alias
-> workspace profile
-> provider
-> upstream model
-> context policy
-> tool policy
-> headers
```

**Acceptance:**
- [ ] Model aliases defined in config
- [ ] `GET /v1/models` returns alias names
- [ ] Alias resolution maps to provider + upstream model + config
- [ ] Unknown alias returns clear error
- [ ] Unit tests for alias resolution

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/providers/mod.rs` | Expand with adapter trait |
| `crates/brainiak-gateway/src/providers/openai_compatible.rs` | NEW — OpenAI adapter |
| `crates/brainiak-gateway/src/providers/umans.rs` | NEW — Umans adapter |
| `crates/brainiak-gateway/src/providers/openrouter.rs` | NEW — OpenRouter adapter |
| `crates/brainiak-gateway/src/providers/anthropic.rs` | NEW — Anthropic adapter |
| `crates/brainiak-gateway/src/providers/local.rs` | NEW — Local model adapter |
| `crates/brainiak-gateway/src/config.rs` | NEW — YAML config loader |
| `crates/brainiak-gateway/src/header_injector.rs` | NEW — Header injection logic |
| `crates/brainiak-gateway/src/aliases.rs` | NEW — Model alias resolver |
| `brainiak.providers.yaml` | NEW — Provider configuration |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3001: Provider adapter layer | 8 | Backend |
| GW-3002: Provider config YAML | 5 | Backend |
| GW-3003: Custom headers & options | 5 | Backend |
| GW-3004: Model aliases | 5 | Backend |
| **Total** | **23** | — |

## 6. Expected Outcome

```txt
Copilot uses features that it cannot expose natively.
Custom headers, reasoning effort, websearch provider all work.
```
