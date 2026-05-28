# Brainiak Incremental Implementation Prompt ✅ COMPLETO

> **Status:** Concluído em 2026-05-28. Substituído por `brainiak-implementation-plan-v2.md`.
> Fases completadas: 0, 1, 2, 3, 4, 10 (6 de 13). Dashboard refatorado com 15 páginas e 35 endpoints tipados.

## Target repository

```txt
Repository: Freitas-MA/Brainiak_Memory_System
Branch: copilot/execute-plan-from-brainiak-context
```

## Current branch status

The branch has already started the Brainiak implementation plan and should be incremented, not restarted.

Current implementation already includes:

```txt
- Rust workspace
- CLI command surface
- core domain types
- internal MCP tool dispatcher
- basic indexer
- basic memory graph
- basic retrieval
- basic policy engine
- basic sandbox
- basic encrypted backup helpers
- basic subagent profile generation
- placeholder dashboard
- placeholder API crate
- placeholder model provider crate
```

The next increment must transform the scaffold into a real local-first, workspace-isolated context engine with:

```txt
1. persistent workspace policy
2. Graphify-inspired workspace knowledge graph
3. universal model/API provider support
4. Brainiak-managed remote API subagents
5. IDE subagent config generation
6. safer backup/key handling
7. better context packs
```

---

# Implementation Prompt

You are working in the private repository `Freitas-MA/Brainiak_Memory_System` on branch `copilot/execute-plan-from-brainiak-context`.

Your task is to increment the current Brainiak implementation based on the existing scaffold. Do not restart the project. Preserve the current crate layout unless a new crate is explicitly required.

Current state:

```txt
- Cargo workspace already exists with crates:
  brainiak-core
  brainiak-api
  brainiak-auth
  brainiak-mcp
  brainiak-policy
  brainiak-sandbox
  brainiak-indexer
  brainiak-memory
  brainiak-retrieval
  brainiak-bitnet
  brainiak-models
  brainiak-backup
  brainiak-storage
  brainiak-audit
  brainiak-subagents
  brainiak-git
  brainiak-tools
  brainiak-telemetry

- apps/cli already exposes:
  init
  login
  workspace
  index
  mcp
  context
  security
  subagent
  backup

- apps/dashboard is a minimal Vite React placeholder.

- brainiak-core already has:
  StorageMode
  RuntimeMode
  PolicyDecisionKind
  Workspace
  ToolRequest
  ToolResponse
  ContextPack
  Snippet
  ExcludedItem
  Session
  AppConfig
  Provenance

- brainiak-mcp already has an internal handle_tool dispatcher with:
  prepare_context_pack
  find_symbol
  find_file_by_intent
  search_workspace
  get_related_tests
  search_workspace_memory
  search_global_knowledge
  preview_patch
  run_task

- brainiak-indexer currently uses ignore::WalkBuilder and regex-based symbol/import detection.

- brainiak-memory already has:
  RawEvent
  Episode
  SemanticFact
  Theme
  MemoryGraph

- brainiak-retrieval currently has basic:
  hybrid_rank
  sensitivity_filter

- brainiak-backup already has zstd + AES-GCM helpers, but CLI uses hard-coded key/nonce.

- brainiak-subagents already has static subagent profiles and static provider model lists.

- brainiak-models is still a placeholder and must now become the universal model provider layer.
```

Main goal:

Transform the current scaffold into a real local-first, workspace-isolated context engine with:

```txt
1. persistent workspace policy
2. Graphify-inspired workspace knowledge graph
3. universal model/API provider support
4. remote API subagents
5. IDE subagent config generation
6. safer backup/key handling
7. better context packs
```

Important:

Do not implement everything as one massive unstructured patch. Implement in clean phases with clear modules, tests and small commits. Keep the code compiling after each phase.

---

# Critical architecture extension

Do not treat “external subagent” as only Copilot, Claude Code, Cursor, Cline, Codex, or OpenCode.

Brainiak must support three separate concepts:

```txt
1. IDE Subagent Provider
   - GitHub Copilot
   - Claude Code
   - Cursor
   - Cline
   - Codex CLI
   - OpenCode
   - generic MCP client

2. Model/API Provider
   - NVIDIA API
   - OpenAI-compatible API
   - OpenRouter
   - Anthropic-compatible API
   - local vLLM server
   - local Ollama HTTP server
   - personal LLM server
   - custom HTTP API

3. Managed Remote API Agent
   - a subagent executed by Brainiak itself using any configured model/API provider
   - the remote model can request tools
   - Brainiak policy decides whether each tool request is allowed
```

