# Brainiak Local AI Gateway - Implementation Plan

## 1. Objetivo

Transformar o Brainiak num **Local AI Gateway** compatível com OpenAI API, capaz de servir como camada intermediária entre o GitHub Copilot BYOK e providers externos como Umans.ai, OpenRouter, OpenAI-compatible APIs, Anthropic-compatible adapters e modelos locais.

O objetivo é que o Copilot envie um request limpo e mínimo, enquanto o Brainiak faz localmente:

- enriquecimento seletivo de contexto;
- seleção determinística de rules, skills e tools;
- redaction de secrets e PII;
- policy control;
- roteamento por provider/modelo;
- injeção de headers e parâmetros não suportados pelo Copilot;
- execução controlada de tools locais;
- compactação e recuperação de histórico por grafo;
- monitorização de velocidade, custo, consumo e qualidade;
- normalização da resposta antes de devolver ao Copilot.

Fluxo desejado:

```txt
GitHub Copilot BYOK
  -> Brainiak Local Gateway
      -> normalize request
      -> detect workspace/project
      -> redact secrets
      -> retrieve graph context
      -> select rules/skills/tools
      -> inject provider-specific headers/options
      -> call provider
      -> capture telemetry
      -> normalize response
      -> rehydrate safe placeholders
      -> save conversation graph
  -> Copilot-compatible response
```

## 2. Princípio arquitetural

O Brainiak deve tornar-se a camada de controlo. O Copilot deve ser apenas a interface/cliente IDE.

```txt
Copilot limpo
Brainiak inteligente
Provider final simples
```

O provider nunca deve receber acesso direto a dados locais, ficheiros, secrets ou tools. O provider apenas recebe prompts redigidos e tool schemas permitidas. Qualquer tool call deve ser validada e executada pelo Brainiak.

## 3. Prioridades de implementação

## P0 - Fundação obrigatória

### 3.1 Criar OpenAI-compatible Gateway local

**Objetivo:** expor endpoints compatíveis com o que o Copilot BYOK espera.

Criar novo crate ou módulo:

```txt
crates/brainiak-gateway/
```

ou, alternativamente:

```txt
crates/brainiak-api/src/gateway/
```

Recomendação: criar um crate separado para evitar poluir a API atual.

Endpoints mínimos:

```txt
GET  /v1/models
POST /v1/chat/completions
POST /v1/embeddings          opcional
GET  /health
GET  /metrics                local/internal only
```

Requisitos:

- aceitar payloads OpenAI-compatible;
- suportar `stream: true`;
- suportar SSE corretamente;
- suportar non-streaming;
- aceitar `tools`, `tool_choice`, `response_format`, `temperature`, `max_tokens`, `max_completion_tokens`;
- não quebrar se o Copilot enviar campos desconhecidos;
- preservar compatibilidade estrita na resposta final.

Critério de validação:

```txt
Copilot consegue usar Brainiak como endpoint BYOK sem erro.
Copilot recebe resposta válida em streaming e non-streaming.
Nenhum campo extra quebra o chat.
```

---

### 3.2 Criar camada canónica interna

**Objetivo:** não deixar cada provider contaminar o core.

Criar tipos internos:

```rust
BrainiakCanonicalRequest
BrainiakCanonicalMessage
BrainiakCanonicalTool
BrainiakCanonicalResponse
BrainiakProviderResult
BrainiakTelemetry
BrainiakPolicyEvent
```

Fluxo:

```txt
Copilot OpenAI Request
-> BrainiakCanonicalRequest
-> ProviderAdapterRequest
-> ProviderResponse
-> BrainiakCanonicalResponse
-> Copilot OpenAI Response
```

A resposta ao Copilot deve ser sempre estritamente compatível com OpenAI Chat Completions.

Guardar internamente dados extras como:

- latency;
- TTFT;
- tokens/s;
- provider metadata;
- raw headers;
- routing info;
- websearch provider;
- reasoning tokens;
- retries;
- rate limits;
- cache usage;
- redaction events.

Nunca enviar estes dados ao Copilot, exceto campos OpenAI-compatible.

---

### 3.3 Criar response sanitizer obrigatório

**Objetivo:** impedir que dados extras de providers quebrem o Copilot.

Todo response provider deve passar por:

