# Brainiak Local AI Gateway - 10/10 Readiness Report

## Executive Summary

The Brainiak project has made strong architectural progress toward becoming a real local AI gateway between GitHub Copilot BYOK and external providers such as Umans.ai, OpenRouter, OpenAI-compatible APIs, Anthropic-compatible APIs, and local models.

The current codebase already contains many of the right modules: `brainiak-gateway`, canonical request/response types, provider configuration and adapters, response sanitizer, secret scanner/redactor/vault/rehydrator, context compiler modules, skill loader, rule compiler, budget manager, conversation graph models, deterministic retrieval/scoring, tool runtime skeleton, and telemetry/metrics models.

The main gap is no longer architecture. The main gap is orchestration: these modules need to be connected into the real `/v1/chat/completions` request path.

Current estimated score:

| Area | Score |
|---|---:|
| Architecture | 8.5/10 |
| Module design | 8.0/10 |
| Security model | 8.5/10 |
| Provider capability layer | 7.0/10 |
| Context/graph engine | 7.5/10 |
| Runtime integration | 4.0/10 |
| Real Copilot BYOK readiness | 4.5/10 |

Target: reach 9/10+ in runtime integration, Copilot compatibility, security, provider flexibility, observability, and real-world usability.

---

## 1. Target Architecture

The final Brainiak Gateway should behave as follows:

```txt
GitHub Copilot BYOK
  -> Brainiak Local AI Gateway
      -> normalize request
      -> resolve model alias
      -> resolve provider
      -> resolve workspace/project
      -> redact secrets and sensitive data
      -> classify task
      -> compile deterministic context
      -> select rules, skills and tools
      -> inject provider-specific headers and params
      -> call upstream provider
      -> execute validated tool calls if needed
      -> capture telemetry
      -> sanitize provider response
      -> safely rehydrate placeholders
      -> save conversation graph nodes
      -> return strict Copilot-compatible response
```

The provider should never receive raw secrets, raw `.env` content, private keys, unrestricted terminal output, unrestricted file contents, direct access to local tools, unbounded conversation history, internal telemetry, or provider routing metadata.

The Copilot response should receive only strict OpenAI-compatible response fields. It should not receive Brainiak telemetry, provider-specific metadata, debug traces, raw routing events, or non-standard SSE chunks.

---

## 2. Main Current Issue

The current system appears to have many correct modules, but the active runtime still needs to become a single end-to-end gateway pipeline.

The current flow is still too close to:

```txt
validate request
-> convert to canonical
-> pass-through provider
-> sanitize response
-> return
```

The required production flow is:

```txt
validate request
-> normalize
-> resolve alias/provider/workspace
-> redact request/context/tool results
-> compile context
-> select tools
-> adapt provider request
-> inject headers
-> call provider
-> execute tool loop if needed
-> record metrics
-> sanitize response
-> rehydrate safely
-> persist graph
-> return Copilot-compatible response
```

Until this is connected, the project is a strong framework but not yet a real local AI gateway.

---

## 3. P0 - Make `brainiak-gateway` Actually Runnable

### Problem

`brainiak-gateway` exists, but it must be exposed as a first-class local service.

### Required Changes

Add one of these runtime interfaces:

```txt
brainiak gateway --addr 127.0.0.1:7748 --config brainiak.providers.yaml
```

or:

```txt
cargo run -p brainiak-gateway -- serve --addr 127.0.0.1:7748
```

### Requirements

- Bind to `127.0.0.1` by default.
- Never bind to `0.0.0.0` unless explicitly configured.
- Load provider config from `brainiak.providers.yaml`.
- Load project/profile config from `brainiak.profiles.yaml`.
- Expose `GET /health`, `GET /v1/models`, `POST /v1/chat/completions`, and internal metrics endpoints.
- Support graceful shutdown.
- Print startup logs with bind address, loaded providers, aliases, projects, policy mode, and storage location.

### Acceptance Criteria