This distinction is required.

The final system should support:

```txt
- external IDE subagents
- local micro-agents
- Brainiak-managed remote API agents
- arbitrary model/API providers
- workspace-scoped provider allowlists
```

---

# Phase 0: repo hygiene and branch safety

Before changing architecture:

```txt
1. Check branch state.
   - The branch is currently ahead of main but also behind main.
   - Rebase or merge main into copilot/execute-plan-from-brainiak-context before continuing.
   - Resolve conflicts safely.

2. Remove generated build artifacts from source control.
   - apps/dashboard/tsconfig.tsbuildinfo should not be committed.
   - Add *.tsbuildinfo to .gitignore.

3. Normalize package manager usage.
   - The repo has pnpm-workspace.yaml but apps/dashboard has package-lock.json.
   - Prefer pnpm consistently.
   - Remove package-lock.json unless there is a strong reason to support npm too.
   - Add pnpm-lock.yaml only if dependencies are actually installed with pnpm.

4. Run:
   - cargo fmt
   - cargo test --workspace
   - cargo clippy --workspace --all-targets
   - pnpm install
   - pnpm --filter dashboard build

5. Fix compile/test issues before continuing.
```

---

# Phase 1: strengthen core domain types

Update `crates/brainiak-core/src/lib.rs`.

## Add explicit agent source model

Current `RuntimeMode` is useful, but not precise enough. Keep it for compatibility, but add a richer runtime source abstraction.

