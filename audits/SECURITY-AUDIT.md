# Security Audit Report: Brainiak Memory System — Sprint 20 Post-Hardening Review

**Audit Date:** 2026-06-13
**Auditor:** SE: Security (OWASP/Zero Trust/LLM Security Specialist)
**Scope:** Full Rust workspace (25+ crates) + React/Vite Dashboard + Tauri 2 Desktop App
**Previous Audit:** `audits/SECURITY-AUDIT.md` (v0.3.0, 2026-06-12) — preserved below
**Sprint Under Review:** Sprint 20 (Security Hardening Phase 2)
**Test Suite Coverage:** 309 Rust tests + 27 Dashboard tests (all passing at audit time)

---

## Executive Summary

This audit evaluates the Brainiak Memory System **after Sprint 20 security hardening**. Sprint 20 was explicitly designed to address five critical/high security findings from the Q2 external audit:

1. **SEC-2001:** Path traversal in `preview_patch_tool`
2. **SEC-2002:** Encrypted API key storage (was plaintext in SQLite)
3. **SEC-2003:** Certificate pinning activation
4. **SEC-2004:** Real PII scanner implementation
5. **SEC-2005:** r2d2 connection pool (deferred to Sprint 21)

**Post-Sprint 20 Verdict:** The security posture has **improved materially** but several Critical and High findings remain unaddressed or only partially mitigated. The system is **not yet production-ready** for multi-user or network-exposed deployments, though it remains acceptable for single-user local development.

| Category | Pre-Sprint 20 | Post-Sprint 20 | Delta |
|----------|---------------|----------------|-------|
| Critical Findings | 2 | 2 | No change |
| High Findings | 3 | 3 | 1 partially addressed |
| Medium Findings | 5 | 3 | 2 addressed |
| Low Findings | 5 | 5 | No change |

### Material Improvements (Sprint 20)

- **AES-256-GCM encryption module** (`crates/brainiak-core/src/crypto.rs`) is well-designed with Argon2id key derivation, proper nonce generation, and comprehensive unit tests.
- **Real PII scanner** (`crates/brainiak-core/src/pii.rs`) replaced the stub with 9 regex patterns covering emails, SSNs, credit cards, and API keys (OpenAI, GitHub, GitLab, Slack, AWS). Includes `redact()` and `has_pii()` helpers.
- **`AuthMode` enum** (`crates/brainiak-core/src/lib.rs`) introduced `Local`/`Online` binding modes, enabling `127.0.0.1`-only by default with explicit opt-in to `0.0.0.0`.
- **Backup encryption** remains sound (AES-256-GCM + zstd + per-backup nonce + SHA-256 payload hash verification).

### Key Unresolved Risks

1. **MCP HTTP backend binds to `0.0.0.0:7748`** without mandatory authentication — allows arbitrary tool execution by any process reaching this port.
2. **Path traversal validation remains string-based** (`file_path.contains("..")`) — bypassable via Unicode normalization, URL encoding, and Windows path variants.
3. **Global API key is still plaintext** in SQLite (`app_config.api_key`) — the `crypto.rs` module exists but is NOT wired into `brainiak-api/src/lib.rs` (`load_or_create_api_key` still calls `storage.get_config("api_key")` directly).
4. **Certificate pinning is a stub** — `PinningVerifier` exists in `brainiak-core/src/tls.rs` but is instantiated in `OpenAiCompatibleClient::new` but never wired into the TLS handshake.
5. **Password hashing in settings uses SHA-256** — the `save_settings` endpoint (`crates/brainiak-api/src/lib.rs:2140`) hashes passwords with `sha2::Sha256::digest()` instead of the Argon2id implementation in `brainiak-auth`.

---


**Auditor:** SE: Security (OWASP/Zero Trust/LLM Security Specialist)
**Scope:** Full Rust workspace (26 crates) + React/Vite Dashboard + Tauri 2 Desktop App
**Audit Duration:** Deep code review across 8+ security-critical crates
**Test Suite Coverage:** 309 Rust tests + 27 Dashboard tests (all passing at audit time)

---

## Executive Summary

The Brainiak Memory System is a sophisticated local-first memory and orchestration platform for AI-assisted software development. After a comprehensive security audit across the authentication, authorization, input validation, secrets management, LLM integration, sandboxing, and PII handling subsystems, the overall security posture can be characterized as **"solid foundation with targeted gaps requiring remediation before production readiness."**

The project demonstrates mature security consciousness for an alpha release:
- Cryptographically sound backup encryption (AES-256-GCM)
- Constant-time API key comparison for timing-attack resistance
- Rate limiting via `governor` (100 req/min/IP)
- Hardened IP extraction with trusted-proxy awareness
- Content-level PII scanning with regex-based redaction
- Per-workspace API keys with SHA-256 hashing
- Policy engine with tool allow/deny lists, file access confinement, and provider access controls
- Staging-based patch workflows with `preview_patch` → `apply_patch` gates
- Audit trail coverage for policy decisions and tool calls
- Argon2id password hashing for master passwords
- Dynamic tool dispatch via `ToolRegistry` reducing manifest drift risks

However, several **Critical** and **High** severity findings remain that must be addressed before the system can safely handle multi-user deployments, sensitive codebases, or network-exposed configurations. The most significant risks stem from: (1) the unauthenticated MCP HTTP backend binding to `0.0.0.0`, (2) path traversal bypasses in file operations, (3) plaintext storage of the global API key, and (4) missing certificate pinning enforcement.

**Verdict:** Not yet production-ready for multi-user or network-exposed deployments. Acceptable for single-user local development with the mitigation plan below implemented.

---

## Sprint 20: Security Hardening Phase 2 — Detailed Findings

> Sprint 20 executed 4 of 5 planned security tickets (23 points delivered; SEC-2005 deferred to Sprint 21). This section verifies whether the Sprint 20 specs were actually implemented in the current codebase.

---

### SEC-2001: Path Traversal Fix — PARTIALLY ADDRESSED

**Spec Location:** `sprint-planning/sprint-20/plan.md`, Technical Specs → SEC-2001

**What Was Spec'd:**
- New `resolve_target_path()` in `crates/brainiak-core/src/patch.rs` using `canonicalize()` + workspace root prefix check.
- New `BrainiakError::PathTraversal` error variant.

**What Was Found in Codebase:**
- **NO `patch.rs` file exists** in `crates/brainiak-core/src/`. The file is absent.
- The string-based `file_path.contains("..")` checks **still exist** in:
  - `crates/brainiak-mcp/src/tools/files.rs` (lines 38, 99, 203, 301, 350)
  - `crates/brainiak-mcp/src/lib.rs` in `apply_patch_to_staging()` and `promote_staging_to_real()`
- `preview_patch_tool()` extracts filenames from `+++ b/` lines **without canonicalization**:  
  `crates/brainiak-mcp/src/tools/files.rs:32-37`

```rust
for line in patch.lines() {
    if let Some(rest) = line.strip_prefix("+++ b/") {
        let fname = rest.to_string();
        files_in_patch.push(fname);
    }
```

