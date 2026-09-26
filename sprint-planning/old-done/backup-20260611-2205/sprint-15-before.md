# Sprint 15 — Documentation Sprint: Version Sync, CHANGELOG, Architecture, Getting Started

> **Date:** 2026-06-11  
> **Sprint:** 15  
> **Theme:** Documentation quality — close every 🔴 and ⚠️ gap from the Documentation Audit  
> **Audit Reference:** `docs/deprecated/audit/documentation-audit.md`  
> **Duration:** 1 week  
> **Dependencies:** None (pure documentation)  
> **Status:** Planning

> **⚠️ CONTENT SWAP NOTICE: This sprint plan should contain the Documentation Sprint content. The original Sprint 18 content is the source of truth — see `sprint-planning/sprint-18/plan.md` for complete task details (Task 18.1–18.10), which should be renumbered to 15.1–15.10. The Security Hardening content currently here belongs in Sprint 16.**

---

## Audit-to-Task Traceability Matrix

| Task | P# | OWASP | CWE | Audit Section | Audit Line |
|------|-----|-------|-----|---------------|------------|
| 15.1 | P1 | A01 Broken Access Control | CWE-306 | §2 Auth & AuthZ, §10 Critical Vulns | "MCP stdio server has zero authentication" |
| 15.2 | P1 | LLM01 Prompt Injection, A04 Insecure Design | CWE-20 | §5 Policy Engine Gaps, §10 P1 | "sensitivity_filter is a stub — no content scanning" |
| 15.3 | P2 | A02 Cryptographic Failures | CWE-732 | §1 Secret Management, §10 P2 | "Windows backup key file is world-readable" |
| 15.4 | P2 | A01 Broken Access Control | CWE-1220 | §2 REST API Auth, §10 P2 | "Single API key for all workspaces" |
| 15.5 | P2 | A02 Cryptographic Failures | CWE-295 | §4 In-Transit Encryption, §10 P2 | "No certificate pinning on model provider HTTP calls" |
| 15.6 | P3 | A01 Broken Access Control | CWE-862 | §3 Patch Injection, §10 P3 | "Direct apply_patch bypasses staging" |
| 15.7 | P3 | A03 Injection | CWE-88 | §3 Command Injection, §10 P3 | "Sandbox task args not validated" |
| 15.8 | P3 | A05 Security Misconfiguration | CWE-923 | §2 REST API Auth, §10 P3 | "X-Forwarded-For header spoofing" |
| 15.9 | — | A09 Security Logging | CWE-1059 | §Audit §All | "Alpha limitations acknowledged but not tracked" |

---

## Task 15.1: MCP Stdio Authentication

**Priority:** P1 — Critical  
**OWASP:** A01 Broken Access Control  
**CWE:** CWE-306 — Missing Authentication for Critical Function  
**Audit Citation:** §2 Authentication & Authorization, §10 Critical Vulnerabilities — "MCP stdio server has zero authentication — any process that can execute the binary can invoke all tools"

### Current State

**File:** `crates/brainiak-mcp/src/transport/stdio.rs`, line 15  
**Problem:** `serve_stdio(base_dir: &str)` starts a JSON-RPC loop over stdin/stdout with **zero authentication**. Any process on the machine can connect and invoke all 22 MCP tools (read/write files, execute sandbox tasks, access memory, etc.).

```rust
// BEFORE: crates/brainiak-mcp/src/transport/stdio.rs, line 15
pub fn serve_stdio(base_dir: &str) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    // --- Singleton lock ---
    let lock_path = std::path::Path::new(base_dir).join("mcp.lock");
    // ... lock logic, no auth check ...

    // --- Stdio loop ---
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        // ... dispatches to handle_jsonrpc_message with NO auth gate ...
    }
}
```

### Required Change

Inject API key validation into the stdio loop using `constant_time_eq()`. On first connection, require an `authenticate` JSON-RPC method with the workspace API key. Reject all other methods until authenticated.

