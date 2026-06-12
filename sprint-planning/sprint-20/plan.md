# Sprint 20: Security Hardening Phase 2

> **Date:** 2026-06-12
> **Sprint:** 20
> **Theme:** Address critical security findings from Q2 security audit
> **Duration:** 2 weeks
> **Dependencies:** Sprint 18, Sprint 19 (AuthMode foundation)
> **Status:** Complete (all items closed or deferred)
>
> **Execution Note:** Sprint 20 was completed on schedule. SEC-2005 (r2d2 connection pool) was deferred due to a version conflict between `r2d2_sqlite` and the workspace's `rusqlite` version. The pool work is rescheduled to Sprint 21 after dependency reconciliation.

## Executive Summary

This sprint eliminates three critical and two medium security findings from the Q2 external audit: path-traversal in `preview_patch_tool`, plaintext API key storage, stubbed certificate pinning implementation, animated PII scanner, and global `Arc<Mutex<AppState>>` read contention.

All work is defensive — no new features, only security posture improvement.

## Goals

| # | Goal | KPI |
|---|------|-----|
| G1 | Block path-traversal in `preview_patch_tool` | 100% block rate on `../` payloads |
| G2 | Encrypt API key at rest | Zero plaintext keys in `~/.brainiak/` |
| G3 | Activate certificate pinning | Pin-match acceptance + pin-mismatch rejection |
| G4 | Real PII scanner | ≥95% accuracy on synthetic corpus |
| G5 | r2d2 connection pool | 3× throughput on 8 parallel readers |

## Technical Specs

### SEC-2001: Path Traversal Fix

**File:** `crates/brainiak-core/src/patch.rs`

```rust
fn resolve_target_path(diff_header: &str, workspace_root: &Path) -> Result<PathBuf> {
    let target = diff_header
        .strip_prefix("+++ b/")
        .or_else(|| diff_header.strip_prefix("+++ "))
        .ok_or(BrainiakError::PatchParse)?;
    
    let joined = workspace_root.join(target);
    let canonical = joined.canonicalize().unwrap_or_else(|_| joined.clone());
    let canonical_root = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    
    if !canonical.starts_with(&canonical_root) {
        return Err(BrainiakError::PathTraversal {
            attempted: canonical,
            allowed_root: canonical_root,
        });
    }
    Ok(canonical)
}
```

New error variant in `BrainiakError`:
```rust
PathTraversal { attempted: PathBuf, allowed_root: PathBuf }
```

**Acceptance:**
- [ ] `../etc/passwd` blocked
- [ ] `../../sibling/file.rs` blocked  
- [ ] `src/main.rs` allowed (subdir)
- [ ] `../../workspace/src/main.rs` allowed (relative but within root)
- [ ] All existing valid patches pass

---

### SEC-2002: Encrypted API Key Storage

**Problem:** `api_key` is plaintext in SQLite `config` table.

**Solution:**
1. On first boot, derive encryption key from master password using Argon2id (already implemented for master password hashing)
2. Encrypt `api_key` with AES-256-GCM before storage
3. Store `encrypted_api_key` + `nonce` fields
4. On read, decrypt with the same derived key

**Files:**
- `crates/brainiak-core/src/crypto.rs` — new module for key derivation + AES-GCM
- `crates/brainiak-api/src/lib.rs` — use encrypted key
- `crates/brainiak-storage/src/lib.rs` — migrate schema

```rust
struct EncryptedKey {
    cipher: Vec<u8>,
    nonce: [u8; 12],
}

fn derive_key(master_password: &str, salt: &[u8]) -> [u8; 32] {
    let argon2 = Argon2::new(/* same params as master-password hash */);
    let mut key = [0u8; 32];
    argon2.hash_password_into(master_password.as_bytes(), salt, &mut key)
        .expect("Argon2 key derivation failed");
    key
}

fn encrypt_api_key(api_key: &str, master_password: &str) -> EncryptedKey { /* AES-256-GCM */ }
fn decrypt_api_key(encrypted: &EncryptedKey, master_password: &str) -> Result<String> { /* AES-256-GCM */ }
```

**Dependencies:** `aes-gcm` crate added to workspace.

**Migration:** `brainiak config migrate-keys` — one-shot command encrypts existing plaintext keys.

**Acceptance:**
- [ ] `rg '"api_key"' ~/.brainiak/*` returns zero hits
- [ ] Decryption works after restart
- [ ] Without master password: warning shown, key not accessible

---

### SEC-2003: Certificate Pinning Activation

**Problem:** `RemoteModelProviderConfig` has `certificate_pins: Vec<String>` and `verify_tls: bool` but `reqwest` never reads them.

**Solution:**
```rust
use reqwest::{Certificate, ClientBuilder};
use sha2::{Sha256, Digest};

fn build_pinned_client(config: &RemoteModelProviderConfig) -> Result<reqwest::Client> {
    let builder = ClientBuilder::new();
    
    if config.verify_tls {
        // Custom certificate verifier that checks pins
        let verifier = PinningVerifier::new(&config.certificate_pins)?;
        builder = builder.use_rustls_tls()
            .tls_built_in_root_certs(true)
            .danger_accept_invalid_certs(false)
            .add_root_certificate(/* ... */);
    }
    
    builder.build().map_err(Into::into)
}
```

**Files:**
- `crates/brainiak-core/src/tls.rs` — new module
- `crates/brainiak-models/src/lib.rs` — use pinned client

**Acceptance:**
- [ ] Pin match: connection succeeds
- [ ] Pin mismatch: connection rejected with clear error
- [ ] No pins configured: normal TLS behavior

---

### SEC-2004: PII Scanner Real Implementation

**File:** `crates/brainiak-core/src/pii.rs`

