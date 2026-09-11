# Security Model

Brainiak is local-first, but local-first does not mean network-free. Data can leave the machine when a user configures a remote model provider, gateway upstream, backup destination, or sync provider.

## Local storage

- Main state: `~/.brainiak/auth.db`.
- Backup key: `~/.brainiak/secrets/backup.key`.
- Workspace indexes: `~/.brainiak/workspaces/<id>/`.
- Gateway telemetry storage: normally `~/.brainiak/gateway.db`.

## Crash reporting (opt-in only)

Crash reporting is **disabled by default**. When the user explicitly opts in
(`brainiak telemetry --enabled true` or the prompt during `brainiak init`),
the following is collected and sent to the Brainiak backend endpoint
(configured via `BRAINIAK_CRASH_ENDPOINT`; without an endpoint nothing is sent):

**What is sent:**

- Panic messages (type, message, code location)
- Gateway 5xx error types and messages (client 4xx errors are never reported)
- OS family/name/version, CPU architecture and model, core count, total RAM
- Brainiak version

**What is never sent:**

- Memory content, workspace files, or indexes
- API keys, tokens, or any credentials
- Workspace names, project names, or file paths

Reports are a plain JSON body posted to the operator-configured endpoint; the
client embeds no vendor SDK and no endpoint URL. The payload is vendor-neutral
so the backend can forward to Sentry/GlitchTip or store directly.

## API authentication

The REST API generates a random 32-byte URL-safe Bearer key and stores it in SQLite. Constant-time comparison is used. The default server binds to `127.0.0.1:7747`; do not expose it directly to an untrusted network.

`/api/v1/health` and `/api/v1/local-key` are middleware exemptions. Other `/api/` routes require the global key or a workspace-specific key. The API also applies a 100 requests/minute per-client rate limit.

## MCP authentication

Stdio runs without a token unless `BRAINIAK_MCP_TOKEN` is configured. HTTP MCP accepts a Bearer token when started with `--api-key` or when the environment token is used by the HTTP handler. Online mode is intended to require authentication; bind network transports carefully.

## Workspace and file boundaries

Workspace file tools reject absolute paths, `..` traversal, symlink escapes after canonicalization, and paths outside the workspace root. Workspace policies can deny protected patterns, tools, providers, and remote context. The default protected patterns include `.env`, `.ssh`, `.aws`, private key names, configuration credentials, and `secrets`.

## Gateway secret firewall

The gateway contains scanning, redaction, placeholder vault, safe rehydration, policy evaluation, and policy audit logging. Audit events store counts and identifiers rather than secret cleartext. Remote providers are not trusted with raw secrets by default.

## Backups and sync

Local backups use a random AES-256-GCM key and zstd compression. The key is not Argon2id-derived and cannot be recovered by Brainiak. Sync and remote backup destinations are user-owned services; their access controls and retention policies apply.

## Known limitations

- The REST API has no built-in TLS; use a trusted local boundary or a properly configured reverse proxy only when network exposure is necessary.
- The gateway `--profiles` argument is accepted but profile loading is not implemented in the current CLI path.
- Remote model, backup, and sync providers can receive user-selected data.
- The project is experimental and schemas may change between releases.

For contributor-facing security requirements, see [SECURITY.md](../SECURITY.md).