```txt
GitHub Copilot BYOK can point to http://127.0.0.1:7748/v1.
Copilot can list models.
Copilot can send chat completion requests.
Brainiak forwards to the configured provider.
Copilot receives valid streaming and non-streaming responses.
```

---

## 4. P1 - Replace Pass-Through With `GatewayPipeline`

### Problem

The real endpoint must not call a provider directly before policy, redaction, context selection, provider adaptation, telemetry, and sanitization.

### Required Change

Create a central orchestrator:

```rust
pub struct GatewayPipeline {
    config: GatewayConfig,
    alias_resolver: AliasResolver,
    workspace_resolver: WorkspaceResolver,
    policy_engine: PolicyEngine,
    redactor: Redactor,
    context_compiler: ContextCompiler,
    provider_router: ProviderRouter,
    tool_runtime: ToolRuntime,
    sanitizer: ResponseSanitizer,
    rehydrator: Rehydrator,
    telemetry: MetricsCollector,
    graph_store: ConversationGraphStore,
}
```

### Required Pipeline Order

```txt
1. Accept raw OpenAI-compatible request.
2. Assign request_id and trace_id.
3. Parse into canonical request.
4. Resolve model alias.
5. Resolve provider and upstream model.
6. Resolve workspace/project/profile.
7. Classify task type.
8. Run policy precheck.
9. Redact secrets and sensitive data.
10. Compile context under token budget.
11. Select allowed tool profile.
12. Build provider request.
13. Inject provider-specific headers and parameters.
14. Call upstream provider.
15. Run validated server-side tool loop if tool calls occur.
16. Capture telemetry.
17. Sanitize provider response.
18. Safely rehydrate authorized placeholders.
19. Persist conversation graph nodes.
20. Return strict Copilot-compatible response.
```

### Acceptance Criteria

```txt
No chat completion request bypasses GatewayPipeline.
PassThroughProvider is only allowed in explicit debug mode.
All provider calls go through redaction, adapter, sanitizer and telemetry.
```

---

## 5. P2 - Implement Full Provider Alias Resolution

### Problem

Aliases must be used in the real request path, not only in model listing.

### Required Behavior

When Copilot sends:

```txt
model: brainiak/home_app/debug
```

Brainiak should resolve:

```txt
workspace: home_app
provider: umans
upstream_model: provider-specific model id
reasoning_effort: medium
websearch_provider: native
tool_profile: troubleshooting
context_profile: default
policy_profile: remote_redacted
```

### Suggested Type

```rust
pub struct ResolvedModelRoute {
    pub requested_model: String,
    pub workspace_id: String,
    pub provider_id: String,
    pub upstream_model: String,
    pub provider_headers: HeaderMap,
    pub provider_params: ProviderParams,
    pub tool_profile: String,
    pub context_profile: String,
    pub policy_profile: String,
}
```

### Acceptance Criteria

```txt
/v1/models returns Brainiak aliases.
Every listed alias is usable from Copilot.
Each alias maps to provider, upstream model, workspace, policy, context and tool profiles.
The chat handler never calls providers without alias/provider resolution.
```

---

## 6. P3 - Complete Provider Adapter Layer

### Problem

Provider-specific behavior must be isolated in provider adapters.

### Required Trait

```rust
#[async_trait]
pub trait ProviderAdapter {
    fn id(&self) -> &str;
    fn capabilities(&self) -> ProviderCapabilities;

    fn build_request(
        &self,
        canonical: &BrainiakCanonicalRequest,
        route: &ResolvedModelRoute,
        context: &CompiledContext,
    ) -> Result<ProviderRequest>;

    async fn send(&self, request: ProviderRequest) -> Result<ProviderRawResponse>;

    fn normalize_response(
        &self,
        raw: ProviderRawResponse,
    ) -> Result<BrainiakCanonicalResponse>;

    fn extract_telemetry(&self, raw: &ProviderRawResponse) -> ProviderTelemetry;
}
```