```txt
parse raw response
extract telemetry
normalize usage
strip provider extras
validate OpenAI schema
return to Copilot
```

Campos permitidos ao Copilot:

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

Para streaming, só enviar chunks compatíveis:

```txt
data: {"id":"...","object":"chat.completion.chunk","choices":[...]}
data: [DONE]
```

Nunca enviar em SSE:

```txt
metrics
debug traces
provider_metadata
routing events
search results raw
warnings fora do schema
```

Critério de validação:

```txt
Provider pode devolver metadata extra.
Brainiak salva localmente.
Copilot recebe apenas schema compatível.
Chat não quebra.
```

---

## P1 - Provider adapters e capabilities

### 3.4 Criar Provider Adapter Layer

**Objetivo:** permitir que cada provider tenha opções próprias sem depender das limitações do Copilot.

Criar módulos:

```txt
providers/
  openai_compatible.rs
  umans.rs
  openrouter.rs
  anthropic.rs
  local.rs
```

Cada adapter deve definir:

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

---

### 3.5 Criar configuração de providers/modelos

Criar ficheiro:

```txt
brainiak.providers.yaml
```

Exemplo:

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

---

### 3.6 Suportar headers e opções não expostas pelo Copilot

**Objetivo:** completar requests para providers.

Casos de uso:

- `X-Umans-Websearch-Provider: native`;
- `X-Umans-Websearch-Provider: exa`;
- `reasoning_effort`;
- `thinking`;
- `cache_control`;
- OpenRouter routing;
- provider-specific timeout;
- model fallback;
- structured output;
- max completion tokens por modelo.

Importante:

O header de websearch da Umans só deve ser usado quando o request realmente tiver web search tool ou quando a política do modelo/task exigir search online.

Fluxo:

```txt
task requires web
-> inject compatible web tool
-> set X-Umans-Websearch-Provider
-> call provider
```

---

### 3.7 Criar model aliases

O Copilot poderia ver modelos simples:

```txt
brainiak/home_app/debug
brainiak/home_app/research
brainiak/llm-worker/fast
brainiak/global/minimal
```

O Brainiak resolve internamente:

```txt
alias
-> workspace profile
-> provider
-> upstream model
-> context policy
-> tool policy
-> headers
```

Critério:

```txt
O usuário escolhe um modelo Brainiak no Copilot.
O Brainiak sabe qual provider/model/config usar.
```

---

## P2 - Policy engine e secret firewall

### 3.8 Criar Policy Engine

**Objetivo:** controlar deterministicamente o que pode sair do ambiente local.

Criar módulo/crate:

```txt
brainiak-policy
```

ou expandir policy existente se já houver.

Ações possíveis:

```txt
ALLOW
REDACT
BLOCK
ASK_APPROVAL
LOCAL_ONLY
SUMMARIZE
```

Políticas por superfície:

```txt
user messages
system messages
injected context
file snippets
terminal output
tool args
tool results
conversation history
memory nodes
logs
provider response
```

---

### 3.9 Criar Secret Scanner

Detectar:

- API keys;
- OpenAI/Anthropic/OpenRouter/Umans keys;
- GitHub tokens;
- JWT;
- private keys;
- `.env`;
- database URLs;
- OAuth secrets;
- cloud credentials;
- cookies/session tokens;
- passwords;
- SSH keys;
- access tokens;
- Supabase keys;
- Stripe keys;
- Vercel tokens;
- Cloudflare tokens.

Implementar com:

- regex patterns;
- entropy detection;
- provider-specific detectors;
- allowlist/false positive suppression;
- file path context;
- semantic labels.

---

### 3.10 Redaction com placeholders seguros

Não usar hash simples.

Usar:

```txt
<SECRET_REF:req_42:item_3>
```

Mapping local:

```txt
placeholder_id -> original_secret
scope -> request/session/project
policy -> rehydrate_allowed?
```

Opções de armazenamento:

```txt
memory_only      preferido para secrets sensíveis
encrypted_sqlite opcional
never_store      para private keys completas
```

Se for necessário fingerprint:

```txt
HMAC-SHA256(secret, local_machine_key)
```

Nunca SHA-256 puro.

---

### 3.11 Rehidratação segura

Nunca fazer replace global cego.