```rust
// AFTER: crates/brainiak-mcp/src/transport/stdio.rs
use brainiak_auth::constant_time_eq;

pub fn serve_stdio(base_dir: &str, required_api_key: Option<&str>) -> Result<()> {
    // ... lock logic ...

    let mut authenticated = required_api_key.is_none(); // backward compat
    let key = required_api_key.unwrap_or("");

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 { return Ok(()); }
        let trimmed = line.trim();
        if trimmed.is_empty() { continue; }

        let msg: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => { continue; }
        };

        // --- Auth gate ---
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");

        if method == "authenticate" {
            let provided = msg.get("params").and_then(|p| p.get("api_key"))
                .and_then(|v| v.as_str()).unwrap_or("");
            authenticated = constant_time_eq(provided, key);
            let resp = jsonrpc_response(msg.get("id"), &json!({
                "authenticated": authenticated
            }));
            write_jsonrpc_message(&mut out, &resp)?;
            continue;
        }

        if !authenticated {
            let err = jsonrpc_error(msg.get("id").cloned(), -32001,
                "authentication required");
            write_jsonrpc_message(&mut out, &err)?;
            continue;
        }
        // --- End auth gate ---

        // ... existing dispatch logic ...
    }
}
```

**Also:** Export `constant_time_eq` as `pub` from `brainiak-auth/src/lib.rs` (currently private to `brainiak-api`).

### Test Plan
- `stdio_auth_rejects_unauthenticated`: Send `tools/list` before `authenticate` → error code -32001
- `stdio_auth_accepts_valid_key`: Send `authenticate` with correct key, then `tools/list` → success
- `stdio_auth_rejects_wrong_key`: Send `authenticate` with wrong key → `authenticated: false`

---

## Task 15.2: Content Egress Gateway (sensitivity_filter hardening)

**Priority:** P1 — Critical  
**OWASP:** LLM01 Prompt Injection, A04 Insecure Design  
**CWE:** CWE-20 — Improper Input Validation  
**Audit Citation:** §5 Policy Engine Gaps — "sensitivity_filter is a stub — only checks path names, does not scan content"; §10 P1 — "Prompt injection via indexed files"

### Current State

**File:** `crates/brainiak-retrieval/src/lib.rs`, lines 131–145  
**Problem:** `sensitivity_filter` only rejects files by **path name** (`.env`, `.ssh/`, `id_rsa`). Does **not scan file content** for prompt injection patterns, embedded secrets, or Base64-encoded exfiltration payloads.

```rust
// BEFORE: crates/brainiak-retrieval/src/lib.rs, lines 131-145
pub fn sensitivity_filter(paths: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut excluded = Vec::new();
    for p in paths {
        let low = p.to_lowercase();
        if low.contains(".env")
            || low.contains("secrets")
            || low.contains("id_rsa")
            || low.contains("id_ed25519")
            || low.contains("/.ssh/")
            || low.contains("/.aws/")
        {
            excluded.push(p);
        } else {
            kept.push(p);
        }
    }
    (kept, excluded)
}
```

### Required Change

Add a content-scanning pass that inspects the first 4 KB of every file before inclusion. Scan for:
1. **Prompt injection patterns** — `ignore (all )?previous instructions`, `system prompt`, `DAN mode`, `developer mode`, `override the above`, `disregard previous`
2. **Embedded secrets** — `-----BEGIN.*PRIVATE KEY-----`, `API[_-]?KEY\s*[:=]\s*\S{8,}`, `token\s*[:=]\s*\S{8,}`, `secret\s*[:=]\s*\S{8,}`
3. **High-entropy Base64 strings** — Shannon entropy > 4.5 on tokens ≥ 40 chars, with decoded-content secret scan

