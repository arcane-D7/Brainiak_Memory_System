# Configuration Reference

## Local data directory

The CLI and desktop app use `~/.brainiak/` as the default home directory:

```text
~/.brainiak/
  auth.db
  global/
  workspaces/<workspace-id>/
  logs/
  secrets/backup.key
  backups/
```

The REST API key is stored in `auth.db`. The workspace index and incremental file-hash cache are stored below the workspace directory. The gateway has a separate SQLite path, normally `~/.brainiak/gateway.db`.

## Gateway provider YAML

`brainiak.providers.yaml` is loaded only when passed to the gateway:

```bash
brainiak gateway serve --config brainiak.providers.yaml
```

The schema is defined in `crates/brainiak-gateway/src/config.rs`:

```yaml
providers:
  provider-id:
    base_url: "https://api.example/v1"
    api_key_env: "EXAMPLE_API_KEY"
    kind: "openai_compatible"
    default_headers:
      X-Example: "value"
    models:
      local-name:
        upstream_model: "provider-model-name"
        reasoning_effort: "medium"
        websearch_provider: "native"
        max_completion_tokens: 12000

aliases:
  brainiak/workspace/task:
    provider: "provider-id"
    model: "local-name"
    workspace_id: "workspace"

storage:
  path: "C:/path/to/gateway.db"
  encrypted: false
  retention_days: 30
```

API keys are read from the environment variable named by `api_key_env`; they are not stored in YAML. Gateway storage path precedence is `BRAINIAK_STORAGE_PATH`, `storage.path`, then `~/.brainiak/gateway.db`. The `encrypted` and `retention_days` fields are configuration metadata; storage opening itself uses the existing SQLite backend.

Provider kinds used by the gateway configuration include `openai_compatible`, `openrouter`, and `anthropic`; the CLI's SQLite provider registry has its own accepted kinds, documented in [the CLI reference](cli-reference.md).

## Gateway policy YAML

`brainiak.policies.yaml` is loaded with:

```bash
brainiak gateway serve --policies brainiak.policies.yaml
```

The top-level shape is:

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
    write_file:
      action: allow
    run_command:
      action: ask_approval
  routing:
    secret_heavy:
      action: local_only
      risk_threshold: 0.7
    large_context:
      action: summarize
      risk_threshold: 0.5
      context_size_threshold: 10000
```

Supported policy actions are `allow`, `block`, `redact`, `local_only`, `summarize`, and `ask_approval`.

## Project profiles

The gateway CLI accepts `--profiles <path>`, but the current command path logs that profile loading is not implemented yet. Do not treat `brainiak.profiles.yaml` as active gateway behavior until that implementation changes.

## Workspace indexing

Create a `.brainiakignore` in a workspace root to add ignore patterns. The indexer also respects Git ignore, global Git ignore, and Git exclude rules. Files larger than 1 MiB are indexed as metadata but skip symbol parsing to limit memory use.

## Environment variables

| Variable                    | Surface        | Effect                                                  |
| --------------------------- | -------------- | ------------------------------------------------------- |
| `BRAINIAK_MODE`             | API/MCP        | Default auth mode when no explicit `--mode` is supplied |
| `BRAINIAK_MCP_TOKEN`        | MCP            | Optional HTTP/stdio shared token                        |
| `BRAINIAK_GATEWAY_TOKEN`    | Gateway        | Enables gateway Bearer auth                             |
| `BRAINIAK_TRUSTED_PROXIES`  | REST API       | Enables trusted `X-Forwarded-For` parsing               |
| `BRAINIAK_STORAGE_PATH`     | Gateway        | Overrides gateway SQLite path                           |
| `BRAINIAK_PROFILES_PATH`    | CLI profiles   | Overrides the saved CLI profile path                    |
| Provider-specific variables | Models/gateway | Supply values referenced by `api_key_env` or `env:NAME` |