Regras:

```txt
Só rehidratar placeholders que existiam no prompt sanitizado.
Só rehidratar se policy permitir.
Só rehidratar na resposta final local.
Nunca enviar secret rehidratado ao provider.
Nunca salvar secret rehidratado em telemetry raw.
```

Risco a evitar:

```txt
Modelo inventa <SECRET_REF:github_token>
Brainiak substitui por secret real
```

Mitigação:

```txt
placeholder must exist in request_secret_map
placeholder must match exact generated ID
placeholder must be authorized for response rehydration
```

---

### 3.12 Policy audit log

Guardar localmente:

```txt
request_id
timestamp
workspace_id
provider
model
secrets_detected
secrets_redacted
pii_detected
blocked_items
rehydrated_items
policy_decision
reason
```

Nunca guardar o secret em claro por padrão.

---

## P3 - Context compiler determinístico

### 3.13 Criar Workspace Resolver

O gateway precisa saber qual projeto está ativo.

Opções:

1. modelo/alias por workspace;
2. endpoint por workspace;
3. header custom se possível;
4. estado local atualizado por extensão/MCP;
5. inferência por paths no prompt como fallback.

Recomendação inicial:

```txt
model alias = brainiak/{workspace}/profile
```

Exemplo:

```txt
brainiak/home_app/debug
brainiak/llm-worker/debug
brainiak/brainiak/research
```

---

### 3.14 Criar Project Profile

Criar:

```txt
brainiak.profiles.yaml
```

Por projeto:

```yaml
projects:
  home_app:
    root: "C:/Users/mafsc/Documents/Projects/home_app"
    stack:
      - nextjs
      - turborepo
      - convex
    rules:
      - AGENTS.md
      - .github/copilot-instructions.md
    skills:
      include:
        - search-first
        - frontend-patterns
        - backend-patterns
        - tdd-workflow
        - security-review
      exclude:
        - ckm-*
        - pdf
        - docx
        - pptx
        - xlsx
    tools:
      profile: "web-dev"
```

---

### 3.15 Criar Skill Library externa ao Copilot

Mover a lógica de skills para Brainiak.

Estrutura:

```txt
~/.brainiak/skills/
  index.json
  search-first/SKILL.md
  frontend-patterns/SKILL.md
  backend-patterns/SKILL.md
```

O Copilot fica sem registry gigante.

O Brainiak faz:

```txt
task classification
-> select skills
-> load only selected SKILL.md
-> inject compact skill content
```

Skill index:

```json
{
  "name": "frontend-patterns",
  "description": "Project-specific frontend patterns",
  "tags": ["react", "nextjs", "ui"],
  "path": "...",
  "budget_tokens": 1200,
  "priority": 80
}
```

---

### 3.16 Criar Rule Compiler

Selecionar e compactar:

- global Brainiak rules;
- repo `AGENTS.md`;
- provider policy;
- selected skills;
- current task instructions;
- tool rules.

A saída deve ser curta:

```txt
System base
Project rules summary
Selected skills
Tool policy
Relevant context
Current request
```

Não injetar tudo.

---

### 3.17 Criar Context Budget Manager

Todo request deve ter budget.

Exemplo:

```yaml
budgets:
  minimal:
    max_context_tokens: 12000
    max_rules_tokens: 1500
    max_skills_tokens: 2000
    max_memory_tokens: 2500
    max_files_tokens: 4000

  deep_debug:
    max_context_tokens: 48000
    max_rules_tokens: 3000
    max_skills_tokens: 5000
    max_memory_tokens: 10000
    max_files_tokens: 20000
```

O compiler deve respeitar budget deterministicamente.

---

## P4 - Conversation graph e relevance progression

### 3.18 Criar Conversation Graph

Em vez de reenviar histórico linear, salvar nós.

Tipos de node:

```txt
Conversation
Turn
UserRequest
AssistantAnswer
ToolCall
ToolResult
FileReference
CodeSymbol
Error
Command
TestResult
Decision
Constraint
SecretReference
Task
Todo
Summary
```

Cada node:

```rust
GraphNode {
    id,
    project_id,
    conversation_id,
    node_type,
    timestamp,
    content_redacted,
    content_hash,
    embedding_id,
    source,
    security_label,
    confidence,
    metadata,
}
```

Edges:

```txt
mentions_file
mentions_symbol
caused_error
resolved_by
depends_on
contradicts
supersedes
same_task_as
similar_to
uses_secret_placeholder
validated_by
```

---

### 3.19 Criar Retrieval Determinístico

Score base:

```txt
score =
  semantic_similarity * 0.35
+ same_project * 0.20
+ same_files * 0.15
+ active_task * 0.15
+ recency_decay * 0.10
+ pinned_decision * 0.05
- stale_penalty
- contradiction_penalty
- security_penalty
```

O ranking deve ser auditável:

```txt
node_id
score
matched_features
why_selected
token_cost
```

---

### 3.20 Progressão de relevância

Implementar estados:

```txt
candidate
selected
used
validated
pinned
stale
superseded
contradicted
discarded
```

Assim o Brainiak aprende quais contextos continuam úteis.

Exemplo:

```txt
Um erro resolvido há 2 semanas perde prioridade.
Uma decisão arquitetural validada e pinned mantém prioridade.
Uma solução contradita por teste falhado recebe penalty.
```

---

### 3.21 Cross-conversation retrieval

Permitir recuperar nodes de outras conversas do mesmo projeto.

Regras:

```txt
same_project tem prioridade alta
same_files/symbols aumenta score
decisions pinned podem atravessar conversas
raw chat antigo não entra inteiro
somente nodes selecionados entram
```

---

## P5 - Tool runtime control

### 3.22 Separar Copilot tools, Brainiak tools e Provider tools

Regra:

```txt
Provider nunca executa tools diretamente.
Provider só pede tool calls.
Brainiak valida e executa.
```

Criar `ToolRuntime`:

```rust
ToolRuntime {
    registry,
    policy_engine,
    executor,
    redactor,
    audit_logger,
}
```

---

### 3.23 Tool Registry controlada por perfil

Tools por perfil:

```yaml
tool_profiles:
  readonly:
    - read_file
    - grep_search
    - list_dir

  coder:
    - read_file
    - grep_search
    - apply_patch

  troubleshooter:
    - read_file
    - run_command
    - get_logs

  web_debug:
    - browser_open
    - browser_click
    - browser_screenshot
```

O prompt final só recebe tool schemas do perfil selecionado.

---

### 3.24 Tool call validation

Antes de executar:

```txt
validate tool exists
validate args schema
validate workspace boundary
validate path safety
validate secret policy
validate destructive action
require approval if needed
```

Ações sensíveis:

```txt
delete files
write outside workspace
read .env
read private keys
network exfiltration
git push
package publish
deployment
```

---

## P6 - Observability, metrics e cost intelligence

### 3.25 Telemetry local

Guardar:

```txt
request_id
conversation_id
workspace_id
provider
model_requested
model_served
status_code
ttft_ms
total_latency_ms
input_tokens
output_tokens
reasoning_tokens
cache_read_tokens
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
secrets_redacted
```

---

### 3.26 Provider metrics normalizer

Cada provider tem usage diferente.

Normalizar:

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

Guardar raw internamente, devolver ao Copilot só `usage` compatível.

---

### 3.27 Model benchmark local

Criar rankings por uso real:

```txt
best_for_debugging
best_for_large_context
best_for_low_latency
best_for_low_cost
best_for_tool_calls
best_for_web_search
most_stable
highest_error_rate
```

Gerar estatísticas:

```txt
p50 latency
p95 latency
average tokens/s
error rate
rate limit rate
cost per 1k requests
average injected context
```

---

### 3.28 Dashboard local

Endpoints internos:

```txt
GET /dashboard
GET /metrics/models
GET /metrics/providers
GET /metrics/redactions
GET /metrics/conversations
GET /metrics/context
GET /metrics/errors
```

Não expor externamente.

---

## P7 - Routing e fallback inteligente

### 3.29 Provider Router

Selecionar provider/model com base em:

```txt
task_type
required_capabilities
latency target
cost target
privacy level
context size
tool support
websearch required
provider health
rate limits
```

Exemplo:

```txt
simple question -> fast cheap model
debug complex -> strong coding model
web research -> model/provider with websearch
secret-heavy request -> local-only or redacted remote
large context -> model with long context
```

---

### 3.30 Fallback policy