### Umans Adapter Requirements

The Umans adapter should support:

- custom base URL;
- model alias mapping;
- `reasoning_effort`;
- `max_completion_tokens`;
- `X-Umans-Websearch-Provider`;
- provider-specific usage extraction;
- provider-specific metadata extraction;
- strict response normalization.

### Web Search Rule

Only inject:

```txt
X-Umans-Websearch-Provider: native
```

or:

```txt
X-Umans-Websearch-Provider: exa
```

when web search is actually needed by task classification, selected skill/tool, or explicit model alias policy.

### Acceptance Criteria

```txt
Provider-specific headers are applied by adapters, not route handlers.
Provider extras are saved locally, not returned to Copilot.
Umans websearch provider can be controlled per alias or task.
```

---

## 7. P4 - Integrate Secret Firewall Into Real Request Flow

### Problem

Secret scanner/redactor/vault/rehydrator modules must run on every provider-bound surface.

### Required Surfaces

Redact:

- user messages;
- system messages;
- injected context;
- selected skill content;
- loaded file snippets;
- terminal output;
- tool arguments;
- tool results;
- conversation history nodes;
- graph retrieved nodes;
- debug logs;
- provider-bound payloads.

### Placeholder Rules

Use opaque placeholders:

```txt
<SECRET_REF:req_42:item_3>
```

Use HMAC-SHA256 only for local fingerprints if needed. Never send raw hashes of secrets to providers.

### Rehydration Rules

Only rehydrate if:

```txt
placeholder exists in request-local vault
placeholder was generated by this request/session
policy allows response rehydration
placeholder appears in an allowed output location
```

Never rehydrate model-invented placeholders.

### Acceptance Criteria

```txt
A prompt containing OpenAI/GitHub/Umans/API secrets reaches provider only with placeholders.
Provider never receives raw secrets.
Brainiak can safely rehydrate placeholders in final local response when policy allows.
Invented placeholders are rejected.
```

---

## 8. P5 - Add Explicit Policy Engine Decisions

### Required Decisions

```txt
ALLOW
REDACT
BLOCK
ASK_APPROVAL
LOCAL_ONLY
SUMMARIZE
```

### Policy Inputs

```txt
content type
file path
secret type
workspace
provider
model
request mode
tool call
risk score
user approval state
```

### Example Policies

```yaml
policies:
  secrets:
    default: redact
    private_keys: block
    env_files: redact
    database_urls: redact

  providers:
    remote:
      allow_redacted: true
      allow_raw_secrets: false
    local:
      allow_sensitive_context: true

  tools:
    delete_file:
      action: ask_approval
    read_env:
      action: redact
    deploy:
      action: ask_approval
```

### Acceptance Criteria

```txt
Policy decisions are visible in audit logs.
Blocked requests never reach providers.
Destructive tool calls require approval.
Raw secrets cannot be sent to remote providers by default.
```

---

## 9. P6 - Integrate Telemetry Into Every Request

### Required Metrics

Per request:

```txt
request_id
conversation_id
workspace_id
provider
model_requested
model_served
status_code
streaming
ttft_ms
total_latency_ms
input_tokens
output_tokens
reasoning_tokens
cached_input_tokens
cache_write_tokens
tokens_per_second
retry_count
rate_limit_count
error_type
websearch_provider
websearch_used
context_tokens_injected
skills_injected
tools_injected
secrets_detected
secrets_redacted
placeholders_rehydrated
policy_decision
```

### Streaming Metrics

Calculate:

```txt
ttft_ms = first_chunk_time - request_start_time
tokens_per_second = output_tokens / generation_duration
```

### Acceptance Criteria

```txt
Every request creates a telemetry record.
Dashboard shows real model speed.
Provider metadata is stored locally.
Copilot never receives telemetry metadata.
```

---

## 10. P7 - Harden Response Sanitizer for Streaming and Non-Streaming

### Non-Streaming Allowlist

Allow only OpenAI-compatible fields such as:

```txt
id
object
created
model
choices
usage
system_fingerprint if accepted
```

Remove:

```txt
provider_metadata
routing_info
latency_ms
tokens_per_second
raw_headers
debug_trace
search_events
warnings outside schema
custom usage extensions not accepted by Copilot
```

### Streaming Allowlist

Only emit:

```txt
data: {OpenAI-compatible chunk}
data: [DONE]
```

Never emit metrics, traces, provider metadata, routing events or custom chunk types in the Copilot stream.

### Acceptance Criteria

```txt
Provider can return arbitrary extra fields.
Brainiak stores extras locally.
Copilot receives only strict compatible output.
Streaming never breaks because of custom chunks.
```

---

## 11. P8 - Integrate Context Compiler

### Required Inputs

```txt
workspace_id
task_type
current request
selected model alias
project profile
policy profile
conversation graph candidates
budget profile
```

### Required Output

```rust
pub struct CompiledContext {
    pub system_additions: Vec<String>,
    pub project_rules: Vec<String>,
    pub selected_skills: Vec<SelectedSkill>,
    pub selected_tools: Vec<ToolSpec>,
    pub memory_nodes: Vec<GraphNode>,
    pub file_snippets: Vec<FileSnippet>,
    pub prior_decisions: Vec<DecisionNode>,
    pub total_token_estimate: usize,
    pub discarded_items: Vec<DiscardedContextItem>,
}
```

### Acceptance Criteria

```txt
Copilot can run with clean config and no giant native skill registry.
Brainiak injects only selected skills/rules/context.
Context never exceeds configured budget.
Discard decisions are explainable.
```

---

## 12. P9 - Move Skills Out of Copilot Native Discovery

### Problem

If Copilot sees hundreds of native skills, the first request remains huge.

### Required Change

Move skill discovery into Brainiak-controlled storage:

```txt
~/.brainiak/skills/
  index.json
  frontend-patterns/SKILL.md
  backend-patterns/SKILL.md
  debugger/SKILL.md
  security-review/SKILL.md
```

Copilot should have minimal or no global instructions, custom agents or native skills. Brainiak should handle skill selection, loading, summarization and injection.

### Skill Index Example

```json
{
  "name": "debugger",
  "description": "Systematic debugging workflow",
  "tags": ["debug", "logs", "tests"],
  "path": "...",
  "budget_tokens": 1200,
  "priority": 90,
  "projects": ["*"],
  "triggers": ["error", "failing test", "runtime bug"]
}
```

### Acceptance Criteria

```txt
Copilot first payload becomes small.
Brainiak loads only selected skills.
No skill content is loaded unless selected.
No complete skill registry is sent to provider.
```

---

## 13. P10 - Complete Conversation Graph Runtime

### Required Runtime Events

On every request create nodes for:

```txt
UserRequest
SanitizedPrompt
ContextCompilation
ProviderCall
AssistantResponse
PolicyEvent
ToolCall
ToolResult
Decision
Error
TestResult
```

### Required Edges

```txt
part_of_conversation
belongs_to_project
mentions_file
mentions_symbol
uses_skill
uses_tool
resolved_by
contradicts
supersedes
validated_by
derived_from
```

### Acceptance Criteria

```txt
Long conversations no longer require sending full history.
Relevant nodes from previous conversations can be retrieved.
Old or contradicted context receives penalty.
Pinned architectural decisions remain available.
```

---

## 14. P11 - Implement Tool Runtime End-to-End

### Required Flow

```txt
Provider returns tool call
-> parse tool call
-> validate tool exists
-> validate args schema
-> validate workspace boundary
-> apply policy
-> ask approval if required
-> execute locally
-> redact tool result
-> send tool result back to provider
-> continue loop
```

### Default Restrictions

