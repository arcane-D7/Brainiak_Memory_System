# Security Policy

## Overview

Brainiak Memory System is a local-first application. Understanding its security model is important before using it, especially before connecting it to external AI providers or enabling network access.

---

## Data Storage

All Brainiak data is stored locally:

| Path                                     | Contents                                                                                     |
| ---------------------------------------- | -------------------------------------------------------------------------------------------- |
| `~/.brainiak/auth.db`                    | SQLite database — workspaces, memory episodes, providers, audit log, graph, backup manifests |
| `~/.brainiak/secrets/backup.key`         | AES-256 device key used for backup encryption                                                |
| `~/.brainiak/workspaces/<id>/index.json` | Workspace file index                                                                         |
| `~/.brainiak/agents/`                    | Managed agent profiles                                                                       |

**No data is sent to a remote service by default.** Data can leave your machine through explicitly configured model providers, the gateway upstream, remote backup destinations, or the five memory sync providers (Supabase, Turso, Neon, PlanetScale, and MongoDB Atlas).

---

## MCP Authentication

The MCP stdio transport now supports optional shared-secret authentication via the `BRAINIAK_MCP_TOKEN` environment variable:

- If `BRAINIAK_MCP_TOKEN` is **not set**, stdio remains unauthenticated.
- HTTP MCP uses `Authorization: Bearer <token>` when an API key is configured.
- The current JSON-RPC methods are `initialize`, `ping`, `tools/list`, and `tools/call`; there is no separate token-generation CLI command.

Set the token before starting the MCP server in your IDE configuration:

```bash
export BRAINIAK_MCP_TOKEN="your-secure-random-token"
```

---

## API Bearer Token

The REST API (`brainiak api`) requires a Bearer token for all `/api/` routes except `/api/v1/health` and `/api/v1/local-key`.

- The global token is generated on first start using `rand::RngCore` (256 bits, URL-safe base64)
- The token is stored in SQLite under `app_config.api_key`
- Token comparison uses constant-time comparison to prevent timing attacks
- Retrieve the token: `brainiak api-key`

### Per-Workspace API Keys (Sprint 16)

Individual workspaces can have their own API keys, scoped to a single workspace:

- Format: `bws_<32_hex_chars>`
- Generate: `POST /api/v1/workspaces/:id/api-key`
- Revoke: `DELETE /api/v1/workspaces/:id/api-key`
- Workspace keys are stored as SHA-256 hashes; only the raw key is returned on creation

These are useful when sharing a single Brainiak instance across multiple teams or projects.

**Never expose the API port to a public network.** The default binding is `127.0.0.1:7747` (loopback only).

---

## Backup Key

The backup key is stored at `~/.brainiak/secrets/backup.key`.

- It is a 256-bit random key generated on first backup
- Backups are encrypted with AES-GCM before storage
- **If you lose this key, encrypted backups cannot be restored**
- The key is never stored in SQLite or uploaded anywhere by Brainiak

### Windows Backup Key ACL (Sprint 16)

On Windows, the backup key file ACL is automatically restricted to the current user via `icacls`:

```
icacls "<path>" /inheritance:r /grant:r "%USERNAME%:R"
```

On Unix, standard `chmod 600` is applied.

---

## Sensitive Path Filtering

Brainiak excludes sensitive files from context packs by default:

- `.env` and `.env.*` files
- `~/.ssh/` and private key files (`id_rsa`, `id_ed25519`, etc.)
- Files containing known secret patterns

These exclusions are enforced by the policy engine before any content is included in a context pack sent to an external model.

### Content egress and PII scanning

Extracted snippet content is now scanned for PII before inclusion in context packs:

| Pattern             | Example                |
| ------------------- | ---------------------- |
| Email addresses     | `user@example.com`     |
| Phone numbers       | `(555) 123-4567`       |
| SSN patterns        | `123-45-6789`          |
| Credit card numbers | `4111 1111 1111 1111`  |
| OpenAI API keys     | `sk-...`               |
| GitHub tokens       | `ghp_...`              |
| GitLab tokens       | `glpat-...`            |
| Slack tokens        | `xoxb-...`, `xoxp-...` |

When PII is found, it is redacted as `[REDACTED_PII]` in the snippet. The `ContextPack` includes a `pii_scan_results` field documenting what was found.

---

## Rate Limiting

The REST API enforces per-IP rate limiting:

- **Limit:** 100 requests per minute per IP address
- Uses `governor` (token bucket algorithm)
- Returns `429 Too Many Requests` when exceeded

### Hardened IP Extraction (Sprint 16)

The rate limiter now uses a hardened IP extraction strategy:

- `X-Forwarded-For` is **ignored unless** `BRAINIAK_TRUSTED_PROXIES` is set to a comma-separated list of trusted proxy IPs
- When trusted proxies are configured, the **last** entry in `X-Forwarded-For` is used (closest to the server, hardest to spoof)
- Without trusted proxies, `X-Forwarded-For` is ignored entirely to prevent trivial spoofing

```bash
export BRAINIAK_TRUSTED_PROXIES="10.0.0.1,10.0.0.2"
```

---

## Online Model Provider Risks

When you configure a remote model provider (OpenAI, OpenRouter, NVIDIA NIM, etc.):

