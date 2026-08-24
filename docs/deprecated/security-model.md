# Security Model

*Last updated: 2026-06-19*

Brainiak is a **local-first** application with strong path and policy controls. No data leaves your machine except through explicit remote model provider HTTP calls that you configure yourself.

## Threat Model Summary

| Threat | Mitigation | Status |
|--------|-----------|--------|
| Credential files in context | Policy engine blocks `.env`, `.ssh/`, `.aws/credentials` by default | ✅ Active |
| Path traversal in context | `canonicalize_best_effort` + workspace root confinement | ✅ Active |
| Malicious tool call | Tool allow/deny lists + per-workspace policy | ✅ Active |
| Prompt injection via indexed files | `sensitivity_filter` flags suspicious patterns | ✅ Implemented (Sprint 20) |
| Remote provider data leakage | `deny_all_remote_providers` policy flag; local Ollama default | ✅ Configurable |
| Secrets in gateway requests | Secret firewall: scanner + placeholder vault + redactor + safe rehydrator | ✅ Active (Sprint 31) |
| API brute force | `governor` rate limiting: 100 req/min per IP | ✅ Active |
| Timing attack on API key | Constant-time comparison (`subtle::ConstantTimeEq`) | ✅ Active |
| Backup key loss | No recovery possible; user must keep `~/.brainiak/secrets/backup.key` safe | N/A |
| Backup decryption without key | AES-256-GCM + Argon2id key derivation; wrong key fails integrity check | ✅ Active |

## Policy Engine (`brainiak-policy`)

Three evaluation layers:

### 1. Tool Evaluation

```rust
evaluate_tool(tool_name, workspace_id, policy)
```

Returns `Allow` or `Deny`. Checked on every MCP tool call.

### 2. File Access Evaluation

```rust
evaluate_file_access(path, workspace_root, policy)
```

- Denies absolute paths outside workspace root (with `canonicalize_best_effort`)
- Denies known credential / secret file patterns
- Logs access attempts to the audit trail

### 3. Provider Access Evaluation

```rust
evaluate_provider_access(provider_id, policy)
```

Returns `Allow` if the provider ID is in `approved_model_providers` AND `deny_all_remote_providers` is `false`.

## Audit Trail

Every policy decision is recorded:

```bash
brainiak audit list --workspace my-app
brainiak security audit --workspace my-app     # alias
```

SQLite table `audit_events`: event type, workspace, actor, decision, timestamp.

## Rate Limiting

The REST API (`127.0.0.1:7747`) enforces per-IP rate limiting via `governor` (token bucket, 100 requests/minute). Returns `429 Too Many Requests` when exceeded.

## Sensitive Path List

Always excluded from context packs regardless of policy:

- `.env`, `.env.*`
- `~/.ssh/` and files matching `id_rsa*`, `id_ed25519*`, `*.pem`
- `.aws/credentials`, `credentials.json`

## Alpha Limitations

1. **Session tokens are in-memory only** — server restart invalidates sensitive sessions
2. **~~No per-workspace API key~~** — ✅ Per-workspace API keys implemented (Sprint 16+); stored via `workspace_api_keys` table
3. **No TLS on REST API** — use a reverse proxy if exposing to LAN
4. **~~Prompt injection scanning is stub~~** — PII scanner implemented in Sprint 20; actively scans content for sensitive patterns
5. **BitNet local model is heuristic stub** — `BRAINIAK_BITNET_ENABLED` triggers a heuristic classifier, not a real local LLM
6. **~~Cloud backup not implemented~~** — ✅ Cloud sync implemented across 5 providers (Supabase, Turso, Neon, PlanetScale, MongoDB Atlas). See [`docs/sync-guide.md`](sync-guide.md) for details.
7. **~~Certificate pinning~~** — ✅ Implemented and enforced (Sprint 24+)
8. **Dashboard quality** — React SPA with 15+ pages, alpha quality

These limitations are acceptable for single-user local development. They are **not acceptable** for multi-user or network-exposed deployments.
