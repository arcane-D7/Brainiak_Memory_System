# Provider Templates

These templates target the gateway YAML schema in `crates/brainiak-gateway/src/config.rs`. API keys stay in environment variables.

## OpenAI-compatible

```yaml
providers:
  openai:
    base_url: "https://api.openai.com/v1"
    api_key_env: "OPENAI_API_KEY"
    kind: "openai_compatible"
    models:
      default:
        upstream_model: "gpt-4o-mini"
aliases:
  brainiak/global/default:
    provider: "openai"
    model: "default"
```

## Ollama

```yaml
providers:
  ollama:
    base_url: "http://127.0.0.1:11434/v1"
    api_key_env: "OLLAMA_API_KEY"
    kind: "openai_compatible"
    models:
      coder:
        upstream_model: "qwen2.5-coder:7b"
aliases:
  brainiak/local/coder:
    provider: "ollama"
    model: "coder"
```

## OpenRouter

```yaml
providers:
  openrouter:
    base_url: "https://openrouter.ai/api/v1"
    api_key_env: "OPENROUTER_API_KEY"
    kind: "openrouter"
    default_headers:
      HTTP-Referer: "http://localhost"
      X-Title: "Brainiak Gateway"
    models:
      fast:
        upstream_model: "deepseek/deepseek-v4-flash:nitro"
aliases:
  brainiak/global/fast:
    provider: "openrouter"
    model: "fast"
```

## Anthropic adapter

```yaml
providers:
  anthropic:
    base_url: "https://api.anthropic.com/v1"
    api_key_env: "ANTHROPIC_API_KEY"
    kind: "anthropic"
    default_headers:
      anthropic-version: "2023-06-01"
    models:
      default:
        upstream_model: "claude-sonnet"
```

## Start the gateway

```bash
set OPENAI_API_KEY=...
brainiak gateway serve --addr 127.0.0.1:7748 --config brainiak.providers.yaml
```

On PowerShell, use `$env:OPENAI_API_KEY = "..."`. Prefer environment variables or a secret manager; do not commit credentials to YAML.

The CLI's SQLite provider command (`brainiak model add`) is a separate registry from gateway YAML. See [configuration reference](configuration-reference.md) and [CLI reference](cli-reference.md).