```txt
no write outside workspace
no shell command without policy check
no raw .env exfiltration
no reading private keys raw
no git push without approval
no deployment without approval
no deletion without approval
```

### Acceptance Criteria

```txt
Model can request tools.
Brainiak validates and executes tools.
Provider never directly controls local filesystem.
Tool results are redacted before going back to provider.
```

---

## 15. P12 - Add Copilot Compatibility Test Suite

### Required Fixtures

Capture real Copilot payloads:

```txt
fixtures/copilot/simple-chat.json
fixtures/copilot/streaming-chat.json
fixtures/copilot/code-edit-request.json
fixtures/copilot/tool-call-request.json
fixtures/copilot/large-context-request.json
fixtures/copilot/model-list.json
```

### Required Tests

```txt
accepts Copilot request
normalizes request
does not panic on unknown fields
streams valid SSE
returns valid non-streaming response
strips invalid provider metadata
handles provider error
handles timeout
handles rate limit
handles empty assistant content
handles tool calls
```

### Acceptance Criteria

```txt
All captured Copilot fixtures pass.
Invalid provider responses are normalized or safely failed.
No custom Brainiak metadata reaches Copilot.
```

---

## 16. P13 - Add Security Test Suite

### Required Tests

```txt
OpenAI key redacted
Anthropic key redacted
Umans key redacted
OpenRouter key redacted
GitHub token redacted
JWT redacted
database URL redacted
private key blocked
.env content redacted
high-entropy secret detected
false positive allowlist works
invented placeholder not rehydrated
cross-request placeholder not rehydrated
tool result secret redacted
telemetry does not store raw secret
```

### Acceptance Criteria

```txt
No known secret pattern reaches provider.
No raw secret appears in telemetry by default.
Rehydration is request-local and policy-controlled.
```

---

## 17. P14 - Add Provider Adapter Tests

### Umans Tests

```txt
injects X-Umans-Websearch-Provider only when required
sets reasoning_effort correctly
maps upstream model correctly
normalizes usage
extracts provider metadata locally
does not leak metadata to Copilot
```

### OpenRouter Tests

```txt
sets HTTP-Referer and X-Title when configured
supports routing params
normalizes model served
handles provider errors
```

### Generic OpenAI-Compatible Tests

```txt
supports streaming
supports non-streaming
supports tool calls
supports usage normalization
```

---

## 18. P15 - Add Operational Dashboard

### Required Views

```txt
/model-stats
/provider-stats
/request-log
/redaction-events
/context-events
/tool-events
/errors
/routing-decisions
```

### Useful Metrics

```txt
p50 latency
p95 latency
TTFT
tokens/s
error rate
rate limit rate
average input tokens
average output tokens
average context injected
cost estimate
secrets redacted
websearch usage
fallback count
```

### Acceptance Criteria

```txt
User can compare models by real local usage.
User can see which provider is fastest.
User can see if secrets were redacted.
User can see why a model/provider was selected.
```

---

## 19. P16 - Add Smart Routing and Fallback

### Routing Inputs

```txt
task_type
privacy_level
required_context
requires_web
requires_tools
requires_json_schema
latency_target
cost_target
provider_health
recent_error_rate
recent_tokens_per_second
```

### Fallback Example

```yaml
fallbacks:
  umans-kimi-debug:
    on_rate_limit: openrouter-kimi
    on_5xx: openrouter-deepseek
    on_timeout: local-small-summary
```

### Acceptance Criteria

```txt
Gateway can fallback on rate limits/timeouts.
Fallback decisions are logged.
User can inspect fallback reason in dashboard, not Copilot response.
```

---

## 20. P17 - Harden Storage

### Required Tables or Stores

```txt
requests
responses
telemetry
policy_events
graph_nodes
graph_edges
provider_metrics
model_benchmarks
redaction_events
tool_events
```

### Sensitive Data Defaults

```txt
secret mappings: memory-only
raw prompt logging: disabled
raw provider response logging: disabled
encrypted storage: optional
```