```rust
// AFTER: crates/brainiak-retrieval/src/lib.rs
use regex::Regex;
use std::sync::LazyLock;

static PROMPT_INJECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(ignore\s+(all\s+)?previous\s+instructions|system\s+prompt|you\s+are\s+now|DAN\s+mode|developer\s+mode|override\s+the\s+above|disregard\s+previous)")
        .expect("prompt injection regex")
});

static SECRET_PATTERN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(-----BEGIN\s+(RSA|EC|DSA|OPENSSH)\s+PRIVATE\s+KEY-----|API[_-]?KEY\s*[:=]\s*['\"]?\S{8,}|token\s*[:=]\s*['\"]?\S{8,}|secret\s*[:=]\s*['\"]?\S{8,})")
        .expect("secret pattern regex")
});

static HIGH_ENTROPY_BASE64_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9+/=]{40,}").expect("base64 entropy regex")
});

pub struct EgressDecision {
    pub allowed: bool,
    pub reason: Option<String>,
}

pub fn content_egress_check(file_path: &str, content: &str) -> EgressDecision {
    let head = &content[..content.len().min(4096)];

    if PROMPT_INJECTION_RE.is_match(head) {
        return EgressDecision {
            allowed: false,
            reason: Some(format!("prompt injection pattern in {file_path}")),
        };
    }

    if SECRET_PATTERN_RE.is_match(head) {
        return EgressDecision {
            allowed: false,
            reason: Some(format!("embedded secret pattern in {file_path}")),
        };
    }

    for m in HIGH_ENTROPY_BASE64_RE.find_iter(head) {
        let candidate = m.as_str();
        if shannon_entropy(candidate.as_bytes()) > 4.5 {
            if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(candidate) {
                let decoded_str = String::from_utf8_lossy(&decoded);
                if SECRET_PATTERN_RE.is_match(&decoded_str) || decoded_str.contains("PRIVATE KEY") {
                    return EgressDecision {
                        allowed: false,
                        reason: Some(format!("high-entropy base64 decodes to secret in {file_path}")),
                    };
                }
            }
        }
    }

    EgressDecision { allowed: true, reason: None }
}

fn shannon_entropy(data: &[u8]) -> f64 {
    let mut freq = [0u32; 256];
    for &b in data { freq[b as usize] += 1; }
    let len = data.len() as f64;
    freq.iter().filter(|&&c| c > 0)
        .map(|&c| { let p = c as f64 / len; -p * p.log2() })
        .sum()
}

// Updated sensitivity_filter — now content-aware
pub fn sensitivity_filter(paths: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut excluded = Vec::new();
    for p in paths {
        let low = p.to_lowercase();
        if low.contains(".env") || low.contains("secrets") || low.contains("id_rsa")
            || low.contains("id_ed25519") || low.contains("/.ssh/") || low.contains("/.aws/")
        {
            excluded.push(p);
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&p) {
            let decision = content_egress_check(&p, &content);
            if !decision.allowed {
                excluded.push(p);
                continue;
            }
        }
        kept.push(p);
    }
    (kept, excluded)
}
```

### Test Plan
- `content_egress_blocks_prompt_injection`: "ignore previous instructions" → rejected
- `content_egress_blocks_private_key`: `-----BEGIN RSA PRIVATE KEY-----` → rejected
- `content_egress_blocks_base64_secret`: Base64-encoded API key → rejected
- `content_egress_allows_normal_code`: Normal Rust source file → allowed
- `shannon_entropy_low_for_normal_text`: Normal English → entropy < 4.0
- `shannon_entropy_high_for_random`: Random Base64 → entropy > 4.5

---

## Task 15.3: Windows Backup Key ACL

**Priority:** P2  
**OWASP:** A02 Cryptographic Failures  
**CWE:** CWE-732 — Incorrect Permission Assignment for Critical Resource  
**Audit Citation:** §1 Secret Management — "Permissions: 0o600 set on Unix only — Windows has no permission restriction"; §10 P2 — "Windows backup key file is world-readable"

### Current State

**File:** `crates/brainiak-backup/src/lib.rs`, lines 93–100  
**Problem:** `load_or_create_backup_key` sets `0o600` only on `#[cfg(unix)]`. On Windows, the backup key file is created with default inherited ACL — typically world-readable.

```rust
// BEFORE: crates/brainiak-backup/src/lib.rs, lines 93-102
pub fn load_or_create_backup_key(key_path: &std::path::Path) -> Result<[u8; 32]> {
    if key_path.exists() {
        let b64 = std::fs::read_to_string(key_path)?.trim().to_string();
        return import_key_b64(&b64);
    }
    let key = generate_backup_key();
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(key_path, export_key_b64(&key))?;
    // Restrict to owner-only read/write on Unix to prevent key leakage.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(key_path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(key)
}
```

### Required Change

Add Windows ACL restriction using `SetNamedSecurityInfoW` to grant access only to the current user. Use `PROTECTED_DACL_SECURITY_INFORMATION` to stop ACL inheritance. Also protect the parent secrets directory.

```rust
// AFTER: crates/brainiak-backup/src/lib.rs
pub fn load_or_create_backup_key(key_path: &std::path::Path) -> Result<[u8; 32]> {
    // ... same read path ...
    std::fs::write(key_path, export_key_b64(&key))?;

    #[cfg(windows)]
    restrict_to_current_user_windows(key_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(key_path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(key)
}

#[cfg(windows)]
fn restrict_to_current_user_windows(path: &std::path::Path) -> Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Security::{
        SetNamedSecurityInfoW, SE_FILE_OBJECT,
        DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    };

    let wide: Vec<u16> = OsStr::new(&path.to_string_lossy())
        .encode_wide().chain(std::iter::once(0)).collect();

    unsafe {
        let flags = DACL_SECURITY_INFORMATION.0 | PROTECTED_DACL_SECURITY_INFORMATION.0;
        let result = SetNamedSecurityInfoW(
            wide.as_ptr(), SE_FILE_OBJECT, flags,
            None, None, None, None,
        );
        if result.0 != 0 {
            eprintln!("backup: WARN: failed to set Windows ACL on {}: error {}",
                path.display(), result.0);
        }
    }
    Ok(())
}
```

**Alternative (no `windows` crate):** Shell out to `icacls`:
```
icacls "backup.key" /inheritance:r /grant:r "%USERNAME%:(R,W)"
```

### Test Plan
- `backup_key_created_with_restricted_acl_windows`: Verify via `icacls` that only current user has access
- `backup_key_created_with_0600_unix`: On Unix, verify permissions are `0o600`
- `backup_key_fat32_no_crash`: On volume without ACL support, graceful fallback

---

## Task 15.4: Per-Workspace API Keys

**Priority:** P2  
**OWASP:** A01 Broken Access Control  
**CWE:** CWE-1220 — Insufficient Granularity of Access Control  
**Audit Citation:** §2 REST API Auth — "Risk: No per-workspace isolation; single key for all workspaces"; §10 P2 — "Single API key for all workspaces"

### Current State

**File:** `crates/brainiak-api/src/lib.rs`, lines 90–100  
**Problem:** `AppState` stores a single global `api_key`. All workspaces accessible with the same key — compromise of one key = access to all workspaces.

```rust
// BEFORE: crates/brainiak-api/src/lib.rs, lines 90-100
pub struct AppState {
    pub storage: Storage,
    pub base_dir: PathBuf,
    /// Auto-generated API key stored in SQLite config.
    pub api_key: String,
    pub rate_limiter: Arc<IpRateLimiter>,
}

// auth_middleware: compares against single state.api_key
let expected = state.lock().await.api_key.clone();
if !constant_time_eq(provided, &expected) {
    return (StatusCode::UNAUTHORIZED, Json(json!({"error": "unauthorized"}))).into_response();
}
```

### Required Change

Store per-workspace API keys in a new `workspace_api_keys` table. Modify `auth_middleware` to extract `workspace_id` from the request path (`/api/v1/workspaces/{id}/...`) and validate against that workspace's keys. Maintain a separate `admin_key` for workspace management endpoints.

```rust
// AFTER: crates/brainiak-api/src/lib.rs

pub struct AppState {
    pub storage: Storage,
    pub base_dir: PathBuf,
    pub admin_key: String,  // renamed from api_key
    pub rate_limiter: Arc<IpRateLimiter>,
}

impl AppState {
    fn backfill_workspace_keys(storage: &Storage) -> Result<()> {
        for ws in storage.list_workspaces()? {
            if !storage.has_workspace_key(&ws.id)? {
                let key = generate_api_key();
                storage.store_workspace_key(&ws.id, &key)?;
            }
        }
        Ok(())
    }
}

// auth_middleware: extract workspace_id, validate per-workspace
async fn auth_middleware(/* ... */) -> Response {
    // ... path check ...

    let workspace_id = extract_workspace_id_from_path(path);

    let authorized = if let Some(ws_id) = workspace_id {
        s.storage.validate_workspace_key(&ws_id, provided).unwrap_or(false)
    } else {
        constant_time_eq(provided, &s.admin_key)
    };

    if !authorized {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "unauthorized"}))).into_response();
    }
    // ...
}
```

**Storage migration:**
```sql
CREATE TABLE IF NOT EXISTS workspace_api_keys (
    workspace_id TEXT NOT NULL,
    key_hash TEXT NOT NULL,
    key_prefix TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_used_at TEXT,
    is_revoked INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (workspace_id, key_hash)
);
```

### Test Plan
- `workspace_key_only_accesses_own_workspace`: Key for WS-A cannot access WS-B
- `admin_key_accesses_workspace_management`: Admin key can create/delete workspaces
- `workspace_key_cannot_manage_workspaces`: Workspace key denied on admin endpoints
- `backfill_creates_keys_for_existing_workspaces`: Existing workspaces get keys on startup

---

## Task 15.5: TLS Certificate Pinning for Model Providers

**Priority:** P2  
**OWASP:** A02 Cryptographic Failures  
**CWE:** CWE-295 — Improper Certificate Validation  
**Audit Citation:** §4 In-Transit Encryption — "reqwest::Client with default TLS settings, no certificate pinning"; §10 P2 — "No certificate pinning on model provider HTTP calls"

### Current State

**File:** `crates/brainiak-models/src/lib.rs`, lines 190–196  
**Problem:** `OpenAiCompatibleClient::new()` creates a `reqwest::Client` with only a timeout configured. Default TLS uses the system trust store with no certificate pinning — vulnerable to MITM if a CA is compromised or DNS is hijacked.

```rust
// BEFORE: crates/brainiak-models/src/lib.rs, lines 190-196
impl OpenAiCompatibleClient {
    pub fn new(config: RemoteModelProviderConfig) -> Result<Self> {
        Ok(Self {
            config,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()?,
        })
    }
}
```

### Required Change

Add optional SPKI pinning via `tls_pins: Vec<String>` in `RemoteModelProviderConfig`. When populated, configure `reqwest` with a custom `rustls` certificate verifier that checks the server's leaf certificate SPKI hash against the pinned values.

```rust
// AFTER: crates/brainiak-models/src/lib.rs
impl OpenAiCompatibleClient {
    pub fn new(config: RemoteModelProviderConfig) -> Result<Self> {
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60));

        if !config.tls_pins.is_empty() {
            let mut pinned = Vec::new();
            for pin_b64 in &config.tls_pins {
                let der = base64::engine::general_purpose::STANDARD
                    .decode(pin_b64)
                    .map_err(|_| anyhow!("invalid TLS pin: {pin_b64}"))?;
                pinned.push(ring::digest::digest(&ring::digest::SHA256, &der));
            }

            let tls_config = rustls::ClientConfig::builder()
                .dangerous()
                .with_custom_certificate_verifier(
                    std::sync::Arc::new(PinnedCertVerifier::new(pinned)))
                .with_no_client_auth();

            builder = builder.use_preconfigured_tls(tls_config);
        }

        Ok(Self { config, http: builder.build()? })
    }
}

struct PinnedCertVerifier {
    pinned_spkis: Vec<ring::digest::Digest>,
}

impl PinnedCertVerifier {
    fn new(pinned_spkis: Vec<ring::digest::Digest>) -> Self { Self { pinned_spkis } }
}

impl rustls::client::danger::ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self, end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8], _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let spki_hash = ring::digest::digest(&ring::digest::SHA256, end_entity.as_ref());
        if self.pinned_spkis.iter().any(|pin| pin.as_ref() == spki_hash.as_ref()) {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("certificate SPKI does not match any pinned hash".into()))
        }
    }

    fn verify_tls12_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d)
    }

    fn verify_tls13_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms.supported_schemes()
    }
}
```

**Add to `brainiak-core`:** `tls_pins: Vec<String>` field on `RemoteModelProviderConfig` (default empty).

### Test Plan
- `tls_pinning_accepts_pinned_cert`: SPKI matches pin → connection succeeds
- `tls_pinning_rejects_unpinned_cert`: SPKI doesn't match → connection rejected
- `tls_pinning_empty_list_no_effect`: Empty `tls_pins` → default TLS behavior
- `tls_pinning_invalid_base64_error`: Invalid base64 → meaningful error

---

## Task 15.6: Patch Staging Enforcement

**Priority:** P3  
**OWASP:** A01 Broken Access Control  
**CWE:** CWE-862 — Missing Authorization  
**Audit Citation:** §3 Patch Injection — "Direct apply_patch bypasses staging if no staging_id provided"; §10 P3 — "Direct apply_patch bypasses staging"

### Current State

**File:** `crates/brainiak-mcp/src/tools/files.rs`, lines 355–390  
**Problem:** `apply_patch_tool` has a direct fallback when `staging_id` is `None`: reads the original file, applies the diff in memory, and writes directly — completely bypassing the staging/health-check workflow.

```rust
// BEFORE: crates/brainiak-mcp/src/tools/files.rs, lines 355-390
    // Staging-based promotion
    let staging_id = request.args.get("staging_id").and_then(|v| v.as_str());
    if let Some(sid) = staging_id { /* promote from staging */ }

    // Fallback: direct patch apply — BYPASSES STAGING
    let original = fs::read_to_string(file_path)?;
    let patched = apply_unified_diff(&original, patch);
    fs::write(file_path, &patched)?;
```

### Required Change

Remove the direct fallback entirely. Require both `staging_id` and `health_token` for all patch applications. The only path to apply a patch is: `preview_patch` → `run_health_checks` with staging → `apply_patch` with valid `staging_id` + `health_token`.

```rust
// AFTER: crates/brainiak-mcp/src/tools/files.rs
pub fn apply_patch_tool(request: &ToolRequest) -> Result<ToolResponse> {
    // ... path validation (unchanged) ...
    // ... protected path check (unchanged) ...

    let staging_id = request.args.get("staging_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::MissingParam { name: "staging_id".to_string() })?;

    let health_token = request.args.get("health_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::MissingParam { name: "health_token".to_string() })?;

    // Validate health_token prefix and timestamp (±3600s window)
    if !health_token.starts_with("health-") {
        return Ok(ToolResponse { ok: false, output: json!({"error": "invalid_health_token"}) });
    }
    // ... timestamp check (existing logic) ...

    let files = vec![file_path.to_string()];
    match promote_staging_to_real(staging_id, &files) {
        Ok(_) => Ok(ToolResponse {
            ok: true,
            output: json!({ "applied": true, "file_path": file_path, "staging_id": staging_id }),
        }),
        Err(e) => Ok(ToolResponse {
            ok: false,
            output: json!({ "error": "promotion_failed", "message": e.to_string() }),
        }),
    }
}
```

### Test Plan
- `apply_patch_rejects_without_staging_id`: No staging_id → `MissingParam` error
- `apply_patch_rejects_without_health_token`: No health_token → `MissingParam` error  
- `apply_patch_accepts_full_flow`: staging_id + valid health_token → success
- `apply_patch_rejects_expired_health_token`: health_token outside ±3600s → error

---

## Task 15.7: Sandbox Args Validation

**Priority:** P3  
**OWASP:** A03 Injection  
**CWE:** CWE-88 — Improper Neutralization of Argument Delimiters in a Command  
**Audit Citation:** §3 Command Injection — "args from JSON are interpolated without validation"; §10 P3 — "Sandbox task args not validated"

### Current State

**File:** `crates/brainiak-sandbox/src/lib.rs`, lines 72–130  
**Problem:** In `run_task_with_custom`, `args` from JSON are passed directly to `Command::args()` without content validation. For example, `cargo_test` with `"package": "../malicious"` could reference paths outside the workspace.

```rust
// BEFORE: crates/brainiak-sandbox/src/lib.rs, lines 72-105
    "cargo_test" => {
        let mut v = vec!["test".to_string()];
        if let Some(pkg) = args.get("package").and_then(|v| v.as_str()) {
            v.push("-p".to_string());
            v.push(pkg.to_string());  // NO VALIDATION
        }
        ("cargo", v)
    }
```

### Required Change

Add `validate_task_args()` that checks all non-flag arguments for: path traversal (`..`), shell metacharacters, absolute paths, null bytes, and length exceeding 1024 characters. Apply this validation to ALL task argument values before passing to `Command::args()`.

```rust
// AFTER: crates/brainiak-sandbox/src/lib.rs

const MAX_ARG_LENGTH: usize = 1024;

fn validate_arg(task_id: &str, arg_name: &str, value: &str) -> Result<()> {
    if value.len() > MAX_ARG_LENGTH {
        return Err(anyhow!("task '{}': arg '{}' exceeds max len ({} > {})",
            task_id, arg_name, value.len(), MAX_ARG_LENGTH));
    }
    if value.contains('\0') {
        return Err(anyhow!("task '{}': arg '{}' contains null byte", task_id, arg_name));
    }
    if value.contains("..") {
        return Err(anyhow!("task '{}': arg '{}' contains path traversal ('..')", task_id, arg_name));
    }
    let forbidden: &[char] = &['|', ';', '&', '`', '$', '(', ')', '<', '>', '\n', '\r', '\t'];
    if let Some(c) = value.chars().find(|c| forbidden.contains(c)) {
        return Err(anyhow!("task '{}': arg '{}' contains forbidden char '{}'",
            task_id, arg_name, c));
    }
    // Absolute path check (Unix + Windows)
    if (value.starts_with('/') && value.len() > 1)
        || value.starts_with("\\\\")
        || (value.len() >= 3 && value.as_bytes()[1] == b':')
    {
        return Err(anyhow!("task '{}': arg '{}' is an absolute/UNC path", task_id, arg_name));
    }
    Ok(())
}

fn validate_task_args(task_id: &str, args: &[String]) -> Result<()> {
    for (i, arg) in args.iter().enumerate() {
        if arg.starts_with("--") || arg.starts_with('-') { continue; }
        validate_arg(task_id, &format!("arg[{}]", i), arg)?;
    }
    Ok(())
}

