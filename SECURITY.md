# Security Policy

## Overview

Brainiak Memory System is a local-first application. Understanding its security model is important before using it, especially before connecting it to external AI providers or enabling network access.

---

## Data Storage

All Brainiak data is stored locally:

| Path | Contents |
|------|----------|
| `~/.brainiak/auth.db` | SQLite database — workspaces, memory episodes, providers, audit log, graph, backup manifests |
| `~/.brainiak/secrets/backup.key` | AES-256 device key used for backup encryption |
| `~/.brainiak/workspaces/<id>/index.json` | Workspace file index |
| `~/.brainiak/agents/` | Managed agent profiles |

**No data is sent to any remote server by Brainiak itself.** Data only leaves your machine through model provider HTTP requests (when you configure a remote provider). Cloud backup is implemented in v0.3.0 via 5 sync providers; local AES-GCM backup remains available.

---

## MCP Stdio Authentication (Sprint 16)

The MCP stdio transport now supports optional shared-secret authentication via the `BRAINIAK_MCP_TOKEN` environment variable:

- If `BRAINIAK_MCP_TOKEN` is **not set**, the stdio server operates without authentication (backward compatible)
- If it **is set**, the client must send a JSON-RPC `auth` method call with a matching `token` parameter within 3 messages of the `initialize` handshake
- If authentication fails or times out, the connection is closed with error `-32001`
- The HTTP MCP backend also respects `BRAINIAK_MCP_TOKEN` via `Authorization: Bearer <token>` on all requests except `/health`

Set the token before starting the MCP server in your IDE configuration:

```bash
export BRAINIAK_MCP_TOKEN="your-secure-random-token"
```

---

## API Bearer Token

The REST API (`brainiak api`) requires a Bearer token for all endpoints except the health check.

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

### Content Egress Gateway / PII Scanning (Sprint 16)

Extracted snippet content is now scanned for PII before inclusion in context packs:

| Pattern | Example |
|---------|---------|
| Email addresses | `user@example.com` |
| Phone numbers | `(555) 123-4567` |
| SSN patterns | `123-45-6789` |
| Credit card numbers | `4111 1111 1111 1111` |
| OpenAI API keys | `sk-...` |
| GitHub tokens | `ghp_...` |
| GitLab tokens | `glpat-...` |
| Slack tokens | `xoxb-...`, `xoxp-...` |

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

### TLS Certificate Pinning Option (Sprint 16)

Provider configs now support optional TLS controls:

- `certificate_pins`: A list of expected SHA-256 certificate hashes (hex). Future releases will enforce these at the TLS layer.
- `verify_tls`: When set to `false`, TLS certificate verification is disabled. **Use only for self-signed development certificates.** Full certificate pinning requires a proxy or custom TLS connector.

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

## Patch Staging Enforcement (Sprint 16)

The `apply_patch` tool now **requires** a `staging_id` from `preview_patch`:

- Direct patch application without staging is rejected with: `staging_id required — use preview_patch first`
- The `BRAINIAK_ALLOW_DIRECT_PATCH` environment variable bypasses this requirement for backward compatibility
- When the bypass is used, a warning is logged

This prevents accidental destructive patches and enforces the validate-before-apply workflow.

---

## Sandbox Args Validation (Sprint 16)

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

## Local AI Gateway — Secret Firewall (Sprint 31)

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
    kind: umans
    models:
      - alias: brainiak/home_app/debug
        upstream_model: umans-coder
        reasoning_effort: medium
```

API keys are resolved from environment variables — they are never stored in the config file.

---

## Alpha Security Limitations

This is an **alpha release**. Known security limitations:

1. ~~No authentication for the MCP stdio server~~ ✅ Resolved via `BRAINIAK_MCP_TOKEN`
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
