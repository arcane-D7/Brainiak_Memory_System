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

**No data is sent to any remote server by Brainiak itself.** Data only leaves your machine through model provider HTTP requests (when you configure a remote provider). Cloud backup is not implemented in v0.1.0-alpha.1 — only local AES-GCM backup is available.

---

## API Bearer Token

The REST API (`brainiak api`) requires a Bearer token for all endpoints except the health check.

- The token is generated on first start using `rand::RngCore` (256 bits, URL-safe base64)
- The token is stored in SQLite under `app_config.api_key`
- Token comparison uses constant-time comparison to prevent timing attacks
- Retrieve the token: `brainiak api-key`

**Never expose the API port to a public network.** The default binding is `127.0.0.1:7747` (loopback only).

---

## Backup Key

The backup key is stored at `~/.brainiak/secrets/backup.key`.

- It is a 256-bit random key generated on first backup
- Backups are encrypted with AES-GCM before storage
- **If you lose this key, encrypted backups cannot be restored**
- The key is never stored in SQLite or uploaded anywhere by Brainiak

Recommended permissions:

```bash
chmod 600 ~/.brainiak/secrets/backup.key
chmod 700 ~/.brainiak/secrets/
```

---

## Sensitive Path Filtering

Brainiak excludes sensitive files from context packs by default:

- `.env` and `.env.*` files
- `~/.ssh/` and private key files (`id_rsa`, `id_ed25519`, etc.)
- Files containing known secret patterns

These exclusions are enforced by the policy engine before any content is included in a context pack sent to an external model.

---

## Rate Limiting

The REST API enforces per-IP rate limiting:

- **Limit:** 100 requests per minute per IP address
- Uses `governor` (token bucket algorithm)
- Returns `429 Too Many Requests` when exceeded

---

## Online Model Provider Risks

When you configure a remote model provider (OpenAI, OpenRouter, NVIDIA NIM, etc.):

- Your task descriptions are sent to the provider's API
- Retrieved code snippets and file contents included in context packs are sent to the provider
- The provider's privacy policy and data retention terms apply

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

## Prompt Injection

Brainiak treats all repository content as untrusted input. However:

- **Current alpha limitation:** content retrieved from files is not sanitised before inclusion in context packs
- The policy engine is non-negotiable (it evaluates before model output is processed), but prompt injection in retrieved file content could affect model behaviour
- Protected paths are enforced regardless of model output

**Users should be aware** that malicious content in indexed repositories could attempt to influence agent behaviour through the context pack.

---

## Alpha Security Limitations

This is an **alpha release**. Known security limitations:

1. No authentication for the MCP stdio server — anyone who can execute the binary can use all tools
2. No per-workspace access control — all workspaces accessible through a single API key
3. Session tokens are in-memory only — server restart invalidates sensitive sessions
4. No TLS on the REST API — use a reverse proxy for TLS termination if exposing to LAN
5. Agent profiles not encrypted at rest
6. No key rotation mechanism for the API token or backup key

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

This security policy applies to: `v0.1.0-alpha.1` and later versions until superseded.