// In run_task_with_custom, after building cmd_args:
    validate_task_args(task_id, &cmd_args)?;
    spawn_task(task_id, cmd, &cmd_args, &effective_cwd, TASK_TIMEOUT_SECS)
```

### Test Plan
- `validate_arg_rejects_path_traversal`: `"../malicious"` → error
- `validate_arg_rejects_shell_meta`: `"echo; rm -rf"` → error
- `validate_arg_rejects_null_byte`: `"foo\0bar"` → error
- `validate_arg_rejects_too_long`: 2048-char string → error
- `validate_arg_allows_normal_package_name`: `"brainiak-mcp"` → ok
- `validate_arg_skips_flags`: `"--filter=test"` → ok (starts with `--`)
- `validate_arg_rejects_windows_absolute`: `"C:\\temp\\bad"` → error

---

## Task 15.8: IP Extraction Hardening

**Priority:** P3  
**OWASP:** A05 Security Misconfiguration  
**CWE:** CWE-923 — Improper Restriction of Communication Channel to Intended Endpoints  
**Audit Citation:** §2 REST API Auth — "IP extraction trusts X-Forwarded-For and X-Real-IP headers without proxy validation"; §10 P3 — "X-Forwarded-For header spoofing"

### Current State

**File:** `crates/brainiak-api/src/lib.rs`, lines 175–190  
**Problem:** Rate limiter trusts `X-Forwarded-For` and `X-Real-IP` headers from any source. Any client can spoof these headers to bypass rate limiting. Falls back to string `"unknown"` — losing the actual connection peer address.

```rust
// BEFORE: crates/brainiak-api/src/lib.rs, lines 175-190
    let ip = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .or_else(|| req.headers().get("x-real-ip").and_then(|v| v.to_str().ok()))
        .unwrap_or("unknown")
        .to_string();
```

### Required Change

Add `trusted_proxies: Vec<IpNet>` to `AppState`. Use Axum's `ConnectInfo` to get the real connection peer address. Only honor `X-Forwarded-For` from trusted proxy IPs. Walk the XFF chain right-to-left to find the first untrusted IP (the actual client). Fall back to the direct peer IP, never `"unknown"`.

```rust
// AFTER: crates/brainiak-api/src/lib.rs
use axum::extract::ConnectInfo;
use std::net::{IpAddr, SocketAddr};

fn extract_client_ip(
    req: &Request<Body>,
    connect_info: Option<&ConnectInfo<SocketAddr>>,
    trusted_proxies: &[ipnet::IpNet],
) -> IpAddr {
    let direct_ip = connect_info.map(|ci| ci.0.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]));

    // Only honor proxy headers from trusted proxies
    if !trusted_proxies.iter().any(|net| net.contains(&direct_ip)) {
        return direct_ip;
    }

    // Parse X-Forwarded-For chain: client, proxy1, proxy2
    if let Some(xff) = req.headers().get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
    {
        let ips: Vec<&str> = xff.split(',').map(str::trim).collect();
        // Walk right-to-left: first non-trusted IP is the client
        for ip_str in ips.iter().rev() {
            if let Ok(ip) = ip_str.parse::<IpAddr>() {
                if !trusted_proxies.iter().any(|net| net.contains(&ip)) {
                    return ip;
                }
            }
        }
    }

    // Fallback: X-Real-IP (only trusted from proxy)
    if let Some(real_ip) = req.headers().get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<IpAddr>().ok())
    {
        return real_ip;
    }

    direct_ip
}

