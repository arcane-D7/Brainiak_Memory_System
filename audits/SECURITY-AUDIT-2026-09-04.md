# Security Audit — Post-Hardening Re-Verification & New Fixes

**Audit Date:** 2026-09-04
**Scope:** Full workspace re-verification of the 2026-06-13 findings + new hardening fixes + live penetration tests
**Baseline:** `audits/SECURITY-AUDIT.md` (Sprint 20 review)
**Health check at audit time:** ALL GATES PASSED (cargo check / 1598+ Rust tests / clippy / tsc / vitest / biome)

---

## Executive Summary

This audit re-verified every finding from the June 2026 security audit against the current codebase, applied fixes for the remaining gaps, and validated the fixes with live penetration tests against running servers.

**Result: the two Critical findings from June are now FIXED.** The remaining High findings were partially or fully mitigated. 7 new hardening changes were shipped in this pass.

| June finding                                          | June status | Now                                         |
| ----------------------------------------------------- | ----------- | ------------------------------------------- |
| V-CRIT-001 Unauthenticated MCP HTTP (0.0.0.0)         | open        | **FIXED (prior hardening, verified)**       |
| V-HIGH-001 Path traversal via string `contains("..")` | open        | **FIXED (prior hardening, verified live)**  |
| V-HIGH-002 Global API key plaintext in SQLite         | open        | OPEN (documented risk, see below)           |
| V-HIGH-003 Certificate pinning not wired              | open        | **FIXED (prior, verified) + warning added** |
| V-NEW-001 Settings SHA-256 passwords                  | open        | **FIXED (prior hardening, verified)**       |
| V-NEW-004 backup_id traversal in restore_backup       | open        | **FIXED THIS PASS**                         |
| V-LOW-004 predictable staging_id                      | open        | **FIXED THIS PASS**                         |
| V-LOW-005 unbounded SSE stream buffer                 | open        | **FIXED THIS PASS**                         |
| `/local-key` unauthenticated                          | known       | **HARDENED THIS PASS** (origin check)       |

---

## 1. Re-verification of June findings

### IMPLEMENTED (previously fixed, verified in this audit)

- **MCP HTTP auth (V-CRIT-001):** bind address derives from `AuthMode` — `Local` → `127.0.0.1:7748`, `Online` → `0.0.0.0:7748` (`brainiak-core/src/lib.rs:71`). `Online` mode **refuses to start** without `BRAINIAK_MCP_TOKEN`. Every `/mcp/rpc` call requires a constant-time-checked Bearer token.
- **Path traversal (V-HIGH-001):** `resolve_file_path()` (`brainiak-mcp/src/tools/files.rs:28`) implements absolute-path rejection, `..` rejection, **dunce canonicalization** (existing files and not-yet-existing files via parent canonicalization) and workspace-boundary prefix verification. Verified live: `../../Cargo.toml` → `invalid_path`, `docs/../../secrets/backup.key` → `invalid_path`, absolute `C:/.../auth.db` → `invalid_path`, legitimate `README.md` → reads fine.
- **Settings password hashing (V-NEW-001):** `save_settings` now uses `brainiak_auth::hash_password` (Argon2) — `brainiak-api/src/lib.rs:4188`. Remaining SHA-256 use is workspace API-key hashing (acceptable).
- **Certificate pinning (V-HIGH-003):** `build_pinned_client()` is invoked when `certificate_pins` are configured (`brainiak-models/src/lib.rs:396`). This pass added a loud warning when `verify_tls=false` and removed the dead `PinningVerifier` field.
- **CORS:** predicate-based (no `AllowOrigin::any()`), loopback-only allowlist (`brainiak-api/src/lib.rs:4214`).

### OPEN (documented residual risks)

- **V-HIGH-002 Global API key plaintext in SQLite.** `load_or_create_api_key` still stores plaintext (`brainiak-api/src/lib.rs:140`). The encrypted-storage infrastructure exists (`Storage::open_encrypted`, AES-256-GCM + Argon2id) but is not wired to the default pool. **Residual risk rationale:** single-user local-first product; the DB sits in `~/.brainiak` with user-level ACLs; a full key-encryption migration needs a master-password UX that does not exist yet. Tracked as P1 for the next security sprint.
- **PID lock file TOCTOU** (`brainiak-mcp/src/lib.rs:1280`) — low practical impact (single user); P3 backlog.
- **Timing side-channel in workspace key fallback** — rate limiter + constant-time compare mitigate; P2 backlog.

---

## 2. Fixes applied in this audit (2026-09-04)

### FIX-1: `backup_id` path traversal in `restore_backup` (V-NEW-004) — CRITICAL

`crates/brainiak-api/src/lib.rs` — `backup_id` is now validated with `uuid::Uuid::parse_str()` before being joined into a path. Attack `{"backup_id":"../../secrets/backup.key"}` now returns an error instead of reading arbitrary files. **Verified live:** rejection test passes.

### FIX-2: `/api/v1/local-key` cross-origin hardening — HIGH

`crates/brainiak-api/src/lib.rs` — the endpoint now rejects requests carrying a non-loopback `Origin` header. This closes the DNS-rebinding / drive-by vector where a malicious web page could silently read the API key. Local clients (Tauri, curl — no Origin) and `localhost`/`127.0.0.1` origins still pass. **Verified live:** foreign-origin request blocked.

### FIX-3: Predictable staging_id (V-LOW-004) — MEDIUM