### Acceptance Criteria

```txt
Restart preserves telemetry and graph nodes.
Secrets do not persist unless explicitly allowed.
Storage schema supports migrations.
```

---

## 21. P18 - Production Safety Defaults

### Required Defaults

```txt
bind: 127.0.0.1
raw prompt logging: false
raw provider response logging: false
secret storage: memory_only
remote providers: redacted_only
destructive tools: approval_required
dashboard: localhost_only
```

### Acceptance Criteria

```txt
Default install is safe.
Unsafe modes require explicit config.
Config clearly warns about risk.
```

---

## 22. Final Target Scorecard

| Area | 10/10 Requirement |
|---|---|
| Runtime | Gateway runs as a real local service and Copilot can use it directly. |
| Compatibility | OpenAI-compatible schema is strictly preserved for Copilot. |
| Providers | Provider adapters fully control headers, params, metadata and normalization. |
| Security | Secrets are redacted before provider calls and safely rehydrated only when allowed. |
| Context | Brainiak selects context, skills and rules deterministically under budget. |
| Graph | Conversation history is persisted and retrieved as relevant graph nodes. |
| Tools | Provider tool calls are validated and executed locally by Brainiak. |
| Telemetry | Every request records latency, TTFT, tokens/s, usage, errors and redactions. |
| Dashboard | User can inspect performance, cost, routing, redactions and context decisions. |
| Tests | Copilot fixtures, provider fixtures and security fixtures pass consistently. |
| Safety | Defaults protect local secrets and bind only to localhost. |

---

## 23. Recommended Execution Order

```txt
1. Make brainiak-gateway runnable from CLI/bin.
2. Replace pass-through chat handler with GatewayPipeline.
3. Wire model alias resolution into chat completions.
4. Wire provider adapters and header injection into real calls.
5. Wire secret redaction before provider calls.
6. Wire sanitizer + safe rehydration after provider responses.
7. Wire telemetry recording into every request.
8. Add Copilot compatibility fixtures and tests.
9. Add security redaction tests.
10. Integrate context compiler.
11. Move skills into Brainiak-controlled skill library.
12. Integrate conversation graph persistence/retrieval.
13. Integrate tool runtime/tool loop.
14. Build dashboard metrics.
15. Add smart routing and fallback.
16. Harden storage and production defaults.
```

Do not prioritize new features before steps 1-9 are complete.

---

## 24. Definition of Ready for Real Use

The Brainiak Gateway can be considered ready for real Copilot BYOK use when:

```txt
- Copilot can use it as the configured BYOK endpoint.
- Streaming and non-streaming both work.
- Provider-specific headers and options work.
- Provider metadata does not break Copilot.
- Secrets are redacted before leaving the machine.
- Redacted placeholders are safely rehydrated locally.
- Every request is measured.
- Errors are normalized.
- Context injection is deterministic and budgeted.
- There are tests using real captured Copilot payloads.
- The service is runnable from a documented CLI command.
```

Before that point, it should be treated as a development prototype.

---

## 25. Main Warning

The current project already has enough modules. The biggest risk is continuing to add more abstractions instead of integrating the real request pipeline.

The next implementation phase should be focused on one vertical slice:

```txt
One real Copilot request
-> through the full Brainiak pipeline
-> to one real provider
-> back to Copilot without breaking
-> with telemetry
-> with redaction
-> with sanitized response
```

Once that works, graph retrieval, tool runtime, dashboard and smart routing can be layered safely.

---

## 26. Final Recommendation

Aim for a first production-quality vertical slice:

```txt
Copilot
-> Brainiak Gateway
-> Umans adapter
-> secret redaction
-> provider-specific headers
-> response sanitizer
-> telemetry
-> Copilot response
```

This proves the core value:

```txt
Brainiak controls what goes out.
Brainiak controls how providers are called.
Brainiak controls what comes back.
Copilot remains stable.
User gets security, compatibility and observability.
```