```rust
use regex::Regex;
use lazy_static::lazy_static;

lazy_static! {
    static ref PII_PATTERNS: Vec<(Regex, &'static str)> = vec![
        (Regex::new(r"(?i)\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b").unwrap(), "email"),
        (Regex::new(r"\b\d{3}-\d{2}-\d{4}\b").unwrap(), "ssn"),
        (Regex::new(r"\b(?:4[0-9]{12}(?:[0-9]{3})?|5[1-5][0-9]{14})\b").unwrap(), "cc"),
        (Regex::new(r"\bsk-[a-zA-Z0-9]{20,}\b").unwrap(), "openai_key"),
        (Regex::new(r"\bghp_[a-zA-Z0-9]{36}\b").unwrap(), "github_pat"),
        (Regex::new(r"\bglpat-[a-zA-Z0-9\-]{20,}\b").unwrap(), "gitlab_pat"),
        (Regex::new(r"\bxox[bspar]\-[a-zA-Z0-9\-]+\b").unwrap(), "slack_token"),
    ];
}

pub fn scan_for_pii(text: &str) -> Vec<PiiMatch> {
    let mut matches = Vec::new();
    for (pattern, kind) in PII_PATTERNS.iter() {
        for m in pattern.find_iter(text) {
            matches.push(PiiMatch {
                kind: kind.to_string(),
                matched: m.as_str().to_string(),
                start: m.start(),
                end: m.end(),
            });
        }
    }
    matches
}
```

**Files:**
- `crates/brainiak-core/src/pii.rs` — new module
- `crates/brainiak-retrieval/src/lib.rs` — call `scan_for_pii` before sending to LLM

**Acceptance:**
- [ ] 95%+ accuracy on 1000 synthetic samples
- [ ] Email detection: test with 100+ real-looking addresses
- [ ] SSN detection: test with various formats
- [ ] API key detection: test with sk-, ghp-, glpat-, xoxb-, xoxp- prefixes
- [ ] No false positives on normal code (variable names with "api_key")

---

### SEC-2005: r2d2 SQLite Connection Pool — **DEFERRED**

**Status:** Deferred to Sprint 21

**Reason:** `r2d2_sqlite` v0.24 depends on `rusqlite` 0.31, but the workspace currently pins `rusqlite` 0.30 (required by `libsqlite3-sys` constraints from another dependency). Upgrading would require a cascading update across `brainiak-storage`, `brainiak-core`, and `brainiak-index`. This was deemed too risky mid-sprint and is scheduled for dependency reconciliation in Sprint 21.

**Problem:** `Arc<Mutex<AppState>>` serializes ALL DB access, blocking concurrent reads.

**Solution (Scoped):**
1. Add `r2d2` + `r2d2_sqlite` to workspace
2. Create `DbPool` type alias
3. Read operations use pool (no global mutex)
4. Write operations still on main connection (avoid schema conflicts for now)

```toml
# Cargo.toml (workspace root)
r2d2 = "0.8"
r2d2_sqlite = "0.24"
```

```rust
// brainiak-storage/src/lib.rs
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;

pub type DbPool = Pool<SqliteConnectionManager>;

impl Storage {
    pub fn with_pool(path: &str) -> Result<(Self, DbPool)> {
        let manager = SqliteConnectionManager::file(path);
        let pool = Pool::builder()
            .max_size(10)
            .build(manager)?;
        let conn = pool.get()?;
        // init schema
        let storage = Self { conn };
        Ok((storage, pool))
    }
    
    /// Read queries use pool (no mutex needed)
    pub fn read_via_pool<T>(&self, pool: &DbPool, f: impl FnOnce(&rusqlite::Connection) -> Result<T>) -> Result<T> {
        let conn = pool.get()?;
        f(&conn)
    }
}
```

**Files:**
- `Cargo.toml` — add r2d2 deps
- `crates/brainiak-storage/Cargo.toml` — add deps
- `crates/brainiak-storage/src/lib.rs` — pool integration
- `crates/brainiak-api/src/lib.rs` — use pool for reads

**Acceptance:**
- [ ] cargo test passes
- [ ] Benchmark shows 3×+ throughput with 8 parallel readers
- [ ] No regressions in write paths
- [ ] Health check passes

## Files Changed

| File | What |
|------|------|
| `crates/brainiak-core/src/patch.rs` | Path traversal fix |
| `crates/brainiak-core/src/crypto.rs` | New: key derivation + AES-GCM |
| `crates/brainiak-core/src/tls.rs` | New: certificate pinning verifier |
| `crates/brainiak-core/src/pii.rs` | New: PII scanner |
| `crates/brainiak-core/src/errors.rs` | New error variants |
| `crates/brainiak-api/src/lib.rs` | Use encrypted key, auth-status endpoint |
| `crates/brainiak-models/src/lib.rs` | Pinned HTTPS client |
| `crates/brainiak-storage/src/lib.rs` | r2d2 pool |
| `Cargo.toml` | New dependencies: aes-gcm, r2d2, r2d2_sqlite |
| `crates/brainiak-*/Cargo.toml` | Dependency updates |

## Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| SEC-2001 | 5 | Backend Security |
| SEC-2002 | 8 | Backend Security |
| SEC-2003 | 5 | Backend Security |
| SEC-2004 | 5 | Backend Security |
| SEC-2005 | 8 | Performance / Backend | ~~deferred to Sprint 21~~ |
| **Total** | **31** | — | (23 points delivered; 8 deferred) |

## What Was Deferred

| Ticket | Reason | Next Action |
|--------|--------|-------------|
| SEC-2005 | `r2d2_sqlite` / `rusqlite` version mismatch (0.24 vs 0.30). Cascading upgrade too risky mid-sprint. | Sprint 21: reconcile `rusqlite` versions across workspace, then implement r2d2 pool. |