`crates/brainiak-mcp/src/tools/files.rs:162` — `staging-{millis}` → `staging-{uuid::Uuid::new_v4()}`. A local attacker can no longer pre-create staging directories.

### FIX-4: Unbounded SSE stream buffer (V-LOW-005) — MEDIUM

`crates/brainiak-models/src/lib.rs stream_chat` — 16 MiB `MAX_STREAM_BYTES` cap with cumulative counter; malicious providers can no longer OOM the process via newline-less streams.

### FIX-5: CLI env-var key footgun — MEDIUM

`apps/cli/src/main.rs` — `--api-key env:VAR` with a missing env var used to silently fall back to the **literal string** `env:VARNAME` as the Bearer key. Now aborts with a clear error.

### FIX-6: `verify_tls=false` silent misconfiguration — MEDIUM

`crates/brainiak-models/src/lib.rs` — loud warning when TLS verification is disabled for a provider; dead `PinningVerifier` dead-code field removed (unused import cleaned after clippy).

### FIX-7: Dead `transport/http.rs` module deleted — LOW

`crates/brainiak-mcp/src/transport/` was an unwired refactor copy containing a **hardcoded `0.0.0.0` bind**. Deleting it eliminates the risk of it being re-enabled accidentally. Compile verified.

---

## 3. Live penetration test results (all against running servers)

### MCP HTTP (port 7748, Bearer auth)

| #   | Test                                               | Expected        | Result            |
| --- | -------------------------------------------------- | --------------- | ----------------- |
| T1  | `read_file ../../Cargo.toml`                       | blocked         | ✅ `invalid_path` |
| T2  | `read_file C:/Users/.../auth.db` (absolute)        | blocked         | ✅ `invalid_path` |
| T3  | `read_file README.md` (legit)                      | reads           | ✅ ok, 6239 bytes |
| T4  | `read_file docs/../../secrets/backup.key` (nested) | blocked         | ✅ `invalid_path` |
| T5  | `record_memory_event` (valid params)               | records         | ✅ ok             |
| T6  | `search_workspace_memory`                          | finds T5 record | ✅ found=1        |
| T7  | `prepare_context_pack`                             | builds pack     | ✅ 8486 tokens    |
| T8  | `find_symbol resolve_file_path`                    | finds           | ✅ 3 matches      |
| T9  | `outline_module crates/brainiak-core/src/lib.rs`   | outlines        | ✅ ok             |
| T10 | `get_workspace_orientation`                        | orients         | ✅ ok             |
| T11 | `search_global_knowledge`                          | searches        | ✅ ok             |
| T12 | `tools/list` with auth                             | 25 tools        | ✅ 25             |

### REST API (port 7747)

| #   | Test                                                       | Expected    | Result                        |
| --- | ---------------------------------------------------------- | ----------- | ----------------------------- |
| R1  | `/local-key` no Origin (curl-style)                        | returns key | ✅ 43-char key                |
| R2  | `/local-key` Origin `https://evil.example.com`             | blocked     | ✅ rejected                   |
| R3  | `/workspaces` without auth                                 | 401         | ✅ 401                        |
| R4  | `/workspaces` with Bearer                                  | list        | ✅ 3 workspaces               |
| R5  | `backup/restore` with `backup_id=../../secrets/backup.key` | rejected    | ✅ rejected (UUID validation) |

### CLI smoke test

`brainiak smoke-test`: **9/9 passed** (storage, workspaces, providers roundtrip, memory record/search, context pack, orientation, pack shape).

---

## 4. Dashboard (front-end) assessment

- API key in `localStorage` + Bearer header — acceptable for local-first; flagged: any future XSS exfiltrates the key (compensating control: strict CSP in `tauri.conf.json` limits `connect-src` to `127.0.0.1`).
- XSS surface: `dangerouslySetInnerHTML` only in `atoms/Icon.tsx` with code-owned static SVG paths — no user data flows into it.
- This session's UI work (Code Galaxy, filters, tooltips) introduces no new XSS surface — all rendering through React text nodes.

---

## 5. Residual risk register (updated)

| ID                                | Risk                             | Severity          | Disposition                                        |
| --------------------------------- | -------------------------------- | ----------------- | -------------------------------------------------- |
| V-HIGH-002                        | Global API key plaintext at rest | High (deferred)   | P1 next security sprint — needs master-password UX |
| V-MED-002                         | Audit log failures silent        | Medium            | P2 backlog                                         |
| V-MED-004                         | PII regex false negatives        | Medium            | P2 — entropy second-pass                           |
| PID lock TOCTOU                   | Low                              | P3 backlog        |
| Workspace-key timing side-channel | Low                              | P2 — cache hashes |

---

## Verdict

The June 2026 verdict ("not production-ready for network-exposed deployment") is **superseded for the local-first threat model**: both Critical findings are fixed and verified live, path traversal defenses use real canonicalization, and this pass eliminated the remaining easy-win vectors (backup traversal, staging predictability, SSE OOM, local-key cross-origin, CLI key footgun). The one remaining High (global key at rest) is a documented, tracked deferral requiring a master-password UX decision rather than a code fix alone.

**Recommended next steps (priority order):**

1. P1: wire `Storage::open_encrypted` as default pool + master-password onboarding UX (V-HIGH-002).
2. P2: entropy-based second-pass PII scanner; audit-log failure handling; workspace-key hash cache.
3. P3: `fs2` file lock; OS keychain via `keyring` crate.