Exemplo:

```yaml
fallbacks:
  umans-kimi-debug:
    on_rate_limit: openrouter/kimi
    on_5xx: openrouter/deepseek
    on_timeout: fast-local-summary
```

Toda troca deve ser salva em telemetry.

---

## P8 - Compatibility hardening

### 3.31 Test suite OpenAI compatibility

Criar testes:

```txt
non-streaming chat
streaming chat
tool calls
parallel tool calls
tool result messages
json_schema response_format
empty content
long messages
provider error normalization
invalid provider response
rate limit response
timeout
```

---

### 3.32 Copilot-specific compatibility tests

Capturar payloads reais do Copilot e usar como fixtures.

Pasta:

```txt
fixtures/copilot/
  simple-chat.json
  code-edit.json
  tool-call.json
  streaming.json
  large-context.json
```

Testar:

```txt
Brainiak aceita fixture.
Brainiak normaliza.
Provider mock responde.
Brainiak devolve schema aceito pelo Copilot.
```

---

### 3.33 SSE compatibility

Garantir:

```txt
data: {...}
data: [DONE]
```

Sem eventos custom no stream do Copilot.

Eventos custom só em canal interno:

```txt
/dashboard/events
```

---

## P9 - Segurança operacional

### 3.34 Localhost binding e auth

Gateway deve ouvir por padrão:

```txt
127.0.0.1
```

Não em:

```txt
0.0.0.0
```

Adicionar token local opcional:

```txt
BRAINIAK_GATEWAY_TOKEN
```

---

### 3.35 Encrypted local storage

Para dados sensíveis:

```txt
SQLite + encryption
OS keychain quando possível
memory-only para secret mappings
```

Nunca salvar:

```txt
private keys completas
API keys cruas
.env raw completo
```

salvo se user habilitar explicitamente.

---

### 3.36 Audit mode

Modo de diagnóstico:

```yaml
audit:
  save_raw_provider_response: true
  save_sanitized_response: true
  save_prompt_after_redaction: true
  save_prompt_before_redaction: false
```

Por padrão, nunca salvar prompt com secrets.

---

## 4. Ordem recomendada de execução

### Sprint 1 - Gateway mínimo compatível

1. Criar `brainiak-gateway`.
2. Implementar `/v1/models`.
3. Implementar `/v1/chat/completions` pass-through.
4. Implementar streaming SSE.
5. Criar canonical request/response.
6. Criar response sanitizer.
7. Testar com Copilot BYOK.

Resultado esperado:

```txt
Copilot fala com Brainiak.
Brainiak fala com provider.
Resposta volta limpa.
```

---

### Sprint 2 - Provider capabilities

1. Criar adapters.
2. Criar `brainiak.providers.yaml`.
3. Suportar headers custom por provider/model.
4. Suportar Umans websearch provider.
5. Suportar reasoning/model params.
6. Capturar telemetry básica.

Resultado esperado:

```txt
Copilot usa features que ele não expõe nativamente.
```

---

### Sprint 3 - Secret firewall

1. Criar secret scanner.
2. Criar placeholder vault.
3. Redigir request completo.
4. Redigir tool results.
5. Rehidratar resposta com segurança.
6. Criar audit log.

Resultado esperado:

```txt
Secrets nunca saem do ambiente local.
```

---

### Sprint 4 - Context compiler

1. Criar workspace resolver.
2. Criar project profiles.
3. Criar skill library fora do Copilot.
4. Criar rule compiler.
5. Criar context budget manager.
6. Injetar AGENTS.md e skills selecionadas.

Resultado esperado:

```txt
Copilot fica limpo.
Brainiak injeta contexto mínimo e relevante.
```

---

### Sprint 5 - Conversation graph

1. Salvar turns como nodes.
2. Criar edges.
3. Criar embeddings/summaries.
4. Criar relevance ranking.
5. Recuperar nodes de conversas passadas.
6. Substituir histórico linear por context nodes.

Resultado esperado:

```txt
Histórico deixa de crescer linearmente.
Contexto vira grafo recuperável.
```

---

### Sprint 6 - Tool runtime

1. Criar tool registry.
2. Criar tool profiles.
3. Injetar tool schemas mínimas.
4. Executar tool calls server-side.
5. Validar policies antes da execução.
6. Redigir tool results.