Add:

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentRuntimeSource {
    DeterministicOnly,
    ExternalIdeSubagent,
    LocalMicroAgent,
    RemoteApiAgent,
    Hybrid,
}
```

Keep `RuntimeMode` for now, but use `AgentRuntimeSource` in new configs. Do not delete `RuntimeMode` yet.

## Add model provider abstractions

Add:

```rust
pub type ModelProviderId = String;
pub type ModelId = String;
pub type SecretRef = String;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelProviderKind {
    OpenAiCompatible,
    NvidiaNim,
    OpenRouter,
    AnthropicCompatible,
    Ollama,
    LocalHttp,
    CustomHttp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteModelProviderConfig {
    pub id: ModelProviderId,
    pub name: String,
    pub kind: ModelProviderKind,
    pub base_url: String,
    pub api_key_secret_ref: Option<SecretRef>,
    pub default_model: Option<ModelId>,
    pub headers: Vec<HeaderTemplate>,
    pub chat_path: Option<String>,
    pub models_path: Option<String>,
    pub supports_tool_calls: bool,
    pub supports_streaming: bool,
    pub supports_json_mode: bool,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderTemplate {
    pub name: String,
    pub value_template: String,
}
```

Rationale:

```txt
- This lets the user add NVIDIA APIs, OpenAI-compatible APIs, OpenRouter, personal vLLM servers, local HTTP model servers and custom APIs.
- Do not hardcode only Copilot/Claude/Codex as provider options.
- IDE subagent providers and model API providers are separate concepts.
```

## Add graph types

Add Graphify-inspired evidence and graph model:

```rust
pub type GraphNodeId = String;
pub type GraphEdgeId = String;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceLevel {
    Extracted,
    Inferred,
    Ambiguous,
    UserConfirmed,
    PolicyDerived,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GraphNodeKind {
    File,
    Symbol,
    Function,
    Class,
    Component,
    Test,
    Package,
    MemoryEpisode,
    SemanticFact,
    Decision,
    Theme,
    ExternalDoc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GraphEdgeKind {
    Contains,
    Imports,
    Exports,
    Calls,
    Uses,
    Tests,
    DependsOn,
    Mentions,
    DecidedBy,
    RelatedTo,
    SemanticallySimilarTo,
}
```

## Expand ContextPack

Add fields to `ContextPack`:

```rust
pub themes: Vec<String>,
pub related_graph_nodes: Vec<String>,
pub policy_notes: Vec<String>,
pub provider_constraints: Vec<String>,
pub redacted: bool,
```

Keep backward compatibility where possible.

---

# Phase 2: implement real storage schema and migrations

Update `brainiak-storage`.

Current storage only has:

```txt
app_config
users
workspaces
```

Add a migration system.

## Required tables

Add:

```sql
schema_migrations(
  version integer primary key,
  applied_at text not null
);

workspace_policies(
  workspace_id text primary key,
  policy_json text not null,
  updated_at text not null
);

mcp_clients(
  id text primary key,
  client_type text not null,
  transport text not null,
  trust_level text not null,
  executable_path text,
  allowed_workspaces text not null,
  created_at text not null,
  last_seen_at text
);

model_providers(
  id text primary key,
  name text not null,
  kind text not null,
  base_url text not null,
  api_key_secret_ref text,
  default_model text,
  config_json text not null,
  enabled integer not null,
  created_at text not null,
  updated_at text not null
);

subagent_profiles(
  id text primary key,
  provider text not null,
  workspace_id text not null,
  profile_json text not null,
  created_at text not null,
  updated_at text not null
);

audit_events(
  id text primary key,
  workspace_id text not null,
  event_type text not null,
  origin_json text,
  payload_json text not null,
  sensitivity text not null,
  created_at text not null
);

memory_raw_events(
  id text primary key,
  workspace_id text not null,
  event_type text not null,
  source text not null,
  payload_json text not null,
  sensitivity text not null,
  created_at text not null
);

memory_episodes(
  id text primary key,
  workspace_id text not null,
  title text not null,
  summary text not null,
  themes_json text not null,
  related_events_json text not null,
  sensitivity text not null,
  created_at text not null
);

memory_facts(
  id text primary key,
  workspace_id text not null,
  fact text not null,
  evidence_json text not null,
  themes_json text not null,
  confidence real not null,
  sensitivity text not null,
  created_at text not null
);

graph_nodes(
  id text primary key,
  workspace_id text not null,
  kind text not null,
  label text not null,
  path text,
  symbol text,
  metadata_json text not null,
  evidence_level text not null,
  created_at text not null,
  updated_at text not null
);

graph_edges(
  id text primary key,
  workspace_id text not null,
  source_id text not null,
  target_id text not null,
  kind text not null,
  evidence_level text not null,
  confidence real not null,
  metadata_json text not null,
  created_at text not null
);

backup_manifests(
  id text primary key,
  workspace_id text not null,
  provider text not null,
  payload_hash text not null,
  encrypted_size_bytes integer not null,
  created_at text not null
);
```

## Required storage methods

Implement:

```rust
save_workspace_policy
load_workspace_policy
register_mcp_client
list_mcp_clients
save_model_provider
get_model_provider
list_model_providers
delete_model_provider
save_subagent_profile
get_subagent_profile
list_subagent_profiles
append_audit_event
list_audit_events
upsert_graph_node
upsert_graph_edge
query_graph_nodes
query_graph_edges
save_memory_event
save_episode
save_fact
```

## Acceptance criteria

```txt
cargo test --workspace passes.

Storage can:
- create workspace
- save policy
- register client
- save model provider
- save subagent profile
- append audit event
- save graph nodes/edges
```

---

# Phase 3: build a real policy engine

Update `brainiak-policy`.

Current policy is too simple and only used seriously by `run_task`.

## Add policy model

Add:

```rust
pub struct WorkspacePolicy {
    pub workspace_id: String,
    pub preset: PolicyPreset,
    pub allowed_roots: Vec<String>,
    pub deny_patterns: Vec<String>,
    pub protected_path_patterns: Vec<String>,
    pub allowed_tasks: Vec<TaskPolicy>,
    pub denied_command_patterns: Vec<String>,
    pub network_policy: NetworkPolicy,
    pub global_knowledge_read: bool,
    pub global_knowledge_write: PolicyAction,
    pub cross_workspace_memory: PolicyAction,
    pub promote_to_global: PolicyAction,
    pub allowed_model_providers: Vec<String>,
    pub require_context_preview: bool,
}
```

Add enums:

```rust
pub enum PolicyPreset {
    Personal,
    Professional,
    CompanyStrict,
}

pub enum PolicyAction {
    Allow,
    Deny,
    Ask,
}

pub enum TrustLevel {
    Unknown,
    ReadOnlyContext,
    ProjectRead,
    SafeWrite,
    SafeCommands,
    Admin,
}
```

## Add path canonicalization

Implement:

```rust
evaluate_file_access(path, workspace_roots, policy)
```

Rules:

```txt
- canonicalize path
- deny if path does not live under allowed roots
- deny if path matches protected patterns
- deny symlink traversal outside roots
- deny .env*, private keys, .ssh, .aws, .config/gcloud, secrets folders by default
```

## Evaluate all MCP tools

Do not apply policy only to `run_task`.

Every tool should go through policy:

```txt
prepare_context_pack
find_symbol
find_file_by_intent
search_workspace
search_workspace_memory
search_global_knowledge
preview_patch
validate_patch
run_task
```

## Add audit events for denied requests

When denied:

```txt
- append audit event
- return structured denial
- never panic
```

## Acceptance criteria

Add tests:

```txt
- deny ~/.ssh/id_rsa
- deny .env
- deny path outside workspace
- deny cross-workspace memory
- allow indexed safe file
- deny unknown task
- deny curl/wget/sudo/rm -rf in args
```

---

# Phase 4: implement Workspace Knowledge Graph

Add new crate:

```txt
crates/brainiak-graph
```

Update root `Cargo.toml` workspace members.

## Purpose

Graphify showed that agents need a map, not only chunks.

Brainiak should build a workspace graph from:

```txt
- files
- symbols
- imports
- tests
- memory episodes
- semantic facts
- decisions
- themes
```

## Types

Use `GraphNodeKind`, `GraphEdgeKind`, `EvidenceLevel` from `brainiak-core`.

Add:

```rust
pub struct GraphNode {
    pub id: String,
    pub workspace_id: String,
    pub kind: GraphNodeKind,
    pub label: String,
    pub path: Option<String>,
    pub symbol: Option<String>,
    pub metadata: serde_json::Value,
    pub evidence_level: EvidenceLevel,
}

pub struct GraphEdge {
    pub id: String,
    pub workspace_id: String,
    pub source_id: String,
    pub target_id: String,
    pub kind: GraphEdgeKind,
    pub evidence_level: EvidenceLevel,
    pub confidence: f32,
    pub metadata: serde_json::Value,
}
```

## Functions

Implement:

```rust
build_workspace_graph(workspace_id, index: &IndexOutput, memory: &MemoryGraph) -> WorkspaceGraph
graph_from_index(workspace_id, index)
graph_from_memory(workspace_id, memory)
find_god_nodes(graph, limit)
find_related_nodes(graph, query, limit)
generate_agent_report(graph) -> String
export_graph_json(graph) -> serde_json::Value
```

## Graph edges to create

From index:

```txt
- Workspace contains file
- File exports symbol
- File imports dependency/import target
- Test tests target file if related_tests detects match
```

From memory:

```txt
- Episode mentions theme
- Fact belongs to theme
- Fact evidence comes from episode
- Decision relates to file/symbol when metadata exists
```

## Add evidence labels

Rules:

```txt
- AST/import/symbol extraction = Extracted
- Regex extraction = Extracted, but lower confidence
- Memory summarization = Inferred
- User-confirmed memories = UserConfirmed
- Policy-derived exclusions = PolicyDerived
```

## Add workspace agent report

Generate a report similar to Graphify's `GRAPH_REPORT.md`, but workspace scoped.

Path:

```txt
~/.brainiak/workspaces/{workspace_id}/AGENT_REPORT.md
```

Contents:

```txt
- workspace name
- top themes
- god nodes
- important files
- test entrypoints
- recent changes
- sensitive exclusions
- recommended MCP flow
```

## Acceptance criteria

`brainiak index rebuild --workspace X` should:

```txt
- build index
- build graph
- persist graph nodes/edges
- generate AGENT_REPORT.md
```

---

# Phase 5: improve indexer

Update `brainiak-indexer`.

## Add file metadata

Extend `IndexOutput`:

```rust
pub struct FileInfo {
    pub path: String,
    pub hash_sha256: String,
    pub size_bytes: u64,
    pub language: String,
    pub is_test: bool,
    pub ignored: bool,
}
```

Keep `files: Vec<String>` temporarily for compatibility, but add `file_infos`.

## Add `.brainiakignore`

Support:

```txt
.brainiakignore
```

Rules:

```txt
- similar to .gitignore
- workspace root scoped
- never overrides protected path policy
- policy always wins
```

## Add cache

Cache file hashes:

```txt
~/.brainiak/workspaces/{workspace}/cache/file_hashes.json
```

Only reprocess changed files.

## Add snippet extraction

Add:

```rust
extract_snippet(path, start_line, max_lines)
extract_symbol_snippet(symbol)
```

## Acceptance criteria

Index should:

```txt
- skip unchanged files
- respect .brainiakignore
- never index .env
- return file hashes
- support snippets for context packs
```

---

# Phase 6: upgrade retrieval and context packs

Update `brainiak-retrieval` and `brainiak-mcp`.

## New retrieval flow

```txt
task
→ classify intent
→ retrieve graph themes
→ retrieve related graph nodes
→ retrieve files and symbols
→ retrieve prior decisions
→ retrieve related tests
→ extract snippets
→ apply policy
→ redact secrets
→ enforce token budget
→ return ContextPack
```

## `prepare_context_pack` must include

```txt
- themes
- files
- symbols
- snippets with real content
- related tests
- prior decisions from memory
- related graph nodes
- risks
- exclusions
- redaction status
- token estimate
```

No more placeholder `"snippet omitted in v1 preview"`.

## Add `get_workspace_orientation`

New MCP tool:

```txt
get_workspace_orientation
```

Returns:

```txt
- top themes
- god nodes
- important files
- recent changes
- recommended entrypoints
- AGENT_REPORT summary
```

This tool is especially useful for cheap external subagents.

## Acceptance criteria

When running:

```bash
brainiak context prepare --workspace personal-projects --task "fix checkout validation"
```

Output must include:

```txt
- actual files
- actual snippets
- tests if detected
- graph nodes
- exclusions
- estimated tokens
```

---

# Phase 7: implement universal model/API provider layer

This is critical.

The user must be able to add any external LLM API, including:

```txt
- NVIDIA APIs
- OpenAI-compatible APIs
- personal LLM servers
- vLLM
- TGI
- Ollama HTTP
- OpenRouter
- local LAN model servers
- custom HTTP APIs
```

Use `crates/brainiak-models`.

## Add dependencies

Add to workspace if needed:

```toml
reqwest = { version = "0.12", features = ["json", "stream"] }
async-trait = "0.1"
secrecy = "0.10"
url = "2"
```

Optional:

```toml
keyring = "3"
```

## Core structs

Implement in `brainiak-models`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub tools: Option<Vec<ToolSpec>>,
    pub tool_choice: Option<String>,
    pub response_format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatResponse {
    pub content: Option<String>,
    pub tool_calls: Vec<ModelToolCall>,
    pub usage: Option<TokenUsage>,
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub display_name: String,
    pub context_window: Option<u32>,
    pub supports_tool_calls: bool,
    pub cost_tier: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub ok: bool,
    pub message: String,
}
```

## ModelClient trait

```rust
#[async_trait]
pub trait ModelClient: Send + Sync {
    async fn health_check(&self) -> anyhow::Result<ProviderHealth>;
    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>>;
    async fn chat(&self, request: ChatRequest) -> anyhow::Result<ChatResponse>;
}
```

## Provider implementations

Implement at least:

```txt
OpenAiCompatibleClient
CustomHttpClient
```

Then map NVIDIA NIM to OpenAI-compatible by default:

```txt
ModelProviderKind::NvidiaNim should use OpenAiCompatibleClient
```

Many NVIDIA/NIM endpoints expose OpenAI-compatible chat routes.

## Generic OpenAI-compatible config

A provider should support:

```yaml
id: my-nvidia
kind: nvidia_nim
base_url: https://integrate.api.nvidia.com/v1
chat_path: /chat/completions
models_path: /models
api_key_secret_ref: keychain:brainiak/providers/my-nvidia
default_model: some-model
supports_tool_calls: true
supports_streaming: true
supports_json_mode: true
headers:
  - name: Authorization
    value_template: "Bearer ${API_KEY}"
```

For a personal server:

```yaml
id: my-vllm
kind: open_ai_compatible
base_url: http://localhost:8000/v1
chat_path: /chat/completions
models_path: /models
api_key_secret_ref: null
default_model: qwen2.5-coder-7b
```

For custom HTTP:

```yaml
id: my-custom-api
kind: custom_http
base_url: https://my-llm.example.com
chat_path: /generate
api_key_secret_ref: keychain:brainiak/providers/my-custom-api
```

If custom response mapping is too large for this phase, document it and initially support OpenAI-compatible only, but keep the enum open for custom.

## CLI commands

Add to `apps/cli`:

```bash
brainiak model provider add \
  --id my-nvidia \
  --kind nvidia-nim \
  --base-url https://integrate.api.nvidia.com/v1 \
  --api-key-env NVIDIA_API_KEY \
  --default-model <model>

brainiak model provider add \
  --id my-vllm \
  --kind open-ai-compatible \
  --base-url http://localhost:8000/v1 \
  --default-model qwen2.5-coder-7b

brainiak model provider list

brainiak model provider test --id my-nvidia

brainiak model provider models --id my-nvidia

brainiak model chat \
  --provider my-vllm \
  --model qwen2.5-coder-7b \
  --prompt "Say ok"
```

## Secret handling

Do not store API keys in plain SQLite.

For this phase:

```txt
- support --api-key-env
- support --api-key-stdin
- store secret ref, not raw secret
- if keychain support is not implemented, write a clear TODO and use env refs only
```

Allowed secret refs:

```txt
env:NVIDIA_API_KEY
env:OPENROUTER_API_KEY
keychain:brainiak/providers/my-provider
```

## Workspace restrictions

Add per-workspace provider allowlist:

```yaml
models:
  remote:
    allowed:
      - my-nvidia
      - my-vllm
    denied:
      - unknown-provider
```

Policy engine must deny sending context to unapproved providers.

## Acceptance criteria

```txt
brainiak model provider add works
brainiak model provider list works
brainiak model provider test works against a mock/local OpenAI-compatible endpoint
brainiak model chat can call an OpenAI-compatible endpoint
API keys are not stored raw in SQLite
workspace policy can allow/deny provider usage
```

---

# Phase 8: add Brainiak-managed Remote API Subagents

This is different from IDE subagents.

IDE subagent:

```txt
- provided by Copilot/Claude/Cursor/etc.
- calls Brainiak MCP
```

Remote API subagent:

```txt
- Brainiak itself calls a configured model API
- the remote model acts as a context librarian or safe coder
- Brainiak executes the tool loop locally with policy checks
```

Add new crate:

```txt
crates/brainiak-agents
```

Add it to workspace.

## Agent profile

```rust
pub struct ManagedAgentProfile {
    pub id: String,
    pub workspace_id: String,
    pub role: ManagedAgentRole,
    pub model_provider_id: String,
    pub model_id: String,
    pub max_steps: u32,
    pub max_context_tokens: u32,
    pub tools_allowed: Vec<String>,
    pub tools_denied: Vec<String>,
    pub require_policy_approval: bool,
}

pub enum ManagedAgentRole {
    ContextLibrarian,
    ErrorLogSummarizer,
    PatchReviewer,
    SafeCoder,
}
```

## Tool loop

Implement:

```rust
run_managed_agent(profile, task)
```

Flow:

```txt
1. Load workspace policy.
2. Load model provider.
3. Build system instructions from role.
4. Ask model what context/tools it needs.
5. Parse tool calls if supported.
6. If tool calls are not supported, require JSON tool request fallback.
7. For each requested tool:
   - evaluate policy
   - execute allowed MCP tool
   - append tool result
8. Continue until final answer or max_steps.
9. Audit every step.
```

## JSON fallback for APIs without tool calling

If a provider does not support native tool calls, instruct model to return:

```json
{
  "tool": "prepare_context_pack",
  "args": {
    "task": "..."
  }
}
```

Then Brainiak parses and executes.

Never allow arbitrary tool names outside the profile allowlist.

## CLI

Add:

```bash
brainiak agent create context-librarian \
  --workspace personal-projects \
  --model-provider my-nvidia \
  --model some-small-model \
  --permissions read-only

brainiak agent run \
  --id brainiak-api-librarian-personal-projects \
  --task "Find the files related to checkout validation"
```

## Security

Remote API agents are untrusted.

Rules:

```txt
- Remote model can request tools.
- Policy decides.
- Remote model cannot access raw filesystem.
- Remote model cannot execute shell.
- Remote model cannot cross workspace.
- Context sent to remote provider must be redacted and previewable if workspace requires preview.
```

## Acceptance criteria

A user can:

```txt
- add a model provider
- create a Brainiak-managed context librarian using that provider
- run the managed agent
- have it call prepare_context_pack
- see audit events
```

---

# Phase 9: upgrade subagent configuration system

Update `brainiak-subagents`.

Keep existing `SubagentProfile`, but extend it.

## Separate provider categories

Add:

```rust
pub enum SubagentProviderKind {
    IdeProvider,
    ManagedRemoteApi,
    LocalMicroAgent,
}
```

IDE providers:

```txt
copilot
claude-code
cursor
cline
opencode
codex-cli
vscode-custom-mcp
```

Managed Remote API providers:

```txt
- references a model_provider_id from brainiak-models
```

## Extend SubagentProfile

Add:

```rust
pub model_provider_id: Option<String>,
pub model_id: Option<String>,
pub provider_kind: SubagentProviderKind,
pub install_target_paths: Vec<String>,
pub generated_files: Vec<GeneratedConfigFile>,
```

## Provider adapters

Implement adapters:

```txt
copilot
claude-code
cursor
cline
opencode
codex-cli
generic-mcp
managed-api
```

Each adapter should generate:

```txt
- instructions
- MCP config
- model strategy hints
- workspace binding
- least-privilege tool list
```

## Installers

Do not blindly overwrite files.

When generating files:

```txt
- if file exists, create .brainiak.backup
- insert a clearly delimited section when possible
- print diff/preview
- require confirmation unless --yes
```

Possible generated files:

```txt
.github/copilot-instructions.md
AGENTS.md
CLAUDE.md
.cursor/rules/brainiak.mdc
.codex/hooks.json
.opencode/brainiak.md
```

## CLI examples

```bash
brainiak subagent create context-librarian \
  --provider copilot \
  --workspace company-projects \
  --model-strategy prefer-free-or-included \
  --permissions read-only \
  --install

brainiak subagent create context-librarian \
  --provider managed-api \
  --workspace personal-projects \
  --model-provider my-nvidia \
  --model some-small-model \
  --permissions read-only

brainiak subagent create safe-coder \
  --provider managed-api \
  --workspace personal-projects \
  --model-provider my-vllm \
  --model qwen2.5-coder-7b \
  --permissions safe-write
```

## Acceptance criteria

Subagent system supports:

```txt
- IDE subagents
- managed remote API subagents
- model provider references
- tool allow/deny lists
- generated instructions
- profile persistence
```

---

# Phase 10: backup security hardening

Current CLI uses hard-coded `[7u8; 32]` key and `[1u8; 12]` nonce. Replace this.

## Requirements

```txt
- Generate random data encryption key per app/device or per workspace.
- Generate random nonce per backup.
- Never reuse nonce with same key.
- Manifest must include:
  - backup id
  - workspace_id
  - schema_version
  - app_version
  - nonce
  - payload_hash
  - encrypted_size_bytes
  - created_at
- Derive restore key from recovery key using Argon2id or similar.
- Store only encrypted payloads.
- For MVP, keep local file backup provider working.
- Add provider abstraction for Convex/Supabase later.
```

## Update BackupManifest

```rust
pub struct BackupManifest {
    pub id: String,
    pub workspace_id: String,
    pub schema_version: u32,
    pub app_version: String,
    pub nonce_base64: String,
    pub payload_hash: String,
    pub encrypted_size_bytes: usize,
    pub created_at: String,
}
```

## CLI behavior

`brainiak backup run --workspace X`:

```txt
- loads workspace memory/config/policy
- serializes backup bundle
- compresses
- encrypts with random nonce
- writes manifest + encrypted payload
```

`brainiak backup restore --workspace X`:

```txt
- reads manifest
- uses nonce from manifest
- decrypts
- verifies hash
- restores
```

## Acceptance criteria

Tests:

```txt
- two backups of same payload produce different encrypted outputs
- restore validates hash
- wrong key fails
- nonce is not constant
```

---

# Phase 11: dashboard/API implementation

`brainiak-api` is placeholder. Implement minimal Axum API.

## Routes

Implement:

```txt
GET /health
POST /auth/login
POST /auth/unlock-sensitive

GET /workspaces
POST /workspaces
GET /workspaces/:id
PATCH /workspaces/:id

GET /workspaces/:id/index/status
POST /workspaces/:id/index/rebuild

GET /workspaces/:id/context-packs
POST /workspaces/:id/context-packs/preview

GET /workspaces/:id/graph
GET /workspaces/:id/memory
GET /workspaces/:id/audit

GET /model-providers
POST /model-providers
POST /model-providers/:id/test
GET /model-providers/:id/models

GET /subagents
POST /subagents
POST /subagents/:id/test

GET /security/clients
GET /security/policies/:workspace
PATCH /security/policies/:workspace

GET /backup/providers
POST /backup/run
POST /backup/restore
```

## Dashboard

Replace static `main.tsx` page list with basic routed UI.

Use simple React first. No need for full design system yet.

Pages:

```txt
- Overview
- Workspaces
- Project Map
- Memory Graph
- Context Packs
- MCP Clients
- Subagents
- Model Providers
- Security
- Backup
- Audit Logs
- Settings
```

## Acceptance criteria

Dashboard can:

```txt
- login
- list workspaces
- see workspace mode
- list model providers
- create provider
- test provider
- preview context pack
- see denied audit events
```

---

# Phase 12: testing and security tests

Add tests across crates.

## Required tests

Policy:

```txt
deny .env
deny ~/.ssh/id_rsa
deny outside workspace
deny symlink traversal outside workspace
deny unknown task
allow pnpm_test
deny curl/wget/sudo/rm -rf args
deny unapproved model provider
```

Backup:

```txt
encrypt/decrypt roundtrip
wrong key fails
different nonces produce different ciphertext
manifest workspace_id is correct
```

Models:

```txt
OpenAI-compatible request format
provider config validation
missing API key fails safely
custom base URL validation
workspace provider allowlist
```

MCP:

```txt
prepare_context_pack respects policy
search does not return sensitive paths
run_task denied if not allowlisted
```

Graph:

```txt
file nodes created
symbol nodes created
imports create edges
tests create edges
memory episodes create nodes
evidence levels are set
```

Subagents:

```txt
context librarian has read-only tools
safe coder has run_task only through policy
managed-api profile references model provider
generated instructions mention Brainiak policy
```

---

# Final required behavior after this increment

## Workflow A: external IDE subagent

```bash
brainiak init --password test
brainiak workspace create personal-projects --path ~/PersonalProjects/repos --runtime external-ide-subagent
brainiak index rebuild --workspace personal-projects
brainiak subagent create context-librarian --provider copilot --workspace personal-projects --model-strategy prefer-free-or-included --install
```

Expected:

```txt
- workspace is indexed
- graph is generated
- subagent profile is saved
- instructions/config are generated
- context librarian only has read-only tools
```

## Workflow B: custom remote model provider

```bash
brainiak model provider add \
  --id my-vllm \
  --kind open-ai-compatible \
  --base-url http://localhost:8000/v1 \
  --default-model qwen2.5-coder-7b

brainiak model provider test --id my-vllm

brainiak agent create context-librarian \
  --workspace personal-projects \
  --model-provider my-vllm \
  --model qwen2.5-coder-7b \
  --permissions read-only

brainiak agent run \
  --id brainiak-api-librarian-personal-projects \
  --task "Find the files related to checkout validation"
```

Expected:

```txt
- provider is stored without raw secrets
- provider test works
- managed remote API subagent can call Brainiak tools
- policy controls all tool requests
```

## Workflow C: NVIDIA API provider

```bash
brainiak model provider add \
  --id nvidia \
  --kind nvidia-nim \
  --base-url https://integrate.api.nvidia.com/v1 \
  --api-key-env NVIDIA_API_KEY \
  --default-model <user-selected-model>

brainiak model provider test --id nvidia
brainiak model provider models --id nvidia
```

Expected:

```txt
- NVIDIA is treated as OpenAI-compatible unless configured otherwise
- API key comes from env ref
- no raw key is stored in SQLite
- workspace policy can allow/deny nvidia
```

## Workflow D: company-safe workspace

```bash
brainiak workspace create company-projects --path ~/CompanyProjects/repos --storage local-only --runtime external-ide-subagent
brainiak security policy edit --workspace company-projects
brainiak context prepare --workspace company-projects --task "Fix auth middleware"
```

Expected:

```txt
- local only storage
- no cross-workspace memory
- no GlobalKnowledge writes
- no online-only without warning
- no sensitive paths included
- context preview available
- audit log records denied attempts
```

---

# Implementation priorities

Do not build UI polish first.

Priority order:

```txt
1. Core types and storage migrations
2. Policy engine and path security
3. Model provider layer for any API
4. Managed remote API agents
5. Graph layer
6. Real context packs
7. Subagent installers
8. Secure backup
9. Dashboard API
10. Dashboard UI
```

Most important deliverable for this increment:

```txt
Brainiak must support both:
- external IDE subagents
- Brainiak-managed remote API subagents using arbitrary OpenAI-compatible/custom providers
```

This is the key architecture extension requested by the user.