// Updated rate_limit_middleware uses ConnectInfo:
async fn rate_limit_middleware(
    State(state): State<SharedState>,
    ConnectInfo(connect_info): ConnectInfo<SocketAddr>,
    req: Request<Body>,
    next: Next,
) -> Response {
    // ... path exemption check ...

    let (limiter, trusted) = {
        let s = state.lock().await;
        (s.rate_limiter.clone(), s.trusted_proxies.clone())
    };

    let ip = extract_client_ip(&req, Some(&connect_info), &trusted);
    if limiter.check_key(&ip.to_string()).is_err() {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({
            "error": "rate limit exceeded", "retry_after_seconds": 60
        }))).into_response();
    }
    next.run(req).await
}
```

**Router setup** must use `into_make_service_with_connect_info::<SocketAddr>()`.

### Test Plan
- `extract_ip_uses_direct_peer_when_no_proxy`: Direct connection → peer IP
- `extract_ip_uses_xff_from_trusted_proxy`: Behind trusted proxy → XFF client IP
- `extract_ip_ignores_xff_from_untrusted_source`: Spoofed XFF from untrusted → direct IP
- `extract_ip_handles_multiple_xff_hops`: Multiple proxies → rightmost untrusted IP

---

## Task 15.9: Security Documentation Update

**Priority:** — Documentation  
**OWASP:** A09 Security Logging & Monitoring  
**CWE:** CWE-1059 — Incomplete Documentation  
**Audit Citation:** §Alpha Security Limitations — "These limitations are acceptable for single-user local development"

### Current State

**File:** `SECURITY.md`, lines 108–115  
**Problem:** The alpha security limitations list references v0.1.0-alpha.1 and lists limitations that will be fixed in Sprint 15. The document needs to reflect the new security posture.

### Required Change

Restructure alpha limitations into **"Resolved (Sprint 15)"** and **"Remaining Limitations"** sections. Add documentation for new security configuration options (TLS pinning, trusted proxies, MCP authentication). Update version applicability to v0.4.0+.

Key changes:
- Move all 7 Sprint 15 fixes to "Resolved" section with strikethrough
- List 6 remaining limitations (session persistence, TLS on REST API, agent encryption, key rotation, SQLite encryption, content scanning sampling)
- Add TLS pinning config example with `openssl` command to obtain SPKI pins
- Add trusted proxy configuration: `brainiak config set --trusted-proxies "10.0.0.0/8"`
- Add MCP authentication JSON-RPC example
- Update version string from `v0.1.0-alpha.1` to `v0.4.0`

### Test Plan
- `security_md_lists_all_7_resolved_issues`: All Sprint 15 items in "Resolved" section
- `security_md_remaining_limitations_accurate`: Remaining items match current state
- `security_md_version_updated`: Version string matches current release
- `security_md_config_examples_valid`: TLS pin and trusted proxy examples are copy-pasteable

---

## Sprint Summary

| # | Task | Pri | Crate(s) | Lines Δ | Risk | Effort |
|---|------|-----|----------|---------|------|--------|
| 15.1 | MCP Stdio Auth | P1 | `brainiak-mcp`, `brainiak-auth` | ~80 | Medium | M |
| 15.2 | Content Egress Gateway | P1 | `brainiak-retrieval` | ~100 | Low | L |
| 15.3 | Windows Backup Key ACL | P2 | `brainiak-backup` | ~40 | Low | S |
| 15.4 | Per-Workspace API Keys | P2 | `brainiak-api`, `brainiak-storage` | ~150 | Medium | L |
| 15.5 | TLS Certificate Pinning | P2 | `brainiak-models`, `brainiak-core` | ~100 | Medium | M |
| 15.6 | Patch Staging Enforcement | P3 | `brainiak-mcp` | ~30 | Low | S |
| 15.7 | Sandbox Args Validation | P3 | `brainiak-sandbox` | ~80 | Low | M |
| 15.8 | IP Extraction Hardening | P3 | `brainiak-api` | ~80 | Medium | M |
| 15.9 | Security Doc Update | — | `SECURITY.md` | ~60 | None | S |

**Total estimated:** ~720 lines changed, ~8 files, 9 tasks  
**Dependencies:** 15.1 is prerequisite for 15.4 (per-workspace keys depend on auth infrastructure)  
**Risk areas:** 15.5 (TLS pinning adds `rustls`/`ring` dependencies), 15.3 (Windows API calls via `windows` crate)

---

## Acceptance Criteria

1. ✅ MCP stdio requires `authenticate` before any tool call (CWE-306 closed)
2. ✅ `sensitivity_filter` performs content-level prompt injection + secret scanning (LLM01 closed)
3. ✅ Windows `backup.key` restricted to current user via ACL (CWE-732 closed)
4. ✅ Per-workspace API keys stored and validated independently (CWE-1220 closed)
5. ✅ `tls_pins` in provider config enforced on TLS handshake (CWE-295 closed)
6. ✅ `apply_patch` rejects calls without `staging_id` + valid `health_token` (CWE-862 closed)
7. ✅ All sandbox task arguments validated before `Command::args()` (CWE-88 closed)
8. ✅ IP extraction uses `ConnectInfo` + trusted proxy CIDR (CWE-923 closed)
9. ✅ `SECURITY.md` reflects v0.4.0 security posture with resolved limitations