Resultado esperado:

```txt
Provider só pede tools.
Brainiak decide, executa e audita.
```

---

### Sprint 7 - Observability e dashboard

1. Persistir métricas completas.
2. Criar model stats.
3. Criar provider stats.
4. Criar redaction stats.
5. Criar dashboard local.
6. Criar routing recommendations.

Resultado esperado:

```txt
Brainiak mede custo, velocidade, segurança e qualidade.
```

---

### Sprint 8 - Routing inteligente

1. Criar provider router.
2. Criar fallback policies.
3. Criar health checks.
4. Criar benchmark automático.
5. Criar task-based model selection.

Resultado esperado:

```txt
Brainiak escolhe o melhor provider/model para cada caso.
```

## 5. Estrutura sugerida de crates

```txt
crates/
  brainiak-gateway/
    src/
      lib.rs
      routes/
        models.rs
        chat_completions.rs
        health.rs
        metrics.rs
      openai/
        request.rs
        response.rs
        streaming.rs
        validation.rs
      providers/
        mod.rs
        umans.rs
        openrouter.rs
        openai_compatible.rs
        anthropic.rs
        local.rs
      policy/
        mod.rs
        redaction.rs
        secrets.rs
        placeholders.rs
      context/
        workspace_resolver.rs
        profile.rs
        skill_loader.rs
        rule_compiler.rs
        budget.rs
      graph/
        nodes.rs
        edges.rs
        retrieval.rs
        scoring.rs
      tools/
        registry.rs
        runtime.rs
        validation.rs
      telemetry/
        metrics.rs
        storage.rs
        normalization.rs
```

Se já existirem crates equivalentes, preferir reutilizar:

```txt
brainiak-api
brainiak-models
brainiak-memory
brainiak-retrieval
brainiak-conversations
brainiak-policy
brainiak-mcp
brainiak-telemetry
```

## 6. Critérios de sucesso

### Compatibilidade

```txt
Copilot funciona com Brainiak como BYOK endpoint.
Streaming funciona.
Tool calls não quebram.
Responses extras são removidas.
```

### Segurança

```txt
Secrets não chegam ao provider.
Secrets não aparecem em logs.
Placeholders são rehidratados somente quando permitido.
.env e private keys são protegidos por policy.
```

### Contexto

```txt
Skills não são mais injetadas pelo Copilot.
Brainiak injeta somente skills escolhidas.
Histórico não cresce linearmente.
Nodes relevantes de conversas antigas entram quando úteis.
```

### Observability

```txt
TTFT medido.
Tokens/s medido.
Uso por provider/model medido.
Erros/rate limits medidos.
Context bytes/tokens medidos.
Redactions medidas.
```

### Controle

```txt
Headers específicos por provider funcionam.
Umans websearch provider configurável por modelo/task.
Fallbacks funcionam.
Budgets são respeitados.
```

## 7. Riscos principais

| Risco | Mitigação |
|---|---|
| Quebrar schema esperado pelo Copilot | response sanitizer + fixtures reais |
| Latência alta | cache, budget, retrieval rápido, pass-through fallback |
| Workspace errado | model aliases por workspace |
| Secret rehydration insegura | placeholder map por request + policy strict |
| Provider extras quebrarem stream | SSE sanitizer |
| Contexto demais novamente | budget manager obrigatório |
| Tools perigosas | tool policy + approval |
| Debug difícil | telemetry local e audit mode |

## 8. Decisão final

Este projeto é viável e altamente alinhado com o Brainiak.

O resultado final deve ser:

```txt
Brainiak = Local AI Gateway
        + Context Compiler
        + Secret Firewall
        + Provider Adapter Layer
        + Tool Runtime
        + Conversation Graph
        + Observability Engine
        + Policy Controller
```

A maior prioridade é não começar pelo sistema de grafo. Primeiro é preciso criar o gateway compatível e o normalizer de resposta. Só depois adicionar context, policy, graph e tools.

Ordem correta:

```txt
1. Gateway compatível
2. Response sanitizer
3. Provider adapters
4. Secret firewall
5. Context compiler
6. Conversation graph
7. Tool runtime
8. Observability/dashboard
9. Smart routing/fallback
```