- Your task descriptions are sent to the provider's API
- Retrieved code snippets and file contents included in context packs are sent to the provider
- The provider's privacy policy and data retention terms apply

### TLS controls

Provider configs now support optional TLS controls:

- `certificate_pins`: An optional list retained in provider configuration.
- `verify_tls`: When set to `false`, TLS certificate verification is disabled. **Use only for self-signed development certificates.** Do not describe this as certificate pinning; enforcement depends on the selected client implementation.

Configure in the provider JSON:

```json
{
  "certificate_pins": ["a1b2c3..."],
  "verify_tls": true
}
```

**Recommendations:**

1. Use local providers (Ollama) for sensitive codebases
2. Review what is included in context packs before enabling remote providers
3. Use the `require_context_preview` workspace policy for sensitive workspaces
4. Set `deny_all_remote_providers: true` in the workspace policy for offline-only work

---

## Audit Log

All MCP tool calls and policy decisions are recorded in the audit log in SQLite:

```bash
brainiak security audit --workspace <id>
```

The audit log records: event type, workspace, actor, decision, and timestamp.

---

## Patch staging

The recommended `apply_patch` flow uses a `staging_id` from `preview_patch`:

- The staging response includes affected files, diff counts, protected-path detection, and suggested health checks.
- Workspace policy may require staging or approval for destructive/protected changes.

This prevents accidental destructive patches and enforces the validate-before-apply workflow.

---

## Sandbox argument validation

Arguments passed to custom sandbox tasks are validated before execution:

- No shell metacharacters: `|`, `;`, `&`, `$`, backticks, `()`, `<>`, newlines
- No path traversal (`..`) in arguments
- No absolute paths in arguments

If validation fails, the task is rejected with a clear error message.

---

## Prompt Injection

Brainiak treats all repository content as untrusted input. However:

- The policy engine is non-negotiable (it evaluates before model output is processed)
- Content-level PII scanning catches many accidental secret leaks in snippet content
- Protected paths are enforced regardless of model output

**Users should be aware** that malicious content in indexed repositories could attempt to influence agent behaviour through the context pack.

---

## Local AI Gateway secret firewall

The `brainiak-gateway` crate includes a **secret firewall** that prevents secrets, API keys, tokens, and private keys from leaving the local environment when proxying requests to remote model providers.

### How It Works

1. **Secret Scanner** — Detects 15+ secret types (OpenAI, Anthropic, GitHub, JWT, private keys, AWS, Google, Azure, Stripe, Supabase, database URLs, high-entropy strings) using regex and Shannon entropy analysis
2. **Placeholder Vault** — Detected secrets are replaced with secure placeholders (`<SECRET_REF:req_id:item_id>`) and stored in memory only (never persisted to disk). Private keys use a `NeverStore` policy. HMAC-SHA256 fingerprints allow verification without storing the secret in clear text
3. **Request Redactor** — All request surfaces (messages, tool calls, tool parameters) are scanned and redacted before the request is forwarded to the provider
4. **Safe Rehydrator** — Placeholders in provider responses are rehydrated only when authorized. Model-invented placeholders are rejected
5. **Policy Audit Log** — All redaction and rehydration events are logged to the `policy_audit_log` SQLite table, queryable by request ID, workspace, or date range

### Configuration

The gateway reads provider configuration from `brainiak.providers.yaml`:

```yaml
providers:
  umans:
    base_url: https://api.code.umans.ai/v1
    api_key_env: UMANS_API_KEY
    kind: openai_compatible
    models:
      debug:
        upstream_model: umans-coder
        reasoning_effort: medium
```

API keys are resolved from environment variables — they are never stored in the config file.

---

## Alpha Security Limitations

This is an **alpha release**. Known security limitations:

1. MCP stdio authentication is optional and must be enabled with `BRAINIAK_MCP_TOKEN` when required by the deployment.
2. ~~No per-workspace access control~~ ✅ Resolved via per-workspace API keys
3. Session tokens are in-memory only — server restart invalidates sensitive sessions
4. No TLS on the REST API — use a reverse proxy for TLS termination if exposing to LAN
5. Agent profiles not encrypted at rest
6. ~~No key rotation mechanism for the API token or backup key~~ ✅ Partially resolved via per-workspace key revocation

These limitations are acceptable for single-user local development use. They are not acceptable for multi-user or network-exposed deployments.

---

## Reporting Security Issues

**Please do not report security vulnerabilities through public GitHub Issues.**

To report a security vulnerability:

1. Email the maintainer directly (see GitHub profile)
2. Include a description of the issue, steps to reproduce, and potential impact
3. Allow reasonable time for a fix before public disclosure

We take security seriously even in alpha. Reports will be acknowledged within 48 hours.

---

## Scope

The following are **in scope** for security reports:

- Authentication bypass
- Data exfiltration through the API or MCP tools
- Path traversal in context pack generation
- Backup decryption without the key
- SQLite injection in storage queries

The following are **out of scope** for alpha:

- Denial of service through high request volume (rate limiting exists but is not hardened)
- Security of third-party model providers
- Physical access to the machine

---

## Version

This security policy applies to: `v0.3.0` and later versions until superseded.
