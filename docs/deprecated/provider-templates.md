# Provider Templates

This document provides ready-to-use configuration templates for common AI providers. Each template matches the schema used by `brainiak.providers.yaml` and shows the exact YAML block plus required environment variables.

For a walkthrough on the initial setup, see [Getting Started](getting-started.md).

---

## Table of Contents

- [OpenAI](#openai)
- [Anthropic Claude](#anthropic-claude)
- [Google Gemini](#google-gemini)
- [Ollama (Local)](#ollama-local)
- [Azure OpenAI](#azure-openai)
- [Custom OpenAI-Compatible](#custom-openai-compatible)

---

## OpenAI

```yaml
# ~/.config/brainiak/providers.d/openai.yaml
providers:
  openai:
    base_url: "https://api.openai.com/v1"
    api_key_env: "OPENAI_API_KEY"
    kind: "openai"
    models:
      gpt-4o:
        upstream_model: "gpt-4o"
        max_completion_tokens: 16384
      gpt-4o-mini:
        upstream_model: "gpt-4o-mini"
        max_completion_tokens: 16384
      o3-mini:
        upstream_model: "o3-mini"
        reasoning_effort: "medium"
        max_completion_tokens: 10000
      o4-mini:
        upstream_model: "o4-mini"
        reasoning_effort: "high"
        max_completion_tokens: 10000
      gpt-4.1:
        upstream_model: "gpt-4.1"
        max_completion_tokens: 16000

aliases:
  brainiak/my-project/chat:
    provider: "openai"
    model: "gpt-4o"
    workspace_id: "my-project"
  brainiak/my-project/fast:
    provider: "openai"
    model: "gpt-4o-mini"
    workspace_id: "my-project"
  brainiak/my-project/reasoning:
    provider: "openai"
    model: "o3-mini"
    workspace_id: "my-project"
```

### Required environment variables

| Variable | Description |
|----------|-------------|
| `OPENAI_API_KEY` | Your OpenAI API key — [get one here](https://platform.openai.com/api-keys) |

### Model alias mapping

| Alias | Upstream model | Use case |
|-------|---------------|----------|
| `gpt-4o` | `gpt-4o` | General-purpose chat, code generation |
| `gpt-4o-mini` | `gpt-4o-mini` | Fast, cheap tasks, classification |
| `o3-mini` | `o3-mini` | Reasoning-heavy tasks (math, logic) |
| `o4-mini` | `o4-mini` | Higher-effort reasoning |
| `gpt-4.1` | `gpt-4.1` | Long-context tasks (1M tokens) |

### Notes

- **Rate limits**: Tier 1: 5,000 RPM / 1M TPM on `gpt-4o`; higher tiers unlock more.
- **Pricing**: `gpt-4o-mini` is ~30× cheaper than `gpt-4o`. Use `o3-mini` for reasoning instead of `gpt-4o` prompt-chaining.
- **Reasoning models**: `o3-mini` and `o4-mini` support `reasoning_effort` (`low` / `medium` / `high`).
- **Vision**: `gpt-4o`, `gpt-4.1`, and `o4-mini` accept image inputs via standard OpenAI message format.

### CLI usage

```bash
export OPENAI_API_KEY="sk-..."
brainiak mcp start
# Now use alias: brainiak/my-project/chat
```

---

## Anthropic Claude

```yaml
providers:
  anthropic:
    base_url: "https://api.anthropic.com/v1"
    api_key_env: "ANTHROPIC_API_KEY"
    kind: "anthropic"
    default_headers:
      anthropic-version: "2023-06-01"
    models:
      claude-sonnet:
        upstream_model: "claude-sonnet-4-20250514"
        max_completion_tokens: 16000
      claude-opus:
        upstream_model: "claude-opus-4-8"
        max_completion_tokens: 16000
      claude-haiku:
        upstream_model: "claude-haiku-3-5-20241022"
        max_completion_tokens: 8000

aliases:
  brainiak/my-project/chat:
    provider: "anthropic"
    model: "claude-sonnet"
    workspace_id: "my-project"
  brainiak/my-project/reasoning:
    provider: "anthropic"
    model: "claude-opus"
    workspace_id: "my-project"
  brainiak/my-project/fast:
    provider: "anthropic"
    model: "claude-haiku"
    workspace_id: "my-project"
```

### Required environment variables

| Variable | Description |
|----------|-------------|
| `ANTHROPIC_API_KEY` | Your Anthropic API key — [get one here](https://console.anthropic.com/) |

### Model alias mapping

| Alias | Upstream model | Use case |
|-------|---------------|----------|
| `claude-sonnet` | `claude-sonnet-4-20250514` | Best balance of speed + quality |
| `claude-opus` | `claude-opus-4-8` | Deep reasoning, complex analysis |
| `claude-haiku` | `claude-haiku-3-5-20241022` | Fast classification, simple tasks |

### Notes

- **Rate limits**: Claude Sonnet typically 2,000 RPM / 200K TPM (Tier 1). Opus is lower (~500 RPM).
- **Pricing**: Haiku is ~1/10th the cost of Sonnet. Opus is ~2× Sonnet.
- **Anthropic version header**: The `anthropic-version: "2023-06-01"` header is required by the Anthropic API. Keep it as-is.
- **Extended thinking**: Claude Opus supports extended thinking — configure via `thinking` parameter on the client side.
- **Vision**: All three models accept image inputs out of the box.

### CLI usage

```bash
export ANTHROPIC_API_KEY="sk-ant-..."
brainiak mcp start
# Now use alias: brainiak/my-project/chat
```

---

## Google Gemini

```yaml
providers:
  google:
    base_url: "https://generativelanguage.googleapis.com/v1beta"
    api_key_env: "GOOGLE_API_KEY"
    kind: "google"
    models:
      gemini-flash:
        upstream_model: "gemini-2.0-flash"
        max_completion_tokens: 8192
      gemini-pro:
        upstream_model: "gemini-2.0-pro-exp-02-05"
        max_completion_tokens: 8192
      gemini-flash-lite:
        upstream_model: "gemini-2.0-flash-lite"
        max_completion_tokens: 8192

aliases:
  brainiak/my-project/chat:
    provider: "google"
    model: "gemini-flash"
    workspace_id: "my-project"
  brainiak/my-project/deep:
    provider: "google"
    model: "gemini-pro"
    workspace_id: "my-project"
```

### Required environment variables

| Variable | Description |
|----------|-------------|
| `GOOGLE_API_KEY` | Your Google AI API key — [get one here](https://aistudio.google.com/apikey) |

### Model alias mapping

| Alias | Upstream model | Use case |
|-------|---------------|----------|
| `gemini-flash` | `gemini-2.0-flash` | Fast, cost-effective chat |
| `gemini-pro` | `gemini-2.0-pro-exp-02-05` | Complex reasoning, long context (1M tokens) |
| `gemini-flash-lite` | `gemini-2.0-flash-lite` | Bulk processing, low-cost tasks |

### Notes

- **Rate limits**: Flash: 1,500 RPD; Pro: 50 RPD (free tier). Paid tier unlocks substantially higher limits.
- **Pricing**: Flash is extremely cost-effective at $0.10/1M input tokens. Flash-Lite is even cheaper.
- **Free tier**: Gemini offers a generous free tier — great for prototyping before upgrading.
- **Context window**: Gemini 2.0 Pro supports up to **1M tokens** of context, the largest of any provider.
- **Multimodal**: All Gemini models accept text, images, audio, and video.

### CLI usage

```bash
export GOOGLE_API_KEY="AIza..."
brainiak mcp start
# Now use alias: brainiak/my-project/chat
```

---

## Ollama (Local)

```yaml
providers:
  ollama:
    base_url: "http://localhost:11434/v1"
    api_key_env: ""  # Ollama runs locally — no API key needed
    kind: "openai_compatible"
    models:
      llama3:
        upstream_model: "llama3.1:70b"
        max_completion_tokens: 4096
      codellama:
        upstream_model: "codellama:34b"
        max_completion_tokens: 4096
      mistral:
        upstream_model: "mistral:7b"
        max_completion_tokens: 4096
      deepseek-coder:
        upstream_model: "deepseek-coder-v2:16b"
        max_completion_tokens: 4096

aliases:
  brainiak/my-project/local-chat:
    provider: "ollama"
    model: "llama3"
    workspace_id: "my-project"
  brainiak/my-project/local-code:
    provider: "ollama"
    model: "codellama"
    workspace_id: "my-project"
  brainiak/my-project/local-fast:
    provider: "ollama"
    model: "mistral"
    workspace_id: "my-project"
```

### Required environment variables

None — `api_key_env` is left empty for local-only setups. If you run Ollama behind an auth proxy, set `api_key_env` to your auth token variable.

### Model alias mapping

| Alias | Upstream model | Use case |
|-------|---------------|----------|
| `llama3` | `llama3.1:70b` | General-purpose local LLM |
| `codellama` | `codellama:34b` | Code completion, refactoring |
| `mistral` | `mistral:7b` | Fast responses, smaller footprint |
| `deepseek-coder` | `deepseek-coder-v2:16b` | Code generation, reasoning |

### Notes

- **No API key**: Ollama runs entirely on your machine. All data stays local.
- **Hardware**: 7B models run on 8 GB RAM; 34B+ models need 24 GB+ RAM or GPU.
- **Pull models first**: Run `ollama pull llama3.1:70b` (and similar for other models) before using them.
- **Base URL**: The default Ollama API serves on `http://localhost:11434/v1`. If running in Docker or on another host, update `base_url` accordingly.
- **Pricing**: Free (your own hardware cost). No per-token charges.
- **Speed**: Depends on your GPU/CPU. Use smaller models (`mistral:7b`) for interactive use.

### CLI usage

```bash
# No API key needed — Ollama must be running:
ollama serve &
brainiak mcp start
# Now use alias: brainiak/my-project/local-chat
```

---

## Azure OpenAI

```yaml
providers:
  azure-openai:
    base_url: "https://YOUR_RESOURCE_NAME.openai.azure.com"
    api_key_env: "AZURE_OPENAI_API_KEY"
    kind: "azure"
    default_headers:
      api-version: "2024-10-21"
    models:
      gpt-4o-deploy:
        upstream_model: "gpt-4o"           # Azure deployment name
        max_completion_tokens: 16384
      gpt-4o-mini-deploy:
        upstream_model: "gpt-4o-mini"       # Azure deployment name
        max_completion_tokens: 16384

aliases:
  brainiak/my-project/chat:
    provider: "azure-openai"
    model: "gpt-4o-deploy"
    workspace_id: "my-project"
  brainiak/my-project/fast:
    provider: "azure-openai"
    model: "gpt-4o-mini-deploy"
    workspace_id: "my-project"
```

### Required environment variables

| Variable | Description |
|----------|-------------|
| `AZURE_OPENAI_API_KEY` | Azure OpenAI resource key — find in Azure Portal → Keys and Endpoint |
| `AZURE_OPENAI_ENDPOINT` | (optional) Override `base_url` at runtime |

### Model alias mapping

| Alias | Upstream model | Use case |
|-------|---------------|----------|
| `gpt-4o-deploy` | `gpt-4o` | General-purpose (deployment name on Azure) |
| `gpt-4o-mini-deploy` | `gpt-4o-mini` | Fast, cheap tasks (deployment name on Azure) |

### Notes

- **Deployment names**: On Azure, `upstream_model` must match your **deployment name** in Azure AI Studio, not the base model name. Deploy the model first, then use that name here.
- **API version**: The `api-version` header is required by Azure. Update it to your preferred version — see [Azure OpenAI API versions](https://learn.microsoft.com/en-us/azure/ai-services/openai/reference).
- **Rate limits**: Set in Azure Portal per deployment (typically 30K–1M TPM depending on SKU).
- **Pricing**: Same as OpenAI but billed through your Azure subscription. Use Azure Reserved Instances for cost savings.
- **Region**: Choose a region close to you (`eastus`, `francecentral`, etc.). Some models are region-locked.

### CLI usage

```bash
export AZURE_OPENAI_API_KEY="your-azure-key"
brainiak mcp start
# Now use alias: brainiak/my-project/chat
```

---

## Custom OpenAI-Compatible

For self-hosted gateways, proxies, or any provider that exposes an OpenAI-compatible `/v1/chat/completions` endpoint (e.g., vLLM, TGI, MLX, LiteLLM, llama.cpp, LocalAI).

```yaml
providers:
  custom-gateway:
    base_url: "https://gateway.example.com/v1"
    api_key_env: "CUSTOM_GATEWAY_API_KEY"
    kind: "openai_compatible"
    default_headers:
      X-Custom-Header: "your-value"
    models:
      mixtral:
        upstream_model: "mistralai/Mixtral-8x22B-Instruct-v0.1"
        max_completion_tokens: 8192
      llama:
        upstream_model: "meta-llama/Llama-3.3-70B-Instruct"
        max_completion_tokens: 8192
      qwen:
        upstream_model: "Qwen/Qwen2.5-72B-Instruct"
        max_completion_tokens: 8192

aliases:
  brainiak/my-project/gateway-chat:
    provider: "custom-gateway"
    model: "mixtral"
    workspace_id: "my-project"
  brainiak/my-project/gateway-code:
    provider: "custom-gateway"
    model: "llama"
    workspace_id: "my-project"
```

### Required environment variables

| Variable | Description |
|----------|-------------|
| `CUSTOM_GATEWAY_API_KEY` | API key for your custom endpoint (omit if no auth) |

### Model alias mapping

| Alias | Upstream model | Use case |
|-------|---------------|----------|
| `mixtral` | `mistralai/Mixtral-8x22B-Instruct-v0.1` | Strong general-purpose open model |
| `llama` | `meta-llama/Llama-3.3-70B-Instruct` | Leading open-weight LLM |
| `qwen` | `Qwen/Qwen2.5-72B-Instruct` | Strong multilingual and code model |

### Notes

- **Provider kind**: Use `kind: "openai_compatible"` for any endpoint that follows the OpenAI chat completions schema. This covers vLLM, LiteLLM, TGI, MLX, llama.cpp, LocalAI, and most proxy gateways.
- **Custom headers**: Add any required headers (auth tokens, routing info) in `default_headers`.
- **Model name syntax**: Some backends (like vLLM) require the full Hugging Face model ID as the model name. Check your provider's docs.
- **Pricing**: Depends entirely on your hosting — could be free (local GPU) or pay-per-token (managed inference providers).
- **No streaming fallback**: If your gateway doesn't support streaming, Brainiak falls back to non-streaming mode automatically.

### CLI usage

```bash
export CUSTOM_GATEWAY_API_KEY="sk-your-key"
brainiak mcp start
# Now use alias: brainiak/my-project/gateway-chat
```

---

## Combining Multiple Providers

You can define any number of providers in the same file. Environment variables for each provider are independent — just make sure all required ones are set before starting Brainiak.

```yaml
providers:
  openai:
    base_url: "https://api.openai.com/v1"
    api_key_env: "OPENAI_API_KEY"
    kind: "openai"
    models:
      gpt-4o:
        upstream_model: "gpt-4o"
        max_completion_tokens: 16384

  anthropic:
    base_url: "https://api.anthropic.com/v1"
    api_key_env: "ANTHROPIC_API_KEY"
    kind: "anthropic"
    default_headers:
      anthropic-version: "2023-06-01"
    models:
      claude-sonnet:
        upstream_model: "claude-sonnet-4-20250514"
        max_completion_tokens: 16000

  ollama:
    base_url: "http://localhost:11434/v1"
    api_key_env: ""
    kind: "openai_compatible"
    models:
      llama3:
        upstream_model: "llama3.1:70b"
        max_completion_tokens: 4096

aliases:
  brainiak/my-project/chat:
    provider: "openai"
    model: "gpt-4o"
    workspace_id: "my-project"
  brainiak/my-project/deep:
    provider: "anthropic"
    model: "claude-sonnet"
    workspace_id: "my-project"
  brainiak/my-project/local:
    provider: "ollama"
    model: "llama3"
    workspace_id: "my-project"
```

---

## Further Reading

- [Getting Started](getting-started.md) — Full installation guide
- `brainiak.providers.yaml` — Reference for the full config schema
- `brainiak.policies.yaml` — Policy and access control configuration
- `brainiak.profiles.yaml` — Profile and persona definitions