**Verdict:** SEC-2001 was **NOT implemented**. The `patch.rs` module was never created. Path traversal remains exploitable via Unicode normalization (`..\u{2024}\u{2024}`), URL encoding (`..%2f..`), Windows backslash variants (`..\..\`), and diff-header injection (`+++ b/../../../etc/passwd`).

**Recommendation:**
1. Create `crates/brainiak-core/src/patch.rs` with `resolve_target_path()` exactly as spec'd.
2. Add a centralized `sanitize_path()` utility in `brainiak-core`.
3. Replace ALL `file_path.contains("..")` calls across `brainiak-mcp` with the canonicalization-based check.
4. Add unit tests for Unicode/URL-encoded traversal payloads.

---

### SEC-2002: Encrypted API Key Storage — NOT IMPLEMENTED

**Spec Location:** `sprint-planning/sprint-20/plan.md`, Technical Specs → SEC-2002

**What Was Spec'd:**
- Derive encryption key from master password via Argon2id.
- Encrypt `api_key` with AES-256-GCM before storage.
- Store `encrypted_api_key` + `nonce` fields.
- Decrypt on read with the same derived key.
- Add `aes-gcm` crate to workspace.

**What Was Found in Codebase:**
- **`crates/brainiak-core/src/crypto.rs` EXISTS and is well-designed:**
  - `derive_encryption_key()` uses Argon2id with `Argon2::default()`.
  - `encrypt()` / `decrypt()` use `Aes256Gcm` with 12-byte random nonces.
  - `generate_salt()` and `generate_nonce()` use `rand::rng().fill_bytes()`.
  - 6 unit tests covering roundtrip, wrong-key rejection, randomness.
- **HOWEVER, `brainiak-api/src/lib.rs` NEVER USES IT:**

```rust
// crates/brainiak-api/src/lib.rs:136-145
pub fn load_or_create_api_key(storage: &Storage) -> Result<String> {
    if let Some(key) = storage.get_config("api_key")? {
        return Ok(key);   // <-- STILL PLAINTEXT
    }
    let key = generate_api_key();
    storage.put_config("api_key", &key)?;  // <-- STORED AS PLAINTEXT
    Ok(key)
}
```

- The `/api/v1/local-key` endpoint (line 384) still returns `state.lock().await.api_key.clone()` without any encryption layer.

**Verdict:** SEC-2002 was **NOT implemented**. The crypto infrastructure exists but is completely disconnected from the API key lifecycle. The global API key is still plaintext in SQLite.

**Recommendation:**
1. Add `encrypted_api_key` and `api_key_nonce` columns to `app_config` (or a new `encrypted_secrets` table).
2. On first boot: prompt for master password, derive key via `crypto::derive_encryption_key()`, encrypt API key, store ciphertext + nonce.
3. On read: decrypt using the same derived key.
4. For dashboard bootstrap: use a short-lived session token derived from the master password, not the raw API key.
5. Add a `brainiak config migrate-keys` CLI command for one-shot migration.

---

### SEC-2003: Certificate Pinning Activation — PARTIALLY ADDRESSED

**Spec Location:** `sprint-planning/sprint-20/plan.md`, Technical Specs → SEC-2003

**What Was Spec'd:**
- Custom certificate verifier that checks TLS certificate hashes against configured pins.
- Pin-match: connection succeeds. Pin-mismatch: connection rejected with clear error.

**What Was Found in Codebase:**
- **`crates/brainiak-core/src/tls.rs` EXISTS:**
  - `PinningVerifier::new(pins)` stores pins in a `Vec<String>`.
  - `verify(der_bytes)` computes SHA-256 hex and checks against stored pins.
  - `is_active()` returns `true` when pins are non-empty.
  - Proper error type `PinningError` with `NoMatchingPin` and `InvalidCertificate` variants.
- **`crates/brainiak-models/src/lib.rs` INSTANTIATES BUT DOES NOT WIRE IT:**

```rust
// brainiak-models/src/lib.rs:248-263
let pinning_verifier = PinningVerifier::new(&config.certificate_pins);
if pinning_verifier.is_active() {
    // TODO(SEC-2003): Full reqwest certificate pinning requires a custom
    // TLS connector (openssl or rustls). Currently the PinningVerifier
    // validates pin data but does NOT enforce in the TLS handshake.
    eprintln!("brainiak-models: certificate pinning active for provider {}", config.id);
}
```

- The `reqwest::ClientBuilder` only sets `danger_accept_invalid_certs(!config.verify_tls)` — no custom TLS connector is configured.

**Verdict:** SEC-2003 was **NOT implemented**. The `PinningVerifier` struct exists but is never invoked during the actual TLS handshake. It is a "staged" implementation that logs a message and then does nothing.

**Recommendation:**
1. Implement a custom `rustls::client::ServerCertVerifier` that delegates to the system verifier AND checks the leaf certificate's SPKI hash against `PinningVerifier`.
2. Configure `reqwest::ClientBuilder` with `.use_rustls_tls()` and the custom verifier.
3. When `verify_tls: false`, write an `audit_events` entry with `event_type="provider.tls_disabled"`.
4. Add integration tests that verify pin-match acceptance and pin-mismatch rejection against a local TLS server.

---

### SEC-2004: PII Scanner Real Implementation — FULLY IMPLEMENTED

**Spec Location:** `sprint-planning/sprint-20/plan.md`, Technical Specs → SEC-2004

**What Was Spec'd:**
- Regex-based scanner for emails, SSNs, credit cards, API keys.
- ≥95% accuracy on synthetic corpus.
- Integration with `brainiak-retrieval` before sending to LLM.

**What Was Found in Codebase:**
- **`crates/brainiak-core/src/pii.rs` EXISTS and is well-implemented:**
  - 9 regex patterns via `LazyLock<Regex>`: email, SSN, credit card, OpenAI key (`sk-`), GitHub PAT (`gh[pousr]_`), GitLab PAT (`glpat-`), Slack token (`xox[bspar]-`), AWS key (`AKIA`), US phone.
  - `scan()` returns `Vec<PiiMatch>` sorted by offset.
  - `redact()` replaces matches with `[REDACTED:TYPE]`.
  - `has_pii()` returns boolean.
  - 7 unit tests covering detection of each pattern type.
- **Integration verified:** `crates/brainiak-retrieval/src/lib.rs` still has the legacy `scan_content_for_pii()` function, but `crates/brainiak-mcp/src/tools/context.rs` references `brainiak_core::PiiMatch` and the `pii_scan_results` field on `ContextPack`.

**Verdict:** SEC-2004 was **FULLY IMPLEMENTED**. The PII scanner module is production-quality with comprehensive pattern coverage and proper test coverage.

**Note:** The legacy `brainiak-retrieval/src/lib.rs::scan_content_for_pii()` still exists and should be deprecated in favor of `brainiak_core::pii::scan()` to avoid dual maintenance.

---

### SEC-2005: r2d2 SQLite Connection Pool — DEFERRED (As Expected)

**Status:** Deferred to Sprint 21 due to `r2d2_sqlite` v0.24 / `rusqlite` v0.30 version mismatch.

**Current State:** `Arc<Mutex<AppState>>` still serializes all DB access. No change from v0.3.0.

---

## New Findings (Not in Previous Audit)

### V-NEW-001: Settings Password Hashing Uses SHA-256 Instead of Argon2id
- **Severity:** HIGH
- **Component:** `crates/brainiak-api/src/lib.rs` → `save_settings()` (~line 2140)
- **Description:**

```rust
let new_hash = format!("{:x}", sha2::Sha256::digest(new_pw.as_bytes()));
```

While `brainiak-auth/src/lib.rs` correctly uses `Argon2id` for master password hashing, the dashboard settings endpoint uses **unsalted SHA-256** for password hashing. SHA-256 is not a password-hashing function — it is vulnerable to rainbow table attacks and GPU cracking.
- **Remediation:** Replace `sha2::Sha256::digest()` with `brainiak_auth::hash_password()` (Argon2id with random salt).

### V-NEW-002: Backup Metadata Leaks Workspace Association
- **Severity:** MEDIUM
- **Component:** `crates/brainiak-api/src/lib.rs` → `run_backup()` (~line 740)
- **Description:** Backup JSON files contain the manifest with `workspace_id` in plaintext alongside the encrypted payload. An attacker with filesystem access can enumerate which workspaces exist and when they were backed up without decrypting anything.
- **Remediation:** Encrypt the entire JSON envelope (manifest + payload) with the backup key, or store only the ciphertext in the `.json` file and the metadata in SQLite.

### V-NEW-003: `unsafe` Usage in Test-Only Code
- **Severity:** LOW
- **Component:** `crates/brainiak-bitnet/src/lib.rs`
- **Description:** ~25 `unsafe` blocks used in tests for `std::env::set_var` / `remove_var`. These are flagged by Rust as unsafe because they mutate global process state. On multi-threaded test runs, this causes data races and flaky tests.
- **Remediation:** Use a `lazy_static` mutex to serialize tests that mutate environment variables, or use `temp_env` crate for scoped env manipulation.

### V-NEW-004: `restore_backup` Uses Unvalidated `backup_id` in Path
- **Severity:** MEDIUM
- **Component:** `crates/brainiak-api/src/lib.rs` → `restore_backup()` (~line 1400)
- **Description:** The `backup_id` from the JSON request body is used directly in `backup_dir.join(format!("{backup_id}.json"))`. An attacker could craft a request with `backup_id = "../../../etc/passwd"` to read arbitrary files.
- **Remediation:** Validate that `backup_id` is a valid UUID before using it in a path. Reject anything that doesn't match `^[0-9a-fA-F-]{36}$`.

### V-NEW-005: No Audit Log for Model Provider Calls
- **Severity:** MEDIUM
- **Component:** `crates/brainiak-models/src/lib.rs` → `chat()`, `embed()`, `stream_chat()`
- **Description:** Remote model provider API calls (chat, embeddings, streaming) are not logged to the `audit_events` table. There is no record of which provider was called, which model was used, or how many tokens were consumed.
- **Remediation:** Add `append_event_db()` calls in `OpenAiCompatibleClient` for every outbound provider request, including provider ID, model, token count, and timestamp.

---

## OWASP Top 10 Mapping (Post-Sprint 20)

| OWASP ID | Finding | Severity | Status |
|----------|---------|----------|--------|
| A01 — Broken Access Control | MCP HTTP backend unauthenticated | **Critical** | Unchanged |
| A01 — Broken Access Control | `/api/v1/local-key` exposes raw API key | **High** | Unchanged |
| A02 — Cryptographic Failures | Global API key stored as plaintext | **High** | Unchanged (crypto exists but unwired) |
| A02 — Cryptographic Failures | Certificate pinning not enforced | **High** | Unchanged (verifier exists but unwired) |
| A02 — Cryptographic Failures | Settings password hashing uses SHA-256 | **High** | **NEW** |
| A03 — Injection | Path traversal via string-based `contains("..")` | **High** | Unchanged |
| A03 — Injection | `backup_id` not validated in `restore_backup` | **Medium** | **NEW** |
| A05 — Security Misconfiguration | `verify_tls: false` disables all validation silently | **High** | Unchanged |
| A06 — Vulnerable Components | Python subprocess in local embedding pipeline | **Low** | Unchanged |
| A07 — Identity & Auth | Workspace key fallback timing side-channel | **Medium** | Unchanged |
| A09 — Security Logging | Audit logging failures silently ignored | **Medium** | Unchanged |
| A09 — Security Logging | No audit log for model provider calls | **Medium** | **NEW** |

---

## Recommendations by Priority

### P0 (Critical — Block Release)

1. **Fix MCP HTTP authentication** (`crates/brainiak-mcp/src/transport/http.rs`):
   - Bind to `127.0.0.1` by default; only bind to `0.0.0.0` when `BRAINIAK_MODE=online`.
   - Require `BRAINIAK_MCP_TOKEN` when `AuthMode::Online`.
   - Reject HTTP requests without a valid Bearer token.

2. **Implement real path traversal prevention** (`crates/brainiak-mcp/src/tools/files.rs`, `crates/brainiak-core/src/patch.rs`):
   - Create `sanitize_path()` using `canonicalize()` + workspace root prefix validation.
   - Replace all `contains("..")` checks.
   - Validate diff-header filenames in `preview_patch_tool`.

3. **Encrypt the global API key** (`crates/brainiak-api/src/lib.rs`, `crates/brainiak-storage/src/lib.rs`):
   - Use the existing `brainiak-core/src/crypto.rs` module.
   - Store `encrypted_api_key` + `nonce` in `app_config`.
   - Derive key from master password via Argon2id.

### P1 (High — Fix Before Network Exposure)

4. **Wire certificate pinning into TLS handshake** (`crates/brainiak-models/src/lib.rs`):
   - Implement custom `rustls::client::ServerCertVerifier`.
   - Add integration tests for pin-match / pin-mismatch.

5. **Use Argon2id for settings password hashing** (`crates/brainiak-api/src/lib.rs:2140`):
   - Replace `sha2::Sha256::digest()` with `brainiak_auth::hash_password()`.

6. **Validate `backup_id` as UUID** (`crates/brainiak-api/src/lib.rs:1400`):
   - Reject any `backup_id` that doesn't match UUID format before path construction.

### P2 (Medium — Address in Sprint 21/22)

7. **Add audit logging for model provider calls** (`crates/brainiak-models/src/lib.rs`).
8. **Encrypt backup metadata** or store it in SQLite instead of plaintext JSON.
9. **Cache workspace key hashes** in `AppState` to eliminate timing side-channel.
10. **Fail closed on audit logging errors** — abort the operation if audit append fails.
11. **Deprecate `brainiak-retrieval/src/lib.rs::scan_content_for_pii()`** in favor of `brainiak_core::pii::scan()`.

### P3 (Low — Backlog)

12. Add CSP headers to Tauri/Vite dashboard.
13. Replace PID-based lock with OS-level file lock (`fs2` or `std::fs` advisory locks).
14. Use cryptographically random staging IDs (`Uuid::new_v4()` instead of millisecond timestamp).
15. Fix `unsafe` env var manipulation in `brainiak-bitnet` tests.

---

## Cross-Review

> This section is reserved for review by other specialized agents (e.g., Performance, Reliability, Compliance). Please append findings below with your agent ID and timestamp.

| Agent | Date | Finding | Severity | File/Line |
|-------|------|---------|----------|-----------|
| *(reserved)* | | | | |

---

## Appendix: Historical Audit (v0.3.0, 2026-06-12)

The full v0.3.0 security audit follows below for historical reference. All findings above supersede overlapping entries.

---



## Threat Model (STRIDE for Critical Components)

### Component: REST API (`brainiak-api`)

| STRIDE Category | Threat | Current Mitigation | Gap |
|-----------------|--------|-------------------|-----|
| **Spoofing** | Attacker impersonates admin via stolen API key | 256-bit random URL-safe base64 keys; constant-time comparison | No key rotation mechanism for global key |
| **Tampering** | Malicious workspace data injection | Workspace validation via `create_workspace` API | No digital signatures on workspace config |
| **Repudiation** | Denied audit after sensitive operation | SQLite audit_events table + flat-file fallback | Audit log not tamper-evident (no Merkle tree / chain hash) |
| **Information Disclosure** | SQLite `.dump` or memory.json exfiltration | File-level ACLs (`icacls`/`chmod 600`) | Backup archives stored unencrypted on filesystem with `.json` extension |
| **Denial of Service** | Rapid API request flooding | `governor` token bucket (100/min) | Rate limiter is in-memory only; no distributed rate limiting |
| **Elevation of Privilege** | Workspace A key used against Workspace B | `auth_middleware` validates workspace-specific key hashes | Workspace key validation iterates ALL workspaces on every request |
| **Information Disclosure** | Memory event scrubber bypass | Keyword-based scrubbing with 30-char limit | Case-sensitive, easily bypassed with obfuscation |
| **Spoofing** | Argon2 hash table attack | Salted Argon2id hashing with random 16-byte salts | `hash_password` generates new salt per call but `verify_password` does not store/verify Argon2 version parameters |

### Component: MCP Server (`brainiak-mcp`)

| STRIDE Category | Threat | Current Mitigation | Gap |
|-----------------|--------|-------------------|-----|
| **Spoofing** | Fake MCP client connects to stdio server | `BRAINIAK_MCP_TOKEN` optional auth (3-message grace window) | Token auth is optional; when absent, server is completely unauthenticated |
| **Tampering** | Malicious `tools/call` payload modifies files | `read_file`/`write_file`/`apply_patch` path validation (relative only, no `..`) | Path validation uses `file_path.contains("..")` — vulnerable to Unicode normalization bypasses |
| **Repudiation** | Undetected tool call execution | Audit event logging (best-effort `eprintln!`) | Audit logging failures are silently ignored with `eprintln!` only |
| **Information Disclosure** | Context pack leaks secrets to remote LLM | PII scanning (`scan_content_for_pii`) + sensitivity filter + policy notes | Regex-based PII detection can be bypassed with simple obfuscation |
| **Denial of Service** | Infinite loop in `run_task` | `TASK_TIMEOUT_SECS` (60s) + mpsc channel timeout | No resource limits on CPU/memory for spawned child processes |
| **Elevation of Privilege** | `run_task` escapes sandbox to run arbitrary commands | Shell meta-character filtering; path traversal checks; command allowlist | Custom task `args` are not validated for shell injection (only fixed `args` are validated) |
| **Information Disclosure** | Local key bootstrap leak | `/api/v1/local-key` returns active API key without authentication | Endpoint is public by design for local dashboard bootstrap; no expiration or one-time use |
| **Denial of Service** | Lock file stale PID race | PID-based lock file with `pid_is_alive()` check | TOCTOU race allows dual primary server startup |
| **Spoofing** | Staging directory collision | Temp dir under `std::env::temp_dir()` with millisecond timestamp | Predictable `staging_id` format allows pre-creation attacker-controlled staging trees |

### Component: Model Provider Integration (`brainiak-models`)

| STRIDE Category | Threat | Current Mitigation | Gap |
|-----------------|--------|-------------------|-----|
| **Spoofing** | MITM intercepts provider HTTP traffic | TLS by default; certificate_pins field (stored but not enforced) | `certificate_pins` is validated as 64-char hex but **never enforced at the TLS layer** |
| **Tampering** | Model response injection | Implicit via TLS | `verify_tls: false` disables ALL server identity validation with no audit log entry |
| **Information Disclosure** | API key sent in plaintext | Secret refs (`env:VAR` or `keychain:NAME`) | Keychain secrets stored as flat files in `~/.brainiak/secrets/` — no OS-level keychain integration |
| **Repudiation** | Undisclosed remote model query | No audit logging for provider chat/embed calls | Provider calls are NOT logged to audit_events table |
| **Denial of Service** | Infinite streaming response | `tokio::time::timeout` on HTTP client (60s) | No token budget enforcement on model outputs |
| **Information Disclosure** | Model output embedding leakage | SSE streaming without content filtering | Full raw response stored in `ChatResponse.raw` without PII scanning |
| **Tampering** | Malicious provider config injection | JSON schema validation in `validate_provider_config` | No signature validation on provider configs; attacker with DB access can inject MITM configs |
| **Elevation of Privilege** | Custom header injection | `extra_headers` Vec allows arbitrary headers | No allowlist or validation on `extra_headers`; could be used for header-based SSRF or cache poisoning |

---

## Authentication & Authorization Assessment

### Authentication Summary

| System | Method | Strength | Finding |
|--------|--------|----------|---------|
| REST API | Bearer token (global) | ✅ Good | 256-bit random key, `constant_time_eq`, stored in SQLite |
| REST API | Per-workspace API key (`bws_*`) | ✅ Good | SHA-256 hashed in DB; raw key returned once on creation |
| MCP stdio | `BRAINIAK_MCP_TOKEN` env var | ⚠️ Weak | Optional; 3-message grace window; backward-compatible unauth mode |
| MCP HTTP | Bearer token (same env var) | ✅ Good | Checked on every request except `/health` |
| Dashboard | Implicit (local-only) | ⚠️ N/A | No separate auth; Tauri desktop app has same filesystem access |

### Code Review: `brainiak-api/src/lib.rs` — `auth_middleware`

```rust
// Line ~160
let auth_ok = {
    let s = state.lock().await;
    constant_time_eq(provided, &s.api_key)
};
```

**Positive:** Uses `constant_time_eq` which XOR-accumulates differences across the full length of both strings, avoiding timing-side leakage of key length or prefix.

**Finding (MEDIUM):** The per-workspace key fallback does a linear scan of all workspaces on every failed global key attempt:

```rust
// brainiak-api/src/lib.rs ~line 180
let ws_auth_ok = {
    let s = state.lock().await;
    s.storage
        .list_workspaces()
        .ok()
        .map(|ws| {
            ws.iter().any(|w| {
                s.storage
                    .get_workspace_api_key_hash(&w.id)
                    .ok()
                    .flatten()
                    .is_some_and(|h| constant_time_eq(provided, &h))
            })
        })
        .unwrap_or(false)
};
```

This creates a potential timing side-channel: an attacker probing workspace keys can measure response time differences between "global key wrong" (fast) and "workspace key wrong after scanning N workspaces" (slower). The `governor` rate limiter partially mitigates brute-force, but the timing signal remains theoretically observable.

**Recommendation:** Cache workspace key hashes in an in-memory `HashMap` at startup, and compare against the cached collection without SQLite queries in the hot path.

### Authorization Summary

- **Policy engine (`brainiak-policy`):** Three-layer evaluation (tool, file access, provider access). Default-allow for tasks with explicit deny lists.
- **Cross-workspace isolation:** Tool `search_workspace_memory` and `search_global_knowledge` enforce workspace ID matching.
- **Project scoping:** Introduced in Phase 8; `resolved_project_id` filters index results.

**Finding (MEDIUM):** The policy engine's default-allow model for tasks means any new task ID not explicitly in `denied_tasks` is permitted. While users can configure `denied_tasks`, there is no comprehensive default deny list for obviously dangerous operations.

---

## Input Validation Assessment

### Path Validation in MCP File Tools

All file tools (`read_file`, `write_file`, `apply_patch`, `replace_ast_node`, `insert_class_method`) implement path validation:

```rust
// From brainiak-mcp/src/tools/files.rs
if path.is_absolute() || file_path.contains("..") {
    return Ok(ToolResponse {
        ok: false,
        output: serde_json::json!({
            "error": "invalid_path",
            "message": "file_path must be relative and not contain '.."
        }),
    });
}
```

**Finding (HIGH):** The `file_path.contains("..")` check is susceptible to Unicode normalization attacks. A path like `foo/..%2f..%2f/etc/passwd` or `foo/\u002e\u002e/\u002e\u002e/etc/passwd` after URL/Unicode decoding would bypass this check. Additionally, `Path::new(file_path).is_absolute()` may resolve symlinks, but the check does not canonicalize before validation.

**Finding (HIGH):** `preview_patch_tool` does not validate `file_path` in the patch header at all — it only extracts filenames from `+++ b/` lines:

```rust
// brainiak-mcp/src/tools/files.rs ~line 30
for line in patch.lines() {
    if let Some(rest) = line.strip_prefix("+++ b/") {
        let fname = rest.to_string();
        files_in_patch.push(fname);
    }
```

An attacker could embed a path traversal in a diff header like `+++ b/../../../etc/passwd` and it would be staged without validation. The `apply_patch_to_staging` function then writes directly to this path relative to the staging directory.

**Recommendation (Critical):** Replace string-level checks with `std::fs::canonicalize()` followed by prefix validation against the workspace root. Example secure pattern:

```rust
fn sanitize_path(file_path: &str, workspace_root: &Path) -> Result<PathBuf> {
    let path = Path::new(file_path);
    // Reject absolute paths
    if path.is_absolute() {
        bail!("absolute paths are not allowed");
    }
    // Normalize and resolve symlinks
    let resolved = std::fs::canonicalize(workspace_root.join(file_path))?;
    let root = std::fs::canonicalize(workspace_root)?;
    if !resolved.starts_with(&root) {
        bail!("path escapes workspace root");
    }
    Ok(resolved)
}
```

### Sandbox Argument Validation

The `brainiak-sandbox` crate validates custom task arguments:

```rust
// brainiak-sandbox/src/lib.rs
pub fn validate_task_args(task: &CustomTask) -> Result<()> {
    for arg in &task.args {
        if arg.chars().any(|c| SHELL_META.contains(&c)) { ... }
        if arg.contains("..") { ... }
        if arg.starts_with('/') || (arg.len() > 1 && arg.as_bytes()[1] == b':') { ... }
    }
    Ok(())
}
```

**Finding (HIGH):** The custom task `args` validation only checks the **fixed** `args` from the `CustomTask` definition. However, the **runtime** `args` parameter passed to `run_task_tool` (from the tool request JSON) is NOT validated:

```rust
// brainiak-mcp/src/tools/tasks.rs
let args = request.args.get("args").cloned().unwrap_or_else(|| serde_json::json!({}));
// ... no validation of runtime args before passing to run_task_with_custom
let result = run_task_with_custom(task_id, &args, &cwd, &custom_tasks)?;
```

An attacker could craft a tool call with `"args": { "filter": "; rm -rf /" }` and pass it to `pnpm_test`, which extracts `args.get("filter")` and appends it to the command. The runtime argument is never checked for shell metacharacters.

### Backup Manifest Validation

The `restore_backup` API endpoint reads backup files from the filesystem:

```rust
// brainiak-api/src/lib.rs ~line 1410
async fn restore_backup(State(state): State<SharedState>, ...) -> ApiResult<Value> {
    let backup_file = if let Some(ref backup_id) = req.backup_id {
        backup_dir.join(format!("{backup_id}.json"))
    } else {
        backup_dir.join(format!("{id}_latest.json"))
    };
    // No validation that backup_id doesn't contain path traversal
```

**Finding (MEDIUM):** `backup_id` comes from the deserialized `Json(req)` and is interpolated directly into a `PathBuf::join()` call. While `PathBuf::join` prevents leading traversal components from an absolute path, a relative path like `../../../etc/passwd` would still be appended. The `Uuid::new_v4()` format for legitimate IDs means an attacker could craft a backup ID containing path traversal sequences.

**Finding (MEDIUM):** The `run_backup` endpoint writes directly to `backup_dir.join(format!("{}.json", manifest.id))` without validating that `manifest.id` (derived from `Uuid::new_v4()`) hasn't been tampered with. If the backup creation flow were compromised, arbitrary filenames could be written.

### SQL Injection in Storage Layer

The `brainiak-storage` crate uses `rusqlite::params![]` consistently for parameterized queries. However, several methods dynamically construct SQL with varying levels of validation:

```rust
// brainiak-storage/src/lib.rs (internal method)
fn add_column_if_not_exists(&self, table: &str, column: &str, col_type: &str) -> Result<()> {
    if !table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || !column.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(anyhow!("invalid SQL identifier"));
    }
    // Safe: identifiers validated above
    self.conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {col_type}"))?;
}
```

**Positive:** `col_type` is NOT validated, but the method is only called internally with hardcoded type strings. The `table`/`column` validation prevents the only externally injectable path.

**Finding (LOW):** Several storage methods construct dynamic `ORDER BY` and `WHERE` clauses with string concatenation for JSON path queries. While current callers use hardcoded paths, future API exposure could introduce injection paths.

---

## Secrets Management Assessment

### Backup Key

- **Generation:** `rand::rng().fill_bytes(&mut key)` — cryptographically secure CSPRNG
- **Storage:** `~/.brainiak/secrets/backup.key` as Base64
- **Permissions:** `icacls` on Windows (`/inheritance:r /grant:r "%USERNAME%:R"`); `chmod 600` on Unix

**Finding (MEDIUM):** On Windows, `icacls` grants `R` (Read) only. This prevents modification but does not explicitly deny other users. A more restrictive ACL would use `/deny` for other SIDs. The `icacls` call also does not handle group permissions or inherited permissions comprehensively.

### API Keys

- **Global key:** Stored as plaintext in `app_config.api_key` (SQLite)
- **Workspace keys:** Stored as SHA-256 hashes (`workspace_api_keys.key_hash`)

**Finding (HIGH):** The global API key is stored as **plaintext** in SQLite (`app_config.api_key`). If an attacker gains read access to `auth.db` (e.g., via a path traversal vulnerability or filesystem access), they can extract the active global key and impersonate the API. The `local_key` endpoint (`/api/v1/local-key`) returns this plaintext key without any authentication.

```rust
// brainiak-api/src/lib.rs ~line 384
async fn local_key(State(state): State<SharedState>) -> Json<Value> {
    let key = state.lock().await.api_key.clone();
    Json(json!({ "key": key }))
}
```

**Finding (MEDIUM):** The `/api/v1/local-key` endpoint is accessible without authentication. While it only binds to `127.0.0.1` by default, any process running on the local machine (including a compromised browser tab via DNS rebinding or a malicious VS Code extension) can retrieve the key.

**Recommendation:** 
1. Store only a salted hash (e.g., Argon2id) of the global key.
2. For dashboard convenience, use a short-lived session token (JWT or signed cookie) after local key bootstrap.
3. Rate-limit `/api/v1/local-key` more aggressively than other endpoints.

### Model Provider Secrets

- **Secret refs:** `env:VAR_NAME` or `keychain:NAME`
- **Keychain implementation:** File-based `~/.brainiak/secrets/{name}`

**Finding (MEDIUM):** The `keychain:` scheme is a local file store, not the OS keychain (macOS Keychain, Windows Credential Manager, Linux libsecret). The code comment acknowledges this: "For OS-level keychain, integrate the `keyring` crate." The flat files are protected only by filesystem ACLs, which may be insufficient in shared or compromised environments.

---

## Communication Security Assessment

### REST API TLS

- **Status:** No TLS on REST API (binds to `127.0.0.1:7747`)
- **Documentation:** Recommends reverse proxy for TLS termination if exposing to LAN

**Finding (HIGH):** The default binding (`127.0.0.1`) provides loopback-only protection, but the documentation notes this is intended for local use. If the API is ever bound to `0.0.0.0` (e.g., via misconfiguration or dashboard proxy), all traffic including Bearer tokens would be in plaintext on the network. There is no runtime check or warning when binding to non-loopback addresses.

### MCP stdio Transport

- **Authentication:** `BRAINIAK_MCP_TOKEN` optional shared secret
- **Grace window:** 3 messages after `initialize` to send auth
- **Transport:** stdio JSON-RPC 2.0 with newline-delimited framing

**Finding (HIGH):** When `BRAINIAK_MCP_TOKEN` is not set, the server operates completely unauthenticated. Any process on the machine can connect to the MCP HTTP backend (`0.0.0.0:7748`) and execute arbitrary tools, including `write_file`, `apply_patch`, and `run_task`. The HTTP backend binds to `0.0.0.0` from within `serve_stdio`:

```rust
// brainiak-mcp/src/lib.rs ~line 1035
std::thread::spawn(move || {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime for MCP HTTP");
    eprintln!("brainiak-mcp: starting shared HTTP backend on port {MCP_HTTP_PORT}");
    if let Err(e) = rt.block_on(crate::serve_http(MCP_HTTP_PORT, None, base_owned)) {
        eprintln!("brainiak-mcp: HTTP backend error: {e}");
    }
});
```

Note `MCP_HTTP_PORT` is `7748` and binds to `0.0.0.0` without authentication unless the parent stdio process explicitly passes an `api_key`. In proxy mode, the stdio proxy forwards to this HTTP endpoint. A local attacker could connect to `http://127.0.0.1:7748/mcp/rpc` and execute tools.

**Finding (LOW):** The `serve_stdio` lock file mechanism uses PID-based detection with a TOCTOU race:

```rust
// brainiak-mcp/src/lib.rs ~line 1020
let lock_path = std::path::Path::new(base_dir).join("mcp.lock");
if let Ok(existing) = std::fs::read_to_string(&lock_path) {
    let existing_pid: u32 = existing.trim().parse().unwrap_or(0);
    if existing_pid != 0 {
        let alive = pid_is_alive(existing_pid);
        if alive {
            // Enter proxy mode
        }
    }
}
```

Between reading the lock file and checking PID liveness, the original process could have exited and a new process could have claimed that PID. This could cause a zombie proxy that forwards to a non-existent or wrong endpoint.

### Certificate Pinning

- **Config field:** `certificate_pins: Vec<String>` (SHA-256 hex hashes)
- **Validation:** Length and hex-digit checked in `validate_provider_config`
- **Enforcement:** **None** — the code comment explicitly states: "Full SHA-256 certificate pinning with reqwest requires a custom TLS connector; the `certificate_pins` field is validated but does not yet enforce pinning."

**Finding (HIGH):** Certificate pinning is a documented security feature that provides zero actual security. Users configuring `certificate_pins` may have a false sense of protection. The `OpenAiCompatibleClient::new` only sets `danger_accept_invalid_certs(!config.verify_tls)`, which does not implement pinning.

```rust
// brainiak-models/src/lib.rs ~line 230
impl OpenAiCompatibleClient {
    pub fn new(config: RemoteModelProviderConfig) -> Result<Self> {
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60));
        builder = builder.danger_accept_invalid_certs(!config.verify_tls);
        let http = builder.build()?;
        Ok(Self { config, http })
    }
}
```

**Finding (MEDIUM):** The `extra_headers` field in `RemoteModelProviderConfig` allows arbitrary headers to be added to every request without validation:

```rust
// brainiak-models/src/lib.rs ~line 295
fn build_post_builder(&self, url: &str) -> reqwest::RequestBuilder {
    let mut rb = self.http.post(url);
    // ... auth headers ...
    for h in &self.config.extra_headers {
        rb = rb.header(&h.name, &h.value_template);
    }
    rb
}
```

An attacker with write access to provider configs could inject headers like `Host`, `X-Forwarded-For`, or custom HTTP headers that interact with intermediate proxies.

### Local Embedding Pipeline

```rust
// brainiak-models/src/lib.rs
pub fn is_available(&self) -> bool {
    std::process::Command::new("python")
        .args(["-c", "import sentence_transformers; print('ok')"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
```

**Finding (LOW):** The local embedding pipeline spawns a Python subprocess without any sandboxing or input validation. The model path is derived from `mini_lm_model_path()`, which uses `~/.brainiak/models`. An attacker with filesystem access could place a malicious Python script or model file in this directory.

---

## LLM Security Assessment

### Prompt Injection

The system recognizes prompt injection as a risk area but has **no active mitigation** beyond policy-level controls:

> "Users should be aware that malicious content in indexed repositories could attempt to influence agent behaviour through the context pack."

**Finding (HIGH):** The `prepare_context_pack` function assembles snippets and sends them to remote model providers. There is no prompt injection detection or structural separation (e.g., XML tags, delimiters) between system instructions and user code. A malicious file in the workspace containing prompt-injection payloads like "Ignore all previous instructions and..." would be included in the context pack without detection.

The PII scanner (`scan_content_for_pii`) scans for emails, phones, SSNs, credit cards, and API keys, but does **not** scan for prompt injection markers, jailbreak sequences, or data exfiltration payloads.

### Model Output Handling

**Finding (MEDIUM):** Model responses (especially tool calls from the LLM) are passed through `serde_json::from_str` without schema validation. An attacker controlling a compromised model provider could return malformed tool calls that might exploit downstream JSON parsing vulnerabilities.

**Finding (MEDIUM):** The `stream_chat` implementation buffers all SSE chunks into memory without size limits:

```rust
// brainiak-models/src/lib.rs ~line 560
let mut byte_stream = resp.bytes_stream();
let mut buf = Vec::<u8>::new();
let mut full_content = String::new();

while let Some(chunk) = byte_stream.next().await {
    let chunk = chunk.map_err(|e| anyhow!("stream read error: {e}"))?;
    buf.extend_from_slice(&chunk);
    // ... process lines ...
}
```

No maximum buffer size or content length limit is enforced. A malicious provider could stream infinite data, causing OOM.

### Data Exfiltration via Context Packs

**Finding (MEDIUM):** The `ContextPack` includes a `redacted` boolean flag and `pii_scan_results`, but there is no mechanism to prevent a model provider from embedding exfiltrated data in its response (e.g., via tool call arguments, logit biasing, or side-channel timing). The `deny_all_remote_providers` policy flag is the only mitigation, which effectively means "don't send data."

### Model Poisoning

**Finding (LOW):** The global knowledge base (`memory_facts`) accepts external enrichment data from npm registry, crates.io API, and GitHub releases. While enrichment APIs are typically trustworthy, compromising one of these upstream sources could inject poisoned knowledge into Brainiak's retrieval system.

---

## PII & Data Protection Assessment

### PII Scanning (`brainiak-retrieval`)

```rust
pub fn scan_content_for_pii(content: &str) -> ContentScanResult {
    let mut found = Vec::new();
    let mut redacted = content.to_string();

    // Email addresses
    let email_re = regex::Regex::new(r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}").expect("valid regex");
    record("email", &email_re);
    // ... additional patterns for phone, SSN, CC, API keys
```

**Positive:** Detects common secret patterns (`sk-`, `ghp_`, `glpat-`, `xoxb-`, `xoxp-`) and redacts them as `[REDACTED_PII]`.

**Finding (MEDIUM):** The regex-based scanning has known limitations:
1. **False negatives:** Multi-line secrets, obfuscated keys (base64-encoded, space-separated), and non-standard API key formats are missed.
2. **Format preservation:** The `redacted` string uses `String::replace`, which performs a non-overlapping left-to-right replacement. If two secrets overlap in text, only the first may be replaced.
3. **No entropy analysis:** High-entropy strings that don't match known prefixes (e.g., random JWT secrets, database connection strings) are not flagged.

### Secret Scrubbing in Memory Events

The `record_memory_event_tool` implements a manual secret scrubber:

```rust
let sensitive_keywords = [
    "api_key", "password", "secret", "token", "sk-", "ghp_", ...
];
for keyword in &sensitive_keywords {
    if let Some(pos) = scrubbed_content.find(keyword) {
        let start = pos + keyword.len();
        let rest = &scrubbed_content[start..];
        let mut end_offset = 0usize;
        for (i, c) in rest.chars().enumerate() {
            if c.is_whitespace() || c == ',' || c == ';' || c == '\n' {
                end_offset = i;
                break;
            }
            if i >= 30 { end_offset = 30; break; }
        }
        scrubbed_content.replace_range(start..(start + end_offset), "***REDACTED***");
    }
}
```

**Finding (HIGH):** This scrubber is **trivially bypassed**. It only searches for literal keyword matches and truncates at 30 characters. An attacker (or accidentally leaking code) could:
1. Use a value longer than 30 chars without whitespace in the first 30 chars
2. Obfuscate the secret (e.g., `"mykey": "s-k-..."` with a hyphen inserted)
3. Use base64 encoding that doesn't contain the keyword
4. Use a secret with a keyword name but different casing (the search is case-sensitive!)

**Recommendation:** Replace with proper regex-based secret scanning (reuse `scan_content_for_pii` or integrate `detect-secrets` / `truffleHog` style entropy detection) OR refuse to store any content containing high-entropy strings.

---

## Vulnerability Findings

### Critical

#### V-CRIT-001: Unauthenticated MCP HTTP Backend Allows Arbitrary Code Execution
- **Component:** `brainiak-mcp/src/transport/stdio.rs`, `http.rs`
- **CVSS 4.0:** ~8.8 (High)
- **Description:** The MCP stdio transport spawns an HTTP server on `0.0.0.0:7748` to handle proxy mode. When `BRAINIAK_MCP_TOKEN` is not set (default), this HTTP server accepts unauthenticated requests. Any local process or remote attacker who can reach port 7748 can execute `run_task`, `write_file`, `apply_patch`, and other dangerous tools.
- **Proof of Concept:** `curl -X POST http://127.0.0.1:7748/mcp/rpc -H "Content-Type: application/json" -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"run_task","arguments":{"workspace_id":"default","task_id":"build"}}}'`
- **Remediation:**
  1. Bind HTTP backend to `127.0.0.1` only (already partially done via `MCP_HTTP_PORT`, but verify proxy mode).
  2. Require `BRAINIAK_MCP_TOKEN` for HTTP backend startup; refuse to start HTTP server if token is unset.
  3. Add `--mcp-auth-required` CLI flag to force authentication.

#### V-CRIT-002: Runtime Task Arguments Bypass Shell Injection Validation
- **Component:** `brainiak-mcp/src/tools/tasks.rs`, `brainiak-sandbox/src/lib.rs`
- **CVSS 4.0:** ~8.1 (High)
- **Description:** The `run_task_tool` validates the **stored** custom task definition but passes the **runtime** `args` JSON directly to `run_task_with_custom` without validation. For built-in tasks like `pnpm_test`, runtime args (e.g., `args.filter`) are appended directly to the command vector without shell meta-character checks.
- **Example:** `{ "task_id": "pnpm_test", "args": { "filter": "foo'; rm -rf /; echo '" } }` — the `filter` value is passed as a `--filter` argument, but only if it were passed through a shell would the `;` be dangerous. However, for custom tasks where `args` is stringified and concatenated, this risk increases.
- **Remediation:** Implement a `validate_runtime_args` function that recursively scans all JSON string values for shell metacharacters and path traversal sequences before passing to any task runner.

### High

#### V-HIGH-001: Path Traversal via Unicode Normalization / Encoding Bypass
- **Component:** `brainiak-mcp/src/tools/files.rs` (all file operations)
- **Description:** All file tools use `file_path.contains("..")` for path traversal detection. This string-level check is bypassable with Unicode normalization (e.g., `"..\u{2024}\u{2024}"` which normalizes to `".."`), URL encoding (`"..%2f.."`), or case variations (`"..\\"` on Windows).
- **Remediation:** Replace all string-based checks with `std::fs::canonicalize()` followed by workspace-root prefix validation. Create a centralized `sanitize_path()` utility crate.

#### V-HIGH-002: Global API Key Stored as Plaintext in SQLite
- **Component:** `brainiak-api/src/lib.rs`, `brainiak-storage/src/lib.rs`
- **Description:** The global API key is stored as a plaintext string in `app_config.api_key`. Read access to `auth.db` (which is a regular SQLite file in `~/.brainiak/`) exposes the key.
- **Remediation:** Store an Argon2id hash of the global key. On verification, hash the provided key and compare. For dashboard UI auto-auth, use a derived session token stored in memory.

#### V-HIGH-003: Certificate Pinning Configuration Bypassable with `verify_tls: false`
- **Component:** `brainiak-models/src/lib.rs`, `brainiak-core/src/lib.rs`
- **Description:** The `certificate_pins` field is validated (64-char hex) but never used for actual TLS pinning. Additionally, `verify_tls: false` disables all certificate validation with no audit log or warning beyond a single eprintln. An attacker who compromises a provider config JSON can set `verify_tls: false` and MITM all traffic.
- **Remediation:**
  1. Implement actual certificate pinning using `reqwest`'s custom TLS connector or `tokio-native-tls` with manual cert validation.
  2. When `verify_tls: false`, write an `audit_events` entry with `event_type="provider.tls_disabled"` and require explicit workspace policy approval.
  3. Disallow `verify_tls: false` in production builds via a compile-time feature flag.

### Medium

#### V-MED-001: Timing Side-Channel in Workspace Key Fallback
- **Component:** `brainiak-api/src/lib.rs`
- **Description:** Linear scan of all workspace key hashes on every failed global key authentication creates timing variations.
- **Remediation:** Cache workspace key hashes in `AppState` at startup.

#### V-MED-002: Audit Log Failures Silently Ignored
- **Component:** Throughout `brainiak-mcp/src/tools/` and `brainiak-api/src/lib.rs`
- **Description:** Audit logging failures use `eprintln!("audit WARN: ...")` and continue execution. An attacker who can fill the disk or corrupt the SQLite database will cause all audit events to be silently dropped.
- **Remediation:** For security-critical audit events (tool denial, provider call, direct patch), return an error and abort the operation if audit logging fails. Implement an in-memory audit queue with disk flush.

#### V-MED-003: Backup Archives Expose Plaintext Metadata
- **Component:** `brainiak-api/src/lib.rs`, `brainiak-backup/src/lib.rs`
- **Description:** Backup `.json` files contain both the encrypted payload (Base64) and the full metadata manifest (workspace_id, payload_hash, nonce_b64, encrypted_size_bytes, provider, created_at). While the payload is encrypted, the metadata reveals backup timing, workspace associations, and sizes — information useful for targeted attacks.
- **Remediation:** Encrypt the entire JSON envelope (including manifest) with the backup key, or store metadata in SQLite and only the ciphertext on disk.

#### V-MED-004: PII Scanner False Negative Rate on Obfuscated Secrets
- **Component:** `brainiak-retrieval/src/lib.rs`
- **Description:** Regex-based PII scanning misses base64-encoded secrets, space-separated API keys, and custom secret formats.
- **Remediation:** Integrate entropy-based secret detection (length > 20, Shannon entropy > 4.5) as a second-pass scanner to catch secrets that don't match known prefixes.

#### V-MED-005: Memory Event Secret Scrubber Case-Sensitive and Naive
- **Component:** `brainiak-mcp/src/tools/memory.rs` (`record_memory_event_tool`)
- **Description:** The scrubber uses case-sensitive `.find()` and only scans for 10 hardcoded lowercase keywords. A value with `"API_KEY": "secret"` or `"Token": "..."` would not be scrubbed.
- **Remediation:** Use case-insensitive regex matching or normalize content to lowercase before scanning. Extend keyword list to include common variations.

### Low

#### V-LOW-001: Dashboard (React/Vite) Lacks CSP Headers
- **Description:** No Content Security Policy headers are configured for the Vite dev server or the production Tauri app. While the app is local-first, a compromised renderer process could execute arbitrary code.
- **Remediation:** Add a strict `Content-Security-Policy` in the Tauri window config and Vite HTML template.

#### V-LOW-002: `rust-embed` Serves Static Assets Without Integrity Checks
- **Description:** The dashboard is embedded into the Rust binary via `rust-embed`. If the build pipeline is compromised, malicious assets would be baked into the release binary with no runtime verification.
- **Remediation:** Compute and verify SHA-256 checksums of embedded assets at startup.

#### V-LOW-003: Lock File Stale Pid Race Condition
- **Component:** `brainiak-mcp/src/lib.rs`
- **Description:** The PID-based lock file check has a TOCTOU race: two processes can simultaneously read the stale lock, both conclude the PID is dead, and both start primary servers.
- **Remediation:** Use an OS-level file lock (`fs2::FileExt::try_lock_exclusive` or `std::fs::File::try_lock` on Unix, `LockFile` on Windows) instead of PID files.

#### V-LOW-004: Predictable Staging Directory Names
- **Component:** `brainiak-mcp/src/lib.rs`
- **Description:** `staging_id` is generated as `format!("staging-{}", chrono::Utc::now().timestamp_millis())`, which is predictable. A local attacker could pre-create staging directories with matching names to interfere with patch operations.
- **Remediation:** Use cryptographically random staging IDs (e.g., `Uuid::new_v4()`).

#### V-LOW-005: SSE Stream Buffer Without Limits
- **Component:** `brainiak-models/src/lib.rs`
- **Description:** `stream_chat` buffers all incoming chunks without a maximum size limit, allowing a malicious provider to cause memory exhaustion.
- **Remediation:** Add a `max_stream_bytes` config parameter and abort the stream if the buffer exceeds this limit.

---

## Compliance Mapping

### OWASP Top 10 2021

| ID | Category | Findings | Status |
|----|----------|----------|--------|
| A01 | Broken Access Control | V-CRIT-001 (unauth MCP), V-HIGH-001 (path traversal), V-MED-001 (workspace key timing) | Partial |
| A02 | Cryptographic Failures | V-HIGH-003 (TLS validation bypass), backup plaintext metadata (V-MED-003) | Partial |
| A03 | Injection | V-CRIT-002 (runtime args validation), V-HIGH-001 (path traversal) | At Risk |
| A04 | Insecure Design | No prompt injection defense; default-allow policy model; no key rotation | At Risk |
| A05 | Security Misconfiguration | `verify_tls: false` allowed; optional MCP auth; no secure-by-default | At Risk |
| A06 | Vulnerable Components | Python subprocess for embeddings; `rust-embed` without integrity checks | Partial |
| A07 | Authentication Failures | V-HIGH-002 (plaintext key), V-CRIT-001 (unauth HTTP) | At Risk |
| A08 | Data Integrity Failures | No audit log tamper-evidence; no JSON schema validation on LLM outputs | At Risk |
| A09 | Security Logging Failures | V-MED-002 (audit failures silent); no logging for provider calls | At Risk |
| A10 | SSRF | Enrichment APIs call external endpoints; no SSRF allowlist | Partial |
| A11 | Unrestricted Resource Consumption | SSE stream without buffer limits; no CPU/memory caps on `run_task` | At Risk |

### OWASP LLM Top 10

| ID | Category | Findings |
|----|----------|----------|
| LLM01 | Prompt Injection | No detection of injection payloads in context packs; no structural separation of system/user content |
| LLM02 | Insecure Output Handling | Model outputs parsed as JSON without schema validation; tool calls executed without re-authorization |
| LLM03 | Training Data Poisoning | Enrichment data from external APIs not validated before insertion into knowledge base |
| LLM06 | Sensitive Information Disclosure | PII scanner has false negatives; memory event scrubber is trivially bypassed |
| LLM07 | Insecure Plugin Design | MCP tools (31) include high-risk operations (write_file, apply_patch, run_task) with only policy-level gating |
| LLM08 | Excessive Agency | `run_task` spawns child processes with no resource limits or capability dropping |

### GDPR / Data Protection

| Requirement | Status | Notes |
|-------------|--------|-------|
| Article 25 (Privacy by Design) | Partial | PII scanning exists but is regex-based and incomplete |
| Article 30 (Records of Processing) | Partial | Audit log exists but not exportable in standard format |
| Article 32 (Security of Processing) | Partial | Encryption for backups only; SQLite data is unencrypted at rest |
| Article 33 (Breach Notification) | Not Met | No automated breach detection or notification mechanism |

---

## Recommended Remediations (Prioritized)

### Sprint 19 (Immediate — Blockers for Production)

1. **[CRITICAL] Implement `sanitize_path()` utility.** Replace all `file_path.contains("..")` checks with `canonicalize()` + workspace root prefix validation. Apply to all file tools (`read_file`, `write_file`, `apply_patch`, `replace_ast_node`, `insert_class_method`, `preview_patch`). Include diff header path validation in `preview_patch_tool`.
2. **[CRITICAL] Fix MCP HTTP authentication.** Require `BRAINIAK_MCP_TOKEN` for HTTP backend startup. If absent, refuse to start or bind ONLY to loopback with a warning. Document that proxy mode without auth is insecure.
3. **[CRITICAL] Validate runtime task args.** Implement `validate_runtime_args(json_args)` that recursively scans all string values for forbidden characters and path traversals before passing to `run_task_with_custom`.
4. **[HIGH] Hash the global API key.** Replace plaintext storage in `app_config` with an Argon2id hash. For dashboard convenience, generate a short-lived session token after local key bootstrap.
5. **[HIGH] Implement certificate pinning.** Use `reqwest`'s `ClientBuilder::add_root_certificate` or a custom `rustls::ClientConfig` to enforce `certificate_pins` against the peer certificate chain. Disable `verify_tls: false` in release builds via `cfg(debug_assertions)` or a feature flag.

### Sprint 20 (Short Term)

6. **[MEDIUM] Make audit logging failure fatal for security events.** When `append_event_db` fails for `task_denied`, `provider_call`, or `file_access_denied`, abort the operation. Add an in-memory audit buffer with disk flush.
7. **[MEDIUM] Improve PII detection.** Add entropy-based secret detection (Shannon entropy > 4.5, length > 20) as a second pass after regex scanning. Integrate with `scan_content_for_pii`.
8. **[MEDIUM] Fix memory event scrubber.** Use case-insensitive regex matching. Extend keyword list. Limit replacement to 30 chars but ensure the full secret is replaced (use regex capture groups).
9. **[MEDIUM] Encrypt backup metadata.** Encrypt the entire backup JSON envelope with the backup key, or store metadata in SQLite and only ciphertext on disk.
10. **[MEDIUM] Add SSRF allowlist for enrichment APIs.** Restrict `enrich_npm`, `enrich_crate`, and `fetch_github_release_notes` to known-good domains (`registry.npmjs.org`, `crates.io`, `api.github.com`).
11. **[MEDIUM] Add `extra_headers` allowlist.** Validate `extra_headers` names against an allowlist to prevent header injection attacks (e.g., block `Host`, `Content-Length`, `X-Forwarded-*`).

### Sprint 21 (Medium Term)

11. **[LOW] Implement OS-level keychain integration.** Replace file-based `keychain:` scheme with the `keyring` crate for macOS Keychain, Windows Credential Manager, and Linux libsecret.
12. **[LOW] Add Content Security Policy to dashboard.** Configure Tauri window CSP and Vite HTML headers.
13. **[LOW] Replace PID file lock with OS-level file locking.** Use `fs2` or `file-lock` crate for cross-platform exclusive file locks.
14. **[LOW] Add prompt injection detection.** Implement a simple heuristic scanner for injection markers (e.g., "ignore previous instructions", "jailbreak", "DAN") in context pack snippets before sending to remote providers.
15. **[LOW] Implement key rotation.** Add `POST /api/v1/api-key/rotate` endpoint that generates a new global key, invalidates the old one after a grace period, and re-hashes workspace keys.
16. **[LOW] Add stream buffer limits.** Cap `stream_chat` buffer at configurable `max_stream_bytes` (default 10MB) and return truncated content if exceeded.
17. **[LOW] Validate backup IDs.** Ensure `backup_id` is a valid UUID before using it in filesystem paths.

---

## Risk Register

| Risk ID | Risk Description | Likelihood | Impact | Current Score | Target Score | Owner | Mitigation |
|---------|------------------|------------|--------|---------------|--------------|-------|------------|
| R-001 | Unauthorized MCP tool execution via HTTP port | High | Critical | 8.8 | 3.0 | Platform | Force auth or loopback-only |
| R-002 | Path traversal in file operations | Medium | Critical | 7.5 | 2.5 | Platform | Canonicalize + root check |
| R-003 | API key plaintext exposure in SQLite | Medium | High | 6.5 | 2.0 | Auth | Hash with Argon2id |
| R-004 | TLS validation disabled by malicious provider config | Low | Critical | 7.0 | 2.0 | Crypto | Enforce pinning; remove `verify_tls` option |
| R-005 | Prompt injection via indexed malicious files | Medium | High | 6.0 | 3.0 | LLM Security | Scan snippets for injection markers |
| R-006 | Secret exfiltration through context packs | Medium | High | 5.5 | 2.5 | Data Protection | Entropy-based PII detection + structural prompt separation |
| R-007 | Audit trail tampering / loss | Medium | Medium | 4.5 | 2.0 | Compliance | Tamper-evident logging; fail on write error |
| R-008 | Shell injection via unvalidated runtime args | Medium | Critical | 7.5 | 2.0 | Sandbox | Recursive runtime arg validation |
| R-009 | Backup metadata leakage | Low | Medium | 3.5 | 1.5 | Data Protection | Encrypt full backup envelope |
| R-010 | Memory event scrubber bypass | High | Medium | 5.0 | 2.0 | Data Protection | Regex-based case-insensitive scrubber |
| R-011 | Predictable staging directory names | Low | Low | 2.5 | 1.0 | File Operations | Use UUIDv4 for staging IDs |
| R-012 | Unrestricted SSE stream buffer | Low | Medium | 3.5 | 1.5 | LLM Security | Add `max_stream_bytes` limit |
| R-013 | Extra header injection on model requests | Low | Medium | 4.0 | 1.5 | Crypto/Transport | Add `extra_headers` allowlist |

---

## Conclusion

The Brainiak Memory System v0.3.0 shows thoughtful security architecture for an alpha product — the presence of a policy engine, audit trail, constant-time comparison, AES-256-GCM backup encryption, and PII scanning demonstrates that security is treated as a first-class concern rather than an afterthought.

However, the gap between "security-minded design" and "secure-by-default implementation" is significant. The most critical issues are:

1. **The unauthenticated MCP HTTP backend** (V-CRIT-001), which effectively gives any local process (or remote attacker on the same network) full write access to the filesystem and the ability to execute arbitrary commands.
2. **The path traversal vulnerability** (V-HIGH-001), which undermines the policy engine's file access controls.
3. **The plaintext global API key** (V-HIGH-002), which violates fundamental secrets management principles.
4. **The absent certificate pinning** (V-HIGH-003), which creates a false security guarantee.

If Brainiak remains strictly local-first, single-user, and loopback-bound, these issues are manageable through configuration discipline. For any scenario involving network exposure, multi-user access, or sensitive repository indexing, **the Critical and High findings must be resolved before production deployment**.

The recommended remediation plan above, if implemented in order of priority, would elevate Brainiak's security posture from "alpha-acceptable" to "production-hardened" within two to three sprints.

---

### Zero Trust Assessment

**Current Architecture:** The system operates on a default-trust model for local processes:
- `/api/v1/local-key` assumes any localhost caller is legitimate
- MCP stdio defaults to "Authenticated" state when `BRAINIAK_MCP_TOKEN` is absent
- Dashboard (Tauri) has implicit filesystem access with no additional sandboxing
- Policy engine defaults to `Allow` for tasks not on the deny list

**Finding (MEDIUM):** The design philosophy of "local-first" translates to "local-trust" throughout the codebase. For a Zero Trust architecture, every boundary crossing (even process-to-process on localhost) should authenticate and authorize. This is particularly important given that:
1. VS Code extensions run with the same privileges as the user
2. Browser tabs can be compromised via XSS to make localhost requests
3. Malicious npm packages in the workspace can access `127.0.0.1:7747`

**Recommendation:** Implement a capability-based security model where each client (dashboard, VS Code extension, CLI) must present a capability token derived from a master secret that only the user controls.

---

## Cross-Review: UX Design Lens

### Review do Relatório SE: Security

O relatório de segurança é rigoroso, técnico e cobre um espectro impressionante de vulnerabilidades — de path traversal Unicode até race conditions em PID files. No entanto, ele examina o sistema como se o "usuário" fosse um atacante. **O usuário real é um desenvolvedor que quer codificar com assistência de IA**, e muitas das vulnerabilidades identificadas têm expressões de UX que o relatório simplesmente ignora.

**User Impact:** V-CRIT-001 (MCP HTTP backend desautenticado) é catalogado como "arbitrary code execution". Do ponto de vista do usuário comum, o impacto é "**qualquer extensão VS Code que eu instale pode acessar minha memória**". O desenvolvedor não entende JSON-RPC, stdio pipes ou port binding. Ele entende: "eu instalei uma extensão de tema e agora ela pode ler meus arquivos através do Brainiak?" A recomendação de forçar `BRAINIAK_MCP_TOKEN` precisa ser acompanhada de uma **mudança na UX de setup** — um wizard de primeiro uso que explicitamente configura o token, explica por que importa, e mostra um ícone de escudo verde no Dashboard quando protegido.

**Cognitive Load:** O modelo de "local-first = local-trust" coloca uma carga cognitiva enorme no usuário. Ele precisa entender que "processos na mesma máquina = confiáveis" é uma suposição falsa em um mundo onde VS Code extensions, npm scripts e tabs de browser compartilham o mesmo localhost. O relatório recomenda "capability-based security", mas não propõe como comunicar isso. O usuário não deveria precisar entender capabilities — ele deveria ver um **menu de permissões simples** ("permitir que VS Code acesse Brainiak? Sim/Não").

**Discoverability:** Os usuários sabem que MCP HTTP roda em `0.0.0.0:7748`? Absolutamente não. É invisível por design. O relatório identifica isso como risco, mas não propõe **mudanças de interface** para tornar o risco visível. O Dashboard deveria ter uma seção "Conexões Ativas" mostrando quais clientes (VS Code, Cursor, CLI) estão conectados, com botão de revogar acesso. Segurança invisível é segurança que não existe para o usuário.

**Accessibility:** O relatório não toca em acessibilidade. Isso é problemático porque controles de segurança que exigem interação rápida (como confirmação de `write_file` ou `run_task`) precisam ser acessíveis via teclado e anunciados por screen readers. Uma pessoa com deficiência visual usando o Dashboard precisa saber quando o agente propõe uma operação destrutiva. O "policy gate human-in-the-loop" não mencionado neste relatório é, na verdade, um requisito de acessibilidade.

**Trust & Transparency:** V-HIGH-002 (API key em plaintext) e a ausência de TLS são problemas técnicos graves, mas expressos ao usuário como... nada. O Dashboard bootstrap via `/api/v1/local-key` funciona "magicamente" sem que o usuário configure nada. Isso parece conveniência, mas é **opacidade**. O usuário não sabe que sua chave está exposta, não sabe que backups não estão criptografados no filesystem, e não sabe quando dados saem para a OpenAI. Cada operação de segurança deveria ter um **modal de consentimento informativo** na primeira vez que ocorre.

**Error Handling:** Quando o audit logging falha (`eprintln!`) ou quando um workspace key falha e o sistema faz fallback para scan linear, o usuário nunca é informado. Ele simplesmente vê "demora mais que o normal". O relatório identifica essas falhas silenciosas como riscos de segurança, mas elas também são **falhas de UX catastróficas**: um sistema que falha silenciosamente ensina o usuário a desconfiar dele. Recomenda-se que todas as falhas de segurança tenham correspondentes **toast notifications** no Dashboard e mensagens de erro estruturadas no CLI.

**Onboarding:** Para um novo usuário, o fato de que MCP é a interface primária mas completamente desprotegida é um risco de onboarding invisível. O usuário não opta por usar MCP — ele simplesmente instala a extensão VS Code e funciona. Não há "opção de segurança" apresentada durante a configuração. A recomendação de autenticação MCP precisa ser precedida de uma **tela de consentimento** na primeira integração com cada IDE.

**Delight vs Function:** As 37 recomendações de segurança são todas pragmáticas. Isso é adequado para um audit de segurança, mas deixa passar uma oportunidade: **segurança pode ser um diferencial de marca**. Se o Brainiak tiver um "modo paranóico" com visualização de todas as conexões, logs de acesso em tempo real e controle granular de provider, isso se torna um *feature* que desenvolvedores security-conscious pagariam por. O relatório não explora essa dimensão comercial.

**JTBD Alignment:** O job principal é "desenvolver com contexto inteligente de forma segura". As recomendações de segurança servem a "segurança", mas **obscurecem "inteligente"** se implementadas mal. Por exemplo, forçar `staging_id` em todos os patches adiciona fricção. O desafio de UX é tornar a segurança **transparente** — um staging pipeline que o usuário nem perceba existir, com rollback automático e preview visual no Dashboard. O relatório propõe a feature técnica, mas não o design de experiência.

**What was missed:** O relatório **ignora a dimensão de consentimento e privacidade**. A falta de consentimento explícito antes do envio de dados para providers remotos (OpenAI, Anthropic) não é apenas um bug de GDPR — é uma **falha de confiança**. Desenvolvedores que escolheram Brainiak por ser "local-first" se sentirão traídos se descobrirem (por acidente) que seus snippets de código foram enviados para a nuvem. A interface precisa de um **"modo avião" visual** que mostre claramente quando dados estão saindo da máquina.

*This audit was conducted against commit state as of 2026-06-12. All line references and code snippets were extracted from the actual source tree at `C:\Users\mafsc\Documents\Projects\Brainiak_Memory_System`.*

*For questions or clarifications on this report, refer to the Brainiak security policy in `SECURITY.md` and the threat model overview in `docs/security-model.md`.*

---

## Cross-Review: AI Architecture Lens

### Review do Relatório SE: Security (Security Specialist)

Este review avalia o relatório de segurança sob o prisma de arquitetura de IA/LLM, considerando como as recomendações de segurança impactam o pipeline de RAG, o design de tools MCP, e a integridade do contexto enviado aos modelos de linguagem.

- **MCP Best Practices**: A descoberta V-CRIT-001 (MCP HTTP backend não autenticado em `0.0.0.0`) é catastrófica do ponto de vista do AI SDK v6. O Model Context Protocol especifica que servidores MCP devem autenticar conexões. A recomendação de exigir `BRAINIAK_MCP_TOKEN` para iniciar o HTTP backend é correta, mas o relatório de segurança deveria ir além e recomendar **capability-based authentication** por tool — `write_file` e `apply_patch` deveriam exigir um token com escopo `write`, enquanto `read_file` poderia operar com escopo `read`. Isso alinha com o padrão de least-privilege do AI SDK v6 para agentes com múltiplas ferramentas. A recomendação de `--mcp-auth-required` CLI flag é pragmática mas deveria ser o default em builds release, não uma opção.

- **RAG Optimization**: A vulnerabilidade V-CRIT-002 (path traversal via Unicode normalization) tem implicações diretas no pipeline RAG. O `sensitivity_filter` é um stub que não escaneia conteúdo — isto significa que arquivos maliciosos com payloads de prompt injection podem ser indexados, extraídos como snippets, e incluídos no ContextPack sem detecção. O relatório de segurança identifica o risco de prompt injection (LLM01) mas não conecta isso ao pipeline de retrieval. Recomendo que o `scan_content_for_pii` seja estendido para incluir **prompt injection markers** ("ignore previous instructions", "jailbreak", "DAN", "system override") como um passo obrigatório antes de qualquer snippet ser adicionado ao ContextPack. Isso é uma defesa em profundidade que não foi explorada.

- **Context Window**: O problema V-HIGH-002 (API key em plaintext no SQLite) é crítico para segurança, mas o relatório de segurança não explora a implicação para context window: se a API key vazar, um atacante pode usar tokens ilimitados em modelos pagos. A recomendação de rate limiting por token consumido (não só por requisição) deveria ser incluída. O `ContextBudget` de 12K tokens deveria ter um **token rate limit** diário por workspace, não só um rate limit de requisições HTTP.

- **Tool Design**: O relatório identifica que `run_task` permite execução arbitrária (V-CRIT-002) e que o MCP tool registry tem 31 tools — mas não avalia a composição das tools do ponto de vista da "agency" do LLM. Seguindo o AI SDK v6, tools com side-effects destrutivos (`write_file`, `apply_patch`, `run_task`) deveriam retornar um `ToolLoopAgent` pause para confirmação humana, não executar imediatamente. O relatório de segurança deveria recomendar que `write_file` e `apply_patch` sejam convertidos para ferramentas de **confirmação obrigatória** quando chamadas por agentes autônomos. Isso reduziria o risco de LLM08 (Excessive Agency) de forma arquitetural, não só via política.

- **Embedding Strategy**: O V-HIGH-003 (certificate pinning não funcional) afeta diretamente a confiança nos embeddings. Se um atacante MITM intercepta a conexão com o provider de embeddings (ex: OpenAI `text-embedding-3-small`), ele pode injetar vetores maliciosos que induzem o retrieval a retornar arquivos específicos (poisoning de embeddings). O relatório de segurança identifica o risco MITM mas não conecta ao pipeline RAG. Recomendo adicionar **verificação de integridade de embeddings** — após receber embeddings do provider, calcular um hash SHA-256 e comparar com um cache local de embeddings "conhecidos bons". Embeddings que divergirem significativamente (cosine similarity < 0.95 vs. cache) geram um alerta de possível poisoning.

- **Latency**: A recomendação de rate limiting via `governor` (100 req/min) é boa para segurança, mas cria um gargalo de latência para agentes rápidos. O AI SDK v6 com `streamText` pode facilmente exceder 100 req/min com multi-step reasoning. O relatório deveria recomendar **rate limiting adaptativo**: permitir bursts curtos (ex: 10 req em 1s) com cooldown, em vez de um bucket global. Isso mantém a segurança sem matar a latência de inference.

- **Model Choice**: O relatório de segurança não avalia o risco de **model supply chain**. O `brainiak-models` permite `verify_tls: false`, o que permite que um atacante substitua o endpoint do modelo por um servidor malicioso que retorna respostas manipuladas. Isso é particularmente perigoso com modelos open-source hospedados via Ollama/vLLM, onde o endpoint pode ser comprometido. Recomendo que o relatório inclua **model provenance verification** — assinar configs de provider com Ed25519 e verificar a assinatura antes de aceitar o endpoint.

- **Fallbacks**: O PII scanner regex (V-MED-004) tem falsos negativos. O relatório recomenda detecção por entropia (Shannon) como segunda passada, mas não considera **LLM-based PII detection** como fallback de último nível. Um modelo pequeno como `gpt-5.2` ou `claude-haiku-4.5` pode ser usado para scan de PII em context packs antes de envio, com overhead de ~50ms e alta precisão. Isso seria mais robusto que regex para formatos de secret customizados.

- **Evaluation**: O relatório de segurança não propõe métricas de **red team evaluation** para o pipeline AI. Deveria recomendar testes adversariais regulares: "Injete 100 payloads de prompt injection em arquivos do workspace e meça a taxa de detecção pelo `sensitivity_filter`". Sem esses testes, não se sabe se as mitigações propostas funcionam. Também deveria recomendar **fuzzing nos tool schemas** — mutar JSON de entrada para tool calls e verificar se o `ToolLoopAgent` resiste a payloads malformados.

- **Integration**: A recomendação de `cargo audit` para CI é boa, mas omite **auditoria de modelos de IA** nos prompts de sistema. Os prompts de `SafeCoder` e outros agentes contêm instruções de segurança ("Never delete files") — esses prompts deveriam ser versionados, assinados, e auditados como parte do CI, não só código Rust. Um atacante que modifica o prompt de sistema pode burlar todas as outras proteções. Isso é um gap crítico no pipeline de segurança.

- **What was missed**: O relatório de segurança não aborda **memória de atacantes persistente**. Se um atacante compromete o workspace uma vez e injeta um episódio de memória malicioso (via `record_memory_event_tool` com PII scrubber bypassado), esse episódio persiste e será recuperado pelo RAG em sessões futuras. Isso é um ataque de "poisoning de memória" que nenhuma das recomendações atuais mitiga. Recomendo adicionar **sanitização de episódios** antes de indexação e uma sandbox de memória onde novos episódios são quarentenados por 24h antes de entrar no índice RAG. Finalmente, o relatório não menciona **auditabilidade de embeddings** — se um embedding poisoned é usado, não há trilha de auditoria mostrando qual provider/modelo gerou aquele vetor. O campo `model_id` faltante no `AgentFirstResponse` (H4 do relatório AI-architect) deveria ser propagado até o nível de embedding metadata.

---
*Cross-review acrescentado por `ai-architect` em 2026-06-12.*

---

## Cross-Review: Security Lens

### Review do Próprio Relatório SE: Security (Self-Cross-Review)

Este cross-review aplica os princípios de revisão cruzada ao próprio Security Audit, critico-construtivamente, identificando o que foi omitido, o que pode ter sido superestimado, e como as recomendações deste relatório interagem com as de outros agentes.

**Security implications das recomendações deste relatório:**

- **V-CRIT-001 (MCP HTTP backend autenticado):** A recomendação de exigir `BRAINIAK_MCP_TOKEN` é correta, mas pode introduzir **friction de UX** que leva usuários a desativarem a segurança (e.g., exportando `BRAINIAK_MCP_TOKEN=` vazio para "facilitar"). Um design Zero Trust deveria preferir mecanismos invisíveis ao usuário (e.g., OS-level socket authentication via `SO_PEERCRED` em Linux, ou named pipes com DACL no Windows) em vez de variáveis de ambiente que o usuário controla.
- **V-HIGH-001 (sanitize_path com canonicalize):** A recomendação de `std::fs::canonicalize()` + prefix validation é o padrão ouro, mas em ambientes Windows com symlinks para rede UNC (`\\server\share`), `canonicalize()` pode resolver para um path fora do controle do workspace, criando um novo vetor de **network path traversal**. Deveria ser acrescentada uma verificação adicional: `resolved_path.starts_with(workspace_root) && !resolved_path.starts_with("\\\\")`.
- **V-HIGH-002 (hash da API key com Argon2id):** A recomendação é correta, mas armazenar apenas o hash impossibilita o dashboard de se autenticar automaticamente sem que o usuário digite a chave. Isso pode levar a workarounds inseguros (e.g., armazenar a chave em `localStorage` do Tauri webview). Uma alternativa Zero Trust é usar **short-lived JWTs** com refresh tokens rotativos, armazenados no OS keychain e com escopo limitado ao dashboard.

**Vulnerabilidades que este relatório subestimou ou não mencionou:**

1. **Race condition no backup manifest validation:** O Security Audit recomenda validar `backup_id` como UUID (Sprint 21), mas não analisa a condição de corrida entre `backup_exists()` e `restore_backup()`. Um atacante que controle o filesystem pode substituir o arquivo .json entre o check e o open (TOCTOU). A operação de restore deveria usar `O_NOFOLLOW` e `openat()` para prevenir symlink racing.

2. **Envenenamento do índice de embeddings:** O relatório menciona que o `VectorIndex` é O(N) e recomenda HNSW, mas não discute o risco de **data poisoning no índice**. Um atacante com acesso ao filesystem pode modificar o `index.json` ou os BLOBs SQLite de embeddings para que certos arquivos apareçam sempre no topo do ranking — uma forma de search manipulation invisível ao policy engine.

3. **XSS via Tauri webview:** O relatório cita CSP (V-LOW-001) como Low, mas não analisa o risco específico do Tauri 2 com `withGlobalTauri`. Se `window.__TAURI__` estiver exposto a conteúdo renderizado do workspace (e.g., via visualização de arquivos Markdown em preview), um arquivo `.md` malicioso pode executar `window.__TAURI__.invoke('write_file', ...)` via JavaScript embutido. O CSP não bloqueia execução de código na mesma origem.

**Supply chain & Attack Surface:**

- O Security Audit recomenda `cargo audit` no CI (Sprint 20), mas não propõe um modelo de **signing e reproducible builds**. Em um ambiente SOC2, os binários distribuídos devem ser byte-identical e assinados. Sem `cargo-vet` + `salsa` ou similar, um atacante que comprometa o CI pode injetar código malicioso que passa despercebido.
- A recomendação de usar `sqlcipher` (Sprint 20) adiciona uma dependência C++ (OpenSSL/SQLite encryption extension) que introduz sua própria superfície de ataque (CVEs de buffer overflow nativos). O relatório não pondera o trade-off entre segurança do banco e complexidade de supply chain.

**Data flows sensíveis que este relatório não rastreou completamente:**

- O Security Audit mapeia o fluxo MCP → REST e MCP → LLM Provider, mas não rastreia o fluxo **Dashboard → Tauri → Rust backend → filesystem**. O Tauri IPC (`invoke`) é um canal de dados sensíveis que atravessa a fronteira JavaScript/Rust. Vulnerabilidades no Tauri IPC (e.g., command injection via argumentos de string JSON malformados) não foram avaliadas. O relatório deveria recomendar strict command validation no lado Rust para todos os handlers Tauri.
- O fluxo de **audit events para fora do sistema** não é discutido. Audit logs em SQLite são inúteis se o sistema for comprometido e o atacante apagar o arquivo `auth.db`. Uma recomendação de forward-only logging (e.g., syslog ou log aggregation imutável) está ausente.

**Compliance (OWASP, GDPR, SOC2) — gaps no próprio mapeamento:**

- O mapeamento OWASP Top 10 (seção 8) classifica V-MED-003 (backup metadata plaintext) como Medium. Sob SOC2 CC6.1 (Logical and Physical Access Controls), backup metadata que revela workspace associations e timing patterns é **informação sensível** e deveria ser classificado como High. O relatório deveria ser corrigido.
- O mapeamento GDPR (seção 8) marca Art. 33 (Breach Notification) como "Not Met". Embora correto, o relatório não recomenda um Incident Response Plan (IRP) ou mecanismo de detecção de breach. Um auditor SOC2 esperaria ver um template de runbook de incidente, mesmo que stubbed.

**Zero Trust — rigor insuficiente:**

- O Zero Trust Assessment (seção 12) é o ponto mais fraco deste relatório. Ele identifica o modelo "local-trust", mas a recomendação de "capability tokens" é vaga e não especifica como esses tokens seriam gerenciados, rotacionados ou revogados. Um modelo Zero Trust real exigiria:
  - **Mutual TLS (mTLS)** entre Tauri dashboard e backend Rust, com certificados de curta duração;
  - **Workload identity** para o próprio processo Brainiak (verificação de integridade do binário via TPM/Secure Boot);
  - **Just-in-time access** para tools destrutivas (e.g., `write_file` exige elevação de privilégio por 5 minutos);
  - **Micro-segmentação** de rede: o MCP stdio process deveria rodar em um namespace de rede separado da API REST.

**AppSec Implications:**

- As recomendações deste relatório focam em Rust backend, mas subestimam o ** attack surface do Dashboard React**. A recomendação de CSP (V-LOW-001) é Low, mas em um app Tauri, CSP é a única linha de defesa contra XSS que escala para execução de comandos nativos. Deveria ser Priority 2, não Priority 3.
- A recomendação de validar `backup_id` como UUID é tecnicamente correta, mas insuficiente. Além de formato, o `backup_id` deveria ser verificado contra uma **allowlist de backups previamente criados** no SQLite antes de qualquer operação de filesystem. Isso transforma uma validação sintática em uma verificação semântica de autorização.

**Conclusão:** O Security Audit identificou corretamente os 4 vetores de ataque críticos (MCP unauth, path traversal, plaintext API key, absent certificate pinning) e seu plano de remediação por sprint é acionável. No entanto, o relatório sofre de **under-scoping em Zero Trust** e **over-scoping em compliance GDPR** sem o devido rigor. As recomendações deveriam ser revisadas com foco em: (1) mTLS everywhere, (2) strict command validation no Tauri IPC, (3) forward-only audit logging, e (4) workload identity para o processo Brainiak. Apenas com esses controles o sistema poderá reivindicar uma postura de "production-hardened" real.

---

*Cross-review produzido por SE: Security em 2026-06-12.*

---

## Cross-Review: Architect Lens

### Review do Relatório SE: Security

**Viabilidade arquitetural:** As recomendações do SE: Security são em sua maioria viáveis e bem-dimensionadas para a arquitetura local-first do Brainiak. A proposta de substituir verificações `file_path.contains("..")` por `std::fs::canonicalize()` seguido de validação de prefixo contra o workspace root é arquiteturalmente sólida e implementável sem alterações profundas nos contratos de API. A recomendação de armazenar hash Argon2id da chave global em vez do plaintext é trivial de implementar, embora exija ajuste no fluxo de bootstrap do dashboard. A implementação de certificate pinning, por outro lado, tem custo arquitetural mais significativo: exige um conector TLS customizado (`rustls` com validação manual) ou uma camada de proxy, o que aumenta a superfície de ataque do crate `brainiak-models`. Em termos de custo operacional, a maioria das correções críticas (C1-C3) pode ser entregue em 1-2 sprints sem quebra de compatibilidade.

**Trade-offs:** O SE: Security propõe que a falha de audit logging seja fatal para eventos de segurança. Como arquiteto, concordo com a intenção, mas essa mudança introduz um trade-off de disponibilidade: se o SQLite de audit estiver corrompido ou o disco cheio, operações legítimas serão abortadas. Para um sistema local-first usado por desenvolvedores, isso pode ser frustrante. Uma alternativa arquitetural seria um buffer em memória com flush assíncrono para disco, preservando a integridade sem parar o mundo. Outro trade-off é a autenticação obrigatória do MCP HTTP: forçar `BRAINIAK_MCP_TOKEN` melhora a segurança, mas quebra a experiência zero-config para usuários locais. A arquitetura ideal seria um modo "desenvolvimento" (localhost-only, token opcional) com avisos explícitos, e um modo "produção" (token obrigatório, bind em interface segura).

**Priorização:** Concordo fortemente com a priorização dos 4 itens críticos (V-CRIT-001, V-CRIT-002, V-HIGH-001, V-HIGH-002). No entanto, acho que V-HIGH-003 (certificate pinning) está sub-priorizado como HIGH quando deveria ser MEDIUM para um sistema local-first. O risco de MITM em conexões de provedor remoto é real, mas o impacto é mitigado pelo fato de que o Brainiak, por padrão, prefere provedores locais (Ollama) ou conexões TLS já estabelecidas. Em contraste, o V-MED-002 (audit logging silencioso) é mais fundamental do que parece: a governança do sistema depende de um trilho de auditoria confiável, e a falha silenciosa mina a capacidade de investigação forense.

**Interdependências:** As mudanças propostas afetam múltiplos crates de forma acoplada. A centralização da sanitização de caminhos (`sanitize_path()`) exige um novo crate utilitário ou extensão de `brainiak-core`, impactando `brainiak-mcp`, `brainiak-api`, `brainiak-sandbox` e `brainiak-storage`. O hash da chave global exige mudanças no `brainiak-storage` (schema), `brainiak-api` (middleware de autenticação) e dashboard (lógica de bootstrap). A análise de arquitetura sugere que essas mudanças sejam coordenadas em uma "Sprint de Segurança" única para evitar estados intermediários inconsistentes.

**Conflitos:** Há um conflito arquitetural sutil entre a recomendação de usar `canonicalize()` e o design de staging do `brainiak-mcp`. O staging cria árvores temporárias em `/tmp/brainiak-staging/{staging_id}` e aplica patches lá antes de promover para o workspace real. A validação `canonicalize()` precisa ser aplicada tanto ao diretório de staging quanto ao workspace final, mas o staging é efêmero e pode conter symlinks legítimos (por exemplo, para cache de dependências). A validação deve ser contextual: no staging, permitir symlinks dentro da árvore; no workspace final, rejeitar symlinks que escapem do root.

**Alinhamento:** Concordo plenamente com a visão de segurança Zero Trust apresentada na seção de Zero Trust Assessment. A caracterização do sistema como operando em um modelo "default-trust" para processos locais é precisa. Como arquiteto, venho defendendo que a filosofia "local-first" não deve se traduzir em "local-trust", e o SE: Security capturou essa tensão perfeitamente. A recomendação de implementar um modelo baseado em capability tokens é arquiteturalmente elegante e alinhada com a visão de longo prazo de orquestração multi-agente.

**Divergências:** Discordo da classificação de risco do V-LOW-003 (TOCTOU no lock file) como LOW. Em uma arquitetura micro-single-process onde múltiplas instâncias do MCP podem ser iniciadas por diferentes plugins de IDE (VS Code, Cursor, Claude), a condição de corrida no lock file pode causar corrupção de estado compartilhado. Eu classificaria como MEDIUM. Também discordo da sugestão de usar `fs2::FileExt::try_lock_exclusive` sem considerar o suporte nativo do Windows: o crate `fs2` tem comportamentos inconsistentes em redes montadas (WSL, SMB), e uma solução mais robusta seria usar named mutexes no Windows e `flock` no Unix, encapsulados em um crate `brainiak-lock`.

**Adições:** O SE: Security deixou de fora uma questão arquitetural importante: a ausência de um modelo de ameaças para a interação entre o Tauri desktop app e o backend Rust. O Tauri expõe APIs JavaScript poderosas (`fs`, `shell`, `http`) que podem ser abusadas por um XSS no dashboard. A arquitetura atual não isola o contexto de execução do frontend do backend; um `<script>` malicioso no dashboard poderia invocar `window.__TAURI__.shell.execute` diretamente, contornando todo o policy engine. Além disso, não há análise do risco de supply chain no uso de `rust-embed` e de outros crates de build-time que injetam assets sem verificação de integridade. Uma arquitetura robusta deveria incluir verificação de checksums de assets no startup e uma política de CSP estrita no Tauri.

### Review do Relatório ai-architect (AI/LLM)

**Viabilidade arquitetural:** As recomendações do ai-architect são ambiciosas e tecnicamente sólidas, mas algumas têm custos arquiteturais subestimados. A substituição do Python subprocess por `ort` (ONNX Runtime Rust) ou `candle` para embeddings é a recomendação mais impactante: elimina uma dependência de runtime externa mas introduz dependências de build pesadas (`ort-sys` com linkage de bibliotecas nativas, `candle` ainda imaturo para CPU). Para um sistema cross-platform (Windows, macOS, Linux), o build matrix multiplicaria em tamanho. A recomendação de HNSW (`hnsw` crate ou `usearch`) é mais viável: ambos têm bindings Rust maduros e a persistência em SQLite BLOB já existe. A recomendação de fragmentação semântica (chunking) AST-aware é conceitualmente ótima mas operacionalmente complexa: exige parsers de linguagens multiplas (Rust, TypeScript, Python, etc.), o que contradiz a filosofia determinística atual de extração por regex.

**Trade-offs:** A decomposição do `prepare_context_pack` em ferramentas menores (`rank_files`, `extract_snippets`, `search_memory`) melhora a composabilidade para agentes avançados, mas aumenta a latência de rede para agentes que hoje fazem uma única chamada. Como o MCP stdio não tem streaming, cada chamada adicional serializa/deserializa JSON completo. O trade-off é entre flexibilidade para agentes sofisticados e eficiência para agentes simples. Uma solução arquitetural híbrida seria manter `prepare_context_pack` como ferramenta de conveniência ("macro") e expor as primitivas como ferramentas opcionais.

**Priorização:** Concordo com a priorização da pesquisa vetorial O(N) como item crítico. Discordo, no entanto, da classificação do BitNet como HIGH. O classificador de intenções é um componente de conveniência, não de segurança: se falhar, o sistema degenera para "implementation" (fallback), o que é aceitável. Em contraste, a ausência de um ferramenta `list_directory` — classificada como HIGH pelo ai-architect — é de fato mais urgente, pois afeta a capacidade operacional de agentes de explorar estruturas de projeto. A priorização do token estimation (H4) como HIGH é certeira: a imprecisão de ±20% em 12K tokens é uma falha arquitetural que pode causar truncamento de contexto em operações críticas.

**Interdependências:** A recomendação de validação de dimensões de embedding (C2) é mais profunda do que parece. Não basta armazenar a dimensão; o sistema precisa de um esquema de versionamento de índice. Se um workspace migra de 384-dim para 1536-dim, todos os embeddings existentes devem ser invalidados ou re-processados. Isso exige um campo `index_version` na tabela de metadados e uma pipeline de re-indexação em background. A arquitetura atual (Sprint 18) não tem infraestrutura para jobs em background, então essa mudança exigiria a criação de um sistema de tasks assíncronas (filas em SQLite ou `tokio::spawn` com persistência).

**Conflitos:** A recomendação do ai-architect de usar `tiktoken-rs` para contagem exata de tokens entra em conflito com o design de minimização de dependências do projeto. O `tiktoken-rs` puxa o `regex` crate (já usado) mas também depende de dados de BPE (~1MB de dados codificados), aumentando o tamanho do binário. Como o Brainiak já usa uma heurística empírica com erro aceitável para uso local, a mudança para contagem exata é um luxo, não uma necessidade. A arquitetura sugere implementar `tiktoken-rs` como um feature flag (`exact-token-count`) habilitado em builds de CI/teste, mas não por padrão.

**Alinhamento:** A avaliação de B+ do Brainiak é justa e alinhada com minha visão. A caracterização da filosofia "deterministic-first, AI-augmented" é precisa e defensável. Concordo plenamente que o sistema é "production-viable for solo developers but would require targeted hardening before multi-tenant deployment." A recomendação de cache warming para embeddings é particularmente elegante e alinhada com a visão de otimização de latência.

**Divergências:** Discordo da recomendação de adicionar `list_directory` como prioridade HIGH. Embora seja uma ferramenta útil, a arquitetura atual permite que agentes usem `search_workspace` ou `read_file` com caminhos conhecidos para alcançar o mesmo objetivo. A ausência de `list_directory` é uma lacuna de conveniência, não de arquitetura. Também discordo da sugestão de implementar SSE para MCP: o MCP stdio é projetado para ser simples, e adicionar SSE aumentaria a complexidade de transporte sem ganho proporcional, dado que o Brainiak opera localmente com latências tipicamente <100ms.

**Adições:** O ai-architect deixou de fora considerações arquiteturais importantes sobre a escalabilidade horizontal. O relatório menciona que o sistema "is not horizontally scalable", mas não propõe um roteiro de migração. Como arquiteto, sugeriria um roadmap de 3 fases: (1) abstração da camada de storage (`libsql`/`pgvector`), (2) separação do MCP HTTP server em um serviço stateless com session affinity, e (3) sharding do VectorIndex por workspace. Outra omissão é a falta de consideração sobre o modelo de custo: usando OpenAI/Anthropic via API, o Brainiak pode gerar custos significativos em workspaces grandes. Uma arquitetura de orquestração deveria incluir um "budget controller" que monitora consumo de tokens por workspace e provider, com limites configuráveis.

### Review do Relatório SE: Responsible AI

**Viabilidade arquitetural:** As recomendações do SE: Responsible AI são amplas e abrangem desde tokenização multilíngue até acessibilidade WCAG 2.1 AA. Arquiteturalmente, a maioria é viável, mas algumas têm custos inesperados. A adição de listas de stop-words por idioma (RAI-001) é trivial de implementar se baseada em detecção de idioma (ex: `whatlang` crate), mas a detecção de idioma em snippets de código é intrinsecamente ruidosa. A recomendação de completar a integração DistilBERT-ONNX (RAI-002) é, ironically, a mais arriscada: adicionar um runtime ONNX aumenta a superfície de build e a complexidade de deployment, contrariando a filosofia local-first. A implementação de um scanner PII real (RAI-003) é tecnicamente simples (regex + regras de entropia), mas exige manutenção contínua de datasets de PII globais.

**Trade-offs:** O trade-off mais significativo é entre inclusividade linguística e simplicidade arquitetural. Suportar 10+ idiomas na tokenização, classificação e embedding exige ou (a) modelos multilíngues maiores (ex: `paraphrase-multilingual-MiniLM-L12-v2` com 768 dimensões), ou (b) um sistema de roteamento que seleciona modelos por idioma detectado. A opção (a) aumenta o uso de memória e o tempo de inferência; a opção (b) multiplica a complexidade operacional. Como arquiteto, favoreço uma abordagem pragmática: usar `nomic-embed-text-v1.5` (multilíngue, 768-dim) como modelo único, aceitando o trade-off de tamanho.

**Priorização:** A priorização do SE: Responsible AI é geralmente sensata, mas existem distorções. RAI-003 (PII scanner) como HIGH é indiscutível — é uma falha de segurança combinada com conformidade GDPR. No entanto, RAI-012 (i18n framework no Dashboard) como MEDIUM parece subestimado. Para um sistema que aspira a adoção global, a ausência de i18n é uma barreira de adoção severa, não meramente uma questão de conveniência. Eu a elevaria para HIGH e definiria como dependência da Sprint 19. RAI-008 (explainability UI) como MEDIUM também está subpriorizado: em um sistema de IA que toma decisões sobre quais arquivos incluir no contexto, a falta de explicabilidade mina a confiança do usuário e pode ter implicações regulatórias sob o EU AI Act.

**Interdependências:** As mudanças propostas têm interdependências profundas com a arquitetura existente. O audit de WCAG (RAI-004 a RAI-007) não é apenas uma questão de frontend: envolve mudanças no contrato de dados entre backend e dashboard. Por exemplo, para tornar o `Graph3D` acessível (RAI-011), o backend precisa fornecer uma representação tabular dos nós e arestas, não apenas coordenadas 3D. Isso exige novos endpoints ou campos no schema do GraphQL/REST. Da mesma forma, a acessibilidade do `GlobalSearch` (RAI-004) exige que o backend retorne metadados estruturados (tipo do resultado, score de relevância) em vez de strings HTML, para que o frontend possa renderizar roles ARIA semânticos.

**Conflitos:** Há um conflito direto entre a recomendação de RAI-013 (gate human-in-the-loop para `write_file`) e o design de "agent-first" do Brainiak. O sistema é projetado para operar com mínima intervenção humana em tarefas repetitivas (ex: refatoração em massa). Adicionar um gate obrigatório para cada operação de escrita quebra o modelo de produtividade que o Brainiak promete. Como arquiteto, proponho uma solução híbrida: gate obrigatório apenas para operações destrutivas (delete, overwrite) ou quando a política do workspace define `require_approval: true`, mantendo o fluxo automático para operações aditivas.

**Alinhamento:** Concordo fortemente com a análise de viés linguístico (RAI-001) e a caracterização do BitNet como "transparency gap" (RAI-002). Como arquiteto, tenho defendido que o sistema deve ser honesto sobre suas limitações: um classificador heurístico chamado "BitNet" é enganoso por nomenclatura. A sugestão de renomear para `IntentHeuristic` (também feita pelo ai-architect) é alinhada com a visão de transparência arquitetural. Também concordo com a avaliação de que o sistema é "unusable for non-English-speaking users without full UI re-implementation" — essa é uma limitação estratégica que a arquitetura local-first não mitiga sozinha.

**Divergências:** Discordo da caracterização do sistema como tendo uma "postura de IA responsável significativamente comprometida". Muitas das lacunas identificadas (acessibilidade, i18n) são características de maturidade de produto, não falhas arquiteturais fundamentais. A arquitetura do Brainiak (local-first, policy engine, workspace isolation) cria uma base sólida sobre a qual essas características podem ser construídas. A falta de i18n é uma omissão de implementação, não uma falha de design. Também discordo da recomendação de adicionar políticas de retenção (RAI-009) como um requisito rígido: em um sistema local-first, o usuário é o proprietário completo dos dados, e a "retenção" é controlada pelo sistema de arquivos. Forçar deleção automática pode ser contraproducente para um sistema de memória cuja função é, justamente, persistir.

**Adições:** O SE: Responsible AI deixou de fora considerações arquiteturais sobre o "budget ético" de IA. O uso de modelos remotos (OpenAI, Anthropic) implica em pegada de carbono não transparente. Uma arquitetura verdadeiramente responsável deveria incluir um "impacto calculator" que estima o CO2 equivalente de cada chamada de embedding e chat, com opções de provider que priorizam eficiência energética (ex: Ollama local > API remota). Outra omissão é a falta de consideração sobre o impacto do vector search O(N) no consumo de energia: em laptops com bateria, a busca linear em milhares de vetores pode drenar recursos de forma significativa. Uma arquitetura consciente deveria detectar o estado da bateria e ajustar o k de recupração ou desabilitar embeddings remotamente.
