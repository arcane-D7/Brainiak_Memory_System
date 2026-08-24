# Brainiak Configuration Reference

> A comprehensive reference for all configuration files and options in the
> Brainiak Memory System.

---

## Table of Contents

- [Configuration Files Overview](#configuration-files-overview)
- [brainiak.providers.yaml](#brainiakprovidersyaml)
  - [Provider Schema](#provider-schema)
  - [Provider Kind Values](#provider-kind-values)
  - [Model Schema](#model-schema)
  - [Alias Schema](#alias-schema)
  - [Storage Configuration](#storage-configuration)
  - [Example: Full Configuration](#example-full-configuration)
  - [Provider Templates](#provider-templates)
- [brainiak.profiles.yaml](#brainiakprofilesyaml)
  - [Profile Schema](#profile-schema)
  - [Skill Filter Schema](#skill-filter-schema)
  - [Tool Config Schema](#tool-config-schema)
  - [Example: Project Profiles](#example-project-profiles)
  - [Loading Paths](#loading-paths)
- [brainiak.policies.yaml](#brainiakpoliciesyaml)
  - [Policies Schema](#policies-schema)
  - [Secret Policies](#secret-policies)
  - [Provider Policies](#provider-policies)
  - [Tool Policies](#tool-policies)
  - [Routing Policies](#routing-policies)
  - [Example: Full Policy Configuration](#example-full-policy-configuration)
- [.brainiakignore](#brainiakignore)
  - [Syntax](#syntax)
  - [How It Affects Indexing](#how-it-affects-indexing)
  - [Example](#example-1)
- [Environment Variables](#environment-variables)
  - [Logging](#logging)
  - [Data & Storage](#data--storage)
  - [Authentication Tokens](#authentication-tokens)
  - [Runtime Mode](#runtime-mode)
  - [Provider API Keys](#provider-api-keys)
  - [Supabase Sync](#supabase-sync)
  - [Profiles](#profiles)
  - [Feature Flags](#feature-flags)
- [Data Directory](#data-directory)
  - [Default Location](#default-location)
  - [Directory Structure](#directory-structure)
  - [Changing the Location](#changing-the-location)
- [Model Aliases](#model-aliases)
  - [Alias Naming Convention](#alias-naming-convention)
  - [Alias Resolution Order](#alias-resolution-order)
  - [Example: Mapping an Alias to a Provider](#example-mapping-an-alias-to-a-provider)

---

## Configuration Files Overview

| File | Purpose | Format | Default Location |
|------|---------|--------|-----------------|
| `brainiak.providers.yaml` | Provider definitions, models, and aliases | YAML | Project root or `~/.brainiak/` |
| `brainiak.profiles.yaml` | Per-project stack, rules, skills, and tool profiles | YAML | `~/.brainiak/profiles.yaml` (see `BRAINIAK_PROFILES_PATH`) |
| `brainiak.policies.yaml` | Data governance: secrets, providers, tools, routing | YAML | Project root |
| `.brainiakignore` | Files/directories to exclude from indexing | gitignore-style | Any project root |
| `.env` / `.env.example` | Runtime environment variables | Key=Value | Project root |

---

## brainiak.providers.yaml

This file defines the LLM providers, their capabilities, custom headers, and
model aliases that the Brainiak Gateway uses internally. API keys are **never**
stored in this file — they are read from environment variables referenced by
`api_key_env`.

### Provider Schema

```yaml
providers:
  <provider_id>:              # Unique identifier for this provider
    base_url: <string>        # Required — API endpoint URL
    api_key_env: <string>     # Required — env var name containing the API key
    kind: <string>            # Optional — provider compatibility type (default: "openai_compatible")
    default_headers:          # Optional — HTTP headers sent with every request
      <header>: <value>
    models:                   # Required — map of model name → model config
      <model_id>:
        upstream_model: <string>     # Required — actual model name on the provider's API
        reasoning_effort: <string>   # Optional — "low", "medium", "high"
        websearch_provider: <string> # Optional — "native", "exa"
        max_completion_tokens: <int> # Optional — token limit

aliases:                      # Optional — friendly names that map to provider+model
  brainiak/<workspace>/<task>:
    provider: <string>        # Required — references a provider_id above
    model: <string>           # Required — references a model_id within that provider
    workspace_id: <string>    # Optional — scopes the alias to a specific workspace
```

#### Field Descriptions

| Field | Required | Type | Description |
|-------|----------|------|-------------|
| `providers` | Yes | map | Top-level container for all provider definitions |
| `provider_id` | Yes | string | Unique identifier used in aliases and routing |
| `base_url` | Yes | string | The API endpoint URL (e.g. `https://api.openai.com/v1`) |
| `api_key_env` | Yes | string | Name of the environment variable holding the API key |
| `kind` | No | string | Provider type for adapter selection (see table below) |
| `default_headers` | No | map | HTTP headers added to every request to this provider |
| `models` | Yes | map | Collection of model definitions |
| `model_id` | Yes | string | Local identifier used in aliases |
| `upstream_model` | Yes | string | The actual model string sent to the provider API |
| `reasoning_effort` | No | string | For reasoning models: `"low"`, `"medium"`, or `"high"` |
| `websearch_provider` | No | string | For Umans: `"native"` or `"exa"` web search backend |
| `max_completion_tokens` | No | integer | Maximum tokens in the completion response |
| `aliases` | No | map | Named aliases for routing requests |
| `provider` | Yes | string | References a `provider_id` from the providers map |
| `model` | Yes | string | References a `model_id` from the referenced provider |
| `workspace_id` | No | string | Scopes the alias to a specific workspace |

### Provider Kind Values

| Kind | Description | Example Provider |
|------|-------------|-----------------|
| `openai_compatible` | OpenAI-compatible `/v1/chat/completions` API | Umans, Ollama, vLLM, LiteLLM |
| `openai` | Native OpenAI API with full feature support | OpenAI |
| `openrouter` | OpenRouter API with model routing | OpenRouter |
| `anthropic` | Anthropic Messages API | Anthropic Claude |
| `google` | Google Generative Language API | Google Gemini |
| `azure` | Azure OpenAI Service | Azure OpenAI |

### Model Schema

Each model entry supports the following fields:

```yaml
models:
  <model_id>:
    upstream_model: "gpt-4o"        # Sent in the API request body
    max_completion_tokens: 16384     # Hard limit on response length
    reasoning_effort: "medium"       # For o-series, Claude Opus, etc.
    websearch_provider: "native"     # Umans-specific: web search backend
```

**Valid `reasoning_effort` values:**

- `"low"` — minimal reasoning, faster responses
- `"medium"` — balanced reasoning
- `"high"` — deep reasoning, slower but more thorough

### Alias Schema

Aliases provide a stable, semantic name for routing requests to a specific
provider and model combination.

```yaml
aliases:
  brainiak/my-project/chat:
    provider: "openai"
    model: "gpt-4o"
    workspace_id: "my-project"
```

| Field | Required | Type | Description |
|-------|----------|------|-------------|
| `provider` | Yes | string | Must match a key in the `providers` map |
| `model` | Yes | string | Must match a key in the target provider's `models` map |
| `workspace_id` | No | string | Restricts alias to a specific workspace scope |

### Storage Configuration

The `brainiak.providers.yaml` file can also include an optional `storage`
section for configuring the gateway's database:

```yaml
storage:
  path: ~/.brainiak/gateway.db       # SQLite database path
  encrypted: false                    # Whether the database is encrypted
  retention_days: 30                  # Data retention period in days
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `path` | string | `~/.brainiak/gateway.db` | Location of the SQLite database. Overridden by `BRAINIAK_STORAGE_PATH` env var |
| `encrypted` | boolean | `false` | When true, the gateway expects an encrypted SQLite database |
| `retention_days` | integer | `30` | Records older than this threshold are eligible for cleanup |

### Example: Full Configuration

```yaml
providers:
  umans:
    base_url: "https://api.code.umans.ai/v1"
    api_key_env: "UMANS_API_KEY"
    kind: "openai_compatible"
    default_headers:
      X-Umans-Websearch-Provider: "native"
    models:
      kimi-debugger:
        upstream_model: "umans-kimi-k2.7"
        reasoning_effort: "medium"
        websearch_provider: "native"
        max_completion_tokens: 12000
      kimi-research:
        upstream_model: "umans-kimi-k2.7"
        reasoning_effort: "high"
        websearch_provider: "exa"
        max_completion_tokens: 32000

  openrouter:
    base_url: "https://openrouter.ai/api/v1"
    api_key_env: "OPENROUTER_API_KEY"
    kind: "openrouter"
    default_headers:
      HTTP-Referer: "http://localhost"
      X-Title: "Brainiak Gateway"
    models:
      deepseek-flash:
        upstream_model: "deepseek/deepseek-v4-flash:nitro"
        max_completion_tokens: 16000

aliases:
  brainiak/home_app/debug:
    provider: "umans"
    model: "kimi-debugger"
    workspace_id: "home_app"
  brainiak/llm-worker/fast:
    provider: "openrouter"
    model: "deepseek-flash"
    workspace_id: "llm-worker"
```

### Provider Templates

See [`docs/provider-templates.md`](provider-templates.md) for ready-to-use
configuration blocks for:

- [OpenAI](provider-templates.md#openai)
- [Anthropic Claude](provider-templates.md#anthropic-claude)
- [Google Gemini](provider-templates.md#google-gemini)
- [Ollama (Local)](provider-templates.md#ollama-local)
- [Azure OpenAI](provider-templates.md#azure-openai)
- [Custom OpenAI-Compatible](provider-templates.md#custom-openai-compatible)

Each template includes the exact YAML block, required environment variables,
model alias mapping table, and CLI usage instructions.

---

## brainiak.profiles.yaml

This file defines per-project configuration for the Brainiak Gateway. Each
project profile specifies the stack, rules, skills, and tools that Brainiak
should inject when the workspace is active.

### Profile Schema

```yaml
projects:
  <project_id>:              # Unique identifier used internally
    root: <string>           # Required — absolute path to the project root
    stack: [<string>, ...]   # Optional — technology stack tags
    rules: [<string>, ...]   # Optional — rule files to apply
    skills:
      include: [<string>, ...]  # Optional — skill name patterns to include
      exclude: [<string>, ...]  # Optional — skill name patterns to exclude
    tools:
      profile: <string>      # Optional — tool profile name
```

#### Field Descriptions

| Field | Required | Type | Description |
|-------|----------|------|-------------|
| `projects` | Yes | map | Top-level container for all project profiles |
| `project_id` | Yes | string | Map key used as the profile ID (populated automatically into `id` field) |
| `root` | Yes | string | Absolute filesystem path to the project root |
| `stack` | No | string[] | Technology stack identifiers (e.g. `rust`, `nextjs`, `tauri`, `convex`) |
| `rules` | No | string[] | Relative paths to rule/instruction files (e.g. `AGENTS.md`, `.github/copilot-instructions.md`) |
| `skills.include` | No | string[] | Glob patterns for skills to include. If empty, all skills are included |
| `skills.exclude` | No | string[] | Glob patterns for skills to exclude. Applied after include filtering |
| `tools.profile` | No | string | Tool profile name (e.g. `"web-dev"`, `"systems-dev"`) |

### Skill Filter Schema

The `skills` block supports `include` and `exclude` patterns. Both support
`*` wildcards (e.g. `ckm-*` matches all skills starting with `ckm-`).

```yaml
skills:
  include:
    - rust-patterns
    - testing
  exclude:
    - ckm-*
    - pdf
```

**Filter logic:**
1. If `include` is **non-empty**, only skills matching at least one include
   pattern are candidates.
2. If `include` is **empty**, all installed skills are candidates.
3. Exclude patterns are then applied — any candidate matching an exclude
   pattern is removed.

### Tool Config Schema

```yaml
tools:
  profile: "systems-dev"     # Named tool profile from the tool registry
```

The tool profile determines which set of tools (read_file, write_file,
run_command, etc.) are available to the agent in this workspace context.
Profiles are defined in the tool registry and map to access control rules.

### Example: Project Profiles

```yaml
projects:
  # React + full-stack web application
  home_app:
    root: "C:/Users/you/Projects/home_app"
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
        - tdd-workflow
      exclude:
        - ckm-*
    tools:
      profile: "web-dev"

  # Rust + desktop application
  brainiak:
    root: "C:/Users/you/Projects/Brainiak_Memory_System"
    stack:
      - rust
      - react
      - tauri
    rules:
      - AGENTS.md
    skills:
      include:
        - rust-patterns
        - testing
        - debugging
      exclude:
        - ckm-*
    tools:
      profile: "systems-dev"
```

### Loading Paths

Profiles are loaded from the path specified by the `BRAINIAK_PROFILES_PATH`
environment variable. If not set, the default is:

```
~/.brainiak/profiles.yaml
```

The file is loaded at gateway startup. If the file does not exist, the gateway
proceeds with an empty profile set (no project-specific configuration is
applied).

---

## brainiak.policies.yaml

This file defines declarative policies for the Brainiak Gateway. It controls
how secrets, providers, tools, and routing are handled at startup.

Load this file with:

```bash
brainiak gateway serve --policies brainiak.policies.yaml
```

### Policies Schema

```yaml
policies:
  secrets:                   # Secret detection and handling
    <secret_type>: <action>  # Maps secret category → action
  providers:                 # Provider-level controls
    remote:                  # Remote (cloud) provider configuration
      <setting>: <value>
    local:                   # Local provider configuration
      <setting>: <value>
  tools:                     # Per-tool access control
    <tool_name>:             # Tool identifier
      action: <action>       # Access action (allow, redact, ask_approval, block)
  routing:                   # Request routing rules
    <rule_name>:             # Rule identifier
      action: <action>       # Routing action
      risk_threshold: <float>    # Risk score trigger threshold
      context_size_threshold: <int>  # Context size trigger (characters)
```

### Secret Policies

Controls what happens when secrets are detected in requests/responses.

```yaml
policies:
  secrets:
    default: redact           # Default action for any detected secret
    private_keys: block       # Private keys are always blocked from remote providers
    env_files: redact         # .env file contents are redacted
    database_urls: redact     # Database connection strings are redacted
```

| Policy | Action | Description |
|--------|--------|-------------|
| `default` | `redact` | Catch-all action for unrecognised secret types |
| `private_keys` | `block` | SSH and PGP private keys — never sent remotely |
| `env_files` | `redact` | `.env` file contents replaced with placeholders |
| `database_urls` | `redact` | Database connection strings replaced with placeholders |

### Provider Policies

Controls what information is allowed to leave the local machine.

```yaml
policies:
  providers:
    remote:
      allow_redacted: true       # Placeholder values can be sent to cloud providers
      allow_raw_secrets: false   # Raw secrets are never sent to remote providers
    local:
      allow_sensitive_context: true  # Local providers can process sensitive data
```

| Setting | Type | Default | Description |
|---------|------|---------|-------------|
| `remote.allow_redacted` | boolean | `true` | Allow redacted (placeholder) secrets to pass through to remote providers |
| `remote.allow_raw_secrets` | boolean | `false` | When true, raw secret values can be sent to remote providers |
| `local.allow_sensitive_context` | boolean | `true` | Local providers (Ollama, etc.) can receive sensitive context |

### Tool Policies

Controls what happens when specific tools are invoked.

```yaml
policies:
  tools:
    delete_file:
      action: ask_approval
    read_env:
      action: redact
    deploy:
      action: ask_approval
    run_command:
      action: ask_approval
    write_file:
      action: allow
    read_file:
      action: allow
```

**Available actions:**

| Action | Description |
|--------|-------------|
| `allow` | Tool executes without restriction |
| `redact` | Tool executes but sensitive content is redacted |
| `ask_approval` | Tool pauses and requests user confirmation before executing |
| `block` | Tool is rejected outright |

### Routing Policies

Controls how requests are routed based on characteristics.

```yaml
policies:
  routing:
    secret_heavy:
      action: local_only
      risk_threshold: 0.7
    large_context:
      action: summarize
      risk_threshold: 0.5
      context_size_threshold: 10000
```

| Rule | Action | Risk Threshold | Description |
|------|--------|---------------|-------------|
| `secret_heavy` | `local_only` | 0.7 | Requests with high secret content routed to local provider only |
| `large_context` | `summarize` | 0.5 | Context >10K characters is summarised before forwarding |

### Example: Full Policy Configuration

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
    run_command:
      action: ask_approval
    write_file:
      action: allow
    read_file:
      action: allow

  routing:
    secret_heavy:
      action: local_only
      risk_threshold: 0.7
    large_context:
      action: summarize
      risk_threshold: 0.5
      context_size_threshold: 10000
```

---

## .brainiakignore

The `.brainiakignore` file specifies files and directories that Brainiak should
exclude from indexing and memory processing. It uses the same syntax as
`.gitignore`.

**If this file does not exist at a project root, no project-specific ignore
rules are applied.** Global ignore patterns may still be configured in the
data directory.

### Syntax

- Blank lines and lines starting with `#` are ignored (comments).
- Each non-comment line is a glob pattern.
- Patterns without a `/` match files anywhere in the project tree.
- Patterns starting with `/` are anchored to the project root.
- Patterns ending with `/` match directories only.
- `!` prefix negates a pattern (re-include a previously excluded file).
- `*` matches any sequence of characters except `/`.
- `**` matches any sequence of characters including `/`.

### How It Affects Indexing

- Files matching any `.brainiakignore` pattern are **skipped** during indexing.
- The ignore rules are applied **per root** — each workspace root can have its
  own `.brainiakignore`.
- Ignored files are not included in embeddings, not stored in memory episodes,
  and not returned in search results.
- Ignore rules are respected by the file watcher (if enabled via
  `BRAINIAK_FILE_WATCHER`), preventing re-indexing of ignored files when they
  change.

### Example

```gitignore
# Compiled outputs
target/
dist/
build/
node_modules/

# Environment files
.env
.env.local
.env.*.local

# IDE files
.vscode/
.idea/
*.swp
*.swo

# Large data files
*.db
*.sqlite
*.csv
*.parquet

# Logs
*.log
logs/

# OS files
.DS_Store
Thumbs.db

# Re-include a specific file that would otherwise be ignored
!important.env.template
```

---

## Environment Variables

Environment variables override defaults set in `brainiak.providers.yaml` and
`brainiak.storage.yaml` at runtime. Copy `.env.example` to `.env` and customise:

```bash
cp .env.example .env
```

### Logging

| Variable | Default | Description |
|----------|---------|-------------|
| `RUST_LOG` | `info` | Logging level: `trace`, `debug`, `info`, `warn`, `error` |

### Data & Storage

| Variable | Default | Description |
|----------|---------|-------------|
| `BRAINIAK_DATA_DIR` | `~/.brainiak` | Override the default data directory location |
| `BRAINIAK_STORAGE_PATH` | `~/.brainiak/storage.db` | Override the storage database path |

### Authentication Tokens

| Variable | Default | Description |
|----------|---------|-------------|
| `BRAINIAK_MCP_TOKEN` | (auto-generated) | Token for MCP server authentication |
| `BRAINIAK_GATEWAY_TOKEN` | (none) | Token for Gateway API authentication |
| `BRAINIAK_HEALTH_TOKEN_SECRET` | (none) | Secret used to sign health-check tokens |

### Runtime Mode

| Variable | Default | Description |
|----------|---------|-------------|
| `BRAINIAK_MODE` | `local` | Auth mode: `"local"` for offline, `"online"` for multi-device auth |

### Provider API Keys

| Variable | Required | Description |
|----------|----------|-------------|
| `UMANS_API_KEY` | Yes (default) | Umans API key for the default provider |
| `OPENROUTER_API_KEY` | Yes (default) | OpenRouter API key for model routing |
| `ANTHROPIC_API_KEY` | Yes (default) | Anthropic API key for Claude models |
| `OPENAI_API_KEY` | Optional | OpenAI API key (add to `brainiak.providers.yaml` first) |
| `GOOGLE_API_KEY` | Optional | Google AI API key for Gemini models |
| `OLLAMA_BASE_URL` | `http://localhost:11434` | Ollama server URL for local LLMs |

Provider API keys are referenced by the `api_key_env` field in
`brainiak.providers.yaml`. The gateway resolves them at runtime via
`std::env::var()`. If a referenced environment variable is not set, the
corresponding provider is unavailable.

### Supabase Sync

Required when using `brainiak sync` for multi-device data synchronisation.

| Variable | Default | Description |
|----------|---------|-------------|
| `SUPABASE_URL` | (none) | Supabase project URL (e.g. `https://abcdefghijklm.supabase.co`) |
| `SUPABASE_SERVICE_ROLE_KEY` | (none) | Service role key for admin-level database access |
| `SUPABASE_ANON_KEY` | (none) | Anonymous key for client-side authentication |
| `SUPABASE_BACKUP_BUCKET` | `brainiak-backups` | Storage bucket name for backup files |

### Profiles

| Variable | Default | Description |
|----------|---------|-------------|
| `BRAINIAK_PROFILES_PATH` | `~/.brainiak/profiles.yaml` | Override the default profiles file path |

### Feature Flags

| Variable | Default | Description |
|----------|---------|-------------|
| `BRAINIAK_BITNET_ENABLED` | `0` | Enable Bitnet inference backend (set to `"1"`) |
| `BRAINIAK_EMBED_INDEX` | `hybrid` | Embed index strategy: `"hybrid"`, `"vector"`, or `"keyword"` |
| `BRAINIAK_FILE_WATCHER` | `0` | Enable automatic re-indexing on file changes (set to `"1"`) |

---

## Data Directory

### Default Location

All persistent data is stored at:

```
~/.brainiak/
```

On Windows, `~` resolves to `%USERPROFILE%` (typically `C:\Users\<you>`).

### Directory Structure

```
~/.brainiak/
├── agents/          # AI agent definitions and configurations
├── audit/           # Audit log files for security events
├── backups/         # Database backup files
├── global/          # Global (cross-workspace) configuration
├── logs/            # Application log files
├── secrets/         # Encrypted secret key files (e.g. backup.key)
├── subagents/       # Subagent definitions and configurations
├── workspaces/      # Per-workspace data and configuration
├── profiles.yaml    # Project profiles (if placed here)
├── storage.db       # SQLite database for persistent storage
└── gateway.db       # Gateway SQLite database (if not overridden)
```

Each subdirectory serves a specific purpose:

| Directory | Purpose |
|-----------|---------|
| `agents/` | Agent definitions with skills, tools, and behaviour configuration |
| `audit/` | Security audit logs tracking access and policy enforcement events |
| `backups/` | Database and configuration backups for disaster recovery |
| `global/` | Global settings applied across all workspaces |
| `logs/` | Application and gateway runtime logs |
| `secrets/` | Encrypted secret files (never stored inside SQLite) |
| `subagents/` | Specialised subagent definitions for multi-agent workflows |
| `workspaces/` | Per-workspace indexed memory, episodes, and configuration |

### Changing the Location

Set the `BRAINIAK_DATA_DIR` environment variable to override the default:

```bash
# PowerShell
$env:BRAINIAK_DATA_DIR = "D:/brainiak-data"

# Bash
export BRAINIAK_DATA_DIR=/mnt/data/brainiak
```

When set, all data directories (`workspaces/`, `logs/`, `secrets/`, `audit/`,
etc.) are created relative to this path instead of `~/.brainiak/`.

---

## Model Aliases

Model aliases provide a stable, semantic naming layer that decouples the
user-facing model name from the upstream provider's model identifier.

### Alias Naming Convention

Aliases follow a three-part naming convention:

```
brainiak/<workspace>/<task>
```

| Part | Description | Example |
|------|-------------|---------|
| `brainiak` | Fixed prefix identifying this as a Brainiak alias | `brainiak` |
| `workspace` | The workspace or project scope | `home_app`, `llm-worker`, `global` |
| `task` | The intended use case | `chat`, `debug`, `research`, `fast`, `reasoning` |

### Alias Resolution Order

When a request arrives with an alias, the gateway resolves it as follows:

1. Look up the alias in the `aliases` map from `brainiak.providers.yaml`.
2. Find the referenced `provider` in the `providers` map.
3. Find the referenced `model` within that provider's `models` map.
4. Resolve the API key from the environment variable named by `api_key_env`.

```rust
// Pseudocode for the resolution logic:
let alias_cfg = aliases.get("brainiak/home_app/debug")?;
let provider_cfg = providers.get(&alias_cfg.provider)?;
let model_cfg = provider_cfg.models.get(&alias_cfg.model)?;
let api_key = std::env::var(&provider_cfg.api_key_env).ok()?;
```

If the alias is not found, the gateway returns an error. If the referenced
provider or model is missing, resolution fails. If the `api_key_env` variable
is not set, the provider is considered unavailable.

### Example: Mapping an Alias to a Provider

Given this configuration:

```yaml
providers:
  umans:
    base_url: "https://api.code.umans.ai/v1"
    api_key_env: "UMANS_API_KEY"
    kind: "openai_compatible"
    models:
      kimi-debugger:
        upstream_model: "umans-kimi-k2.7"
        reasoning_effort: "medium"
        max_completion_tokens: 12000

aliases:
  brainiak/my-project/debug:
    provider: "umans"
    model: "kimi-debugger"
    workspace_id: "my-project"
```

The alias `brainiak/my-project/debug` resolves to:

| Property | Value |
|----------|-------|
| Provider | `umans` |
| Base URL | `https://api.code.umans.ai/v1` |
| API Key | from env var `UMANS_API_KEY` |
| Upstream Model | `umans-kimi-k2.7` |
| Reasoning Effort | `medium` |
| Max Completion Tokens | `12000` |

The caller only needs to know the alias name — all provider routing, API key
resolution, and model mapping happens transparently inside the gateway.