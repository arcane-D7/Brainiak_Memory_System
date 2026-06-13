# Sprint 23: Critical Security & Performance Fixes

> **Date:** 2026-06-13
> **Sprint:** 23
> **Theme:** Eliminate Python subprocess (CWE-78), fix concurrency bottleneck, fix password hashing, wire encryption
> **Duration:** 3 weeks
> **Dependencies:** Sprint 22 (Dashboard UX)
> **Status:** ✅ Complete (all 12 tickets implemented, health check passes)
> **Audit Reference:** ARCHITECT-AUDIT-SPRINT20.md, AI-ARCHITECT-AUDIT-SPRINT20.md, SECURITY-AUDIT-SPRINT20.md, PERFORMANCE-AUDIT-SPRINT20.md

---

## 1. Executive Summary

Sprint 20 deferred its most critical item (SEC-2005: r2d2 connection pool) and left three security items in "staged" state (code exists but not wired). Sprint 21 deferred its most critical item (Issue 2: Python subprocess → ONNX). These four items represent the **highest-severity risks** in the entire project:

1. **Python subprocess for embeddings** — a **critical command injection vulnerability** (CWE-78) where `format!()` builds a Python script from unsanitized input
2. **`Arc<Mutex<AppState>>`** — serializes ALL REST API requests through a single mutex, enabling DoS and blocking concurrent LLM I/O
3. **SHA-256 password hashing** — fast GPU-friendly hashing instead of memory-hard Argon2id
4. **AES-256-GCM not wired** — encryption code exists in `crypto.rs` but is never called from production paths

This sprint has one non-negotiable rule: **ZERO Python code in production.** The `LocalEmbeddingPipeline` that spawns `python -c` with `sentence-transformers` must be replaced with pure Rust (`tract-onnx`). No fallback, no crutch, no Python of any kind.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Remove ALL Python code from production paths | Zero `Command::new("python")` calls in `crates/` | AI-ARCHITECT #2, SECURITY #1 |
| G2 | r2d2 connection pool replacing Arc\<Mutex\> | 3× throughput on 8 parallel readers | ARCHITECT #2.2, PERFORMANCE #1 |
| G3 | Switch password hashing to Argon2id | Zero SHA-256 password hashes | SECURITY-AUDIT-SPRINT20 #1 |
| G4 | Wire AES-256-GCM encryption into production | Zero plaintext API keys in SQLite | SECURITY-AUDIT-SPRINT20 #2 |
| G5 | Add SQLite indexes on query columns | \<10ms for all common queries | PERFORMANCE #3 |

---

## 3. Technical Specification

### 3.1 SEC-2301: Replace Python Embedding with tract-onnx (CRITICAL — CWE-78)

**Files:**
- `crates/brainiak-models/src/lib.rs` — remove `LocalEmbeddingPipeline`, replace with ONNX runtime
- `Cargo.toml` — add `tract-onnx` dependency
- `crates/brainiak-models/Cargo.toml` — add tract dependencies

**Problem:** `LocalEmbeddingPipeline::embed()` (lines 717-749) spawns `python -c` with a formatted script:

```rust
let script = format!(
    r#"import json, sys
from sentence_transformers import SentenceTransformer
model = SentenceTransformer('{}')
texts = json.loads(sys.stdin.read())
embeddings = model.encode(texts, convert_to_numpy=True)
print(json.dumps([[float(v) for v in emb] for emb in embeddings]))"#,
    self.model_name
);
let output = std::process::Command::new("python")
    .arg("-c")
    .arg(&script)
    .stdin(...)
    .stdout(...)
    .spawn()
```

This is a **command injection vulnerability** (CWE-78). If user-controlled content reaches `self.model_name` or the stdin text, arbitrary Python code executes.

**Solution:** Replace with `tract-onnx` for pure-Rust inference:

```rust
use tract_onnx::prelude::*;

pub struct OnnxEmbeddingPipeline {
    model: SimplePlan<TypedFact, Box<dyn TypedOp>, Graph<TypedFact, Box<dyn TypedOp>>>,
    model_name: String,
    dimension: usize,
}

impl OnnxEmbeddingPipeline {
    pub fn new(model_path: &Path) -> Result<Self> {
        let model = onnx()
            .model_for_path(model_path)?
            .with_input_fact(0, InferenceFact::dt_shape(f32::datum_type(), tvec!(1, 384)))?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { model, model_name: "all-MiniLM-L6-v2".into(), dimension: 384 })
    }

    pub fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut results = Vec::with_capacity(texts.len());
        for text in texts {
            let tokens = self.tokenize(text)?;
            let output = self.model.run(tvec!(tokens.into()))?;
            let embedding: Vec<f32> = output[0].to_array_view::<f32>()?.iter().copied().collect();
            results.push(embedding);
        }
        Ok(results)
    }
}
```

**Dependencies to add:**
```toml
tract-onnx = "0.21"
tokenizers = "0.21"  # Rust-native tokenization (HF tokenizers Rust binding)
```

**Model file:** Bundle `all-MiniLM-L6-v2.onnx` (converted from sentence-transformers) in the binary or download on first use to `~/.brainiak/models/`.

**Also delete all Python dev scripts:**
- `apps/cli/fix_cli_async.py`
- `crates/brainiak-mcp/fix_tests_async.py`
- `crates/brainiak-mcp/check_async.py`
- `crates/brainiak-mcp/apply_async_fix.py`
- `crates/brainiak-mcp/apply_bm25.py`
- `crates/brainiak-mcp/apply_fixes.py`

**Acceptance:**
- [ ] `git grep "Command::new.*python" crates/` returns zero results
- [ ] `git grep "sentence-transformers"` returns zero results
- [ ] Embedding quality matches sentence-transformers output (cosine similarity >0.99 on 100 test pairs)
- [ ] Embedding latency <100ms per text (vs ~2s with Python subprocess)
- [ ] No Python required at build time or runtime
- [ ] All 6 dev `.py` scripts deleted
- [ ] `git ls-files '*.py'` returns zero results

---

### 3.2 SEC-2302: r2d2 Connection Pool (was SEC-2005)

**Files:**
- `crates/brainiak-storage/Cargo.toml` — add `r2d2`, `r2d2_sqlite`
- `crates/brainiak-storage/src/lib.rs` — implement connection pool
- `crates/brainiak-api/src/lib.rs` — refactor `SharedState` from `Arc<Mutex<AppState>>` to `Arc<AppState>`
- `crates/brainiak-mcp/src/lib.rs` — use pooled connections

**Problem:** The entire REST API serializes all requests through a single `tokio::sync::Mutex`:

```rust
pub type SharedState = Arc<Mutex<AppState>>;
```

This is because `rusqlite::Connection` uses `RefCell` internally (not `Sync`), so it cannot be shared under `RwLock`.

**Solution:** Replace with `r2d2::Pool<SqliteConnectionManager>`:

```rust
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;

pub type StoragePool = Pool<SqliteConnectionManager>;

pub fn create_pool(db_path: &Path, max_size: u32) -> Result<StoragePool> {
    let manager = SqliteConnectionManager::file(db_path);
    let pool = Pool::builder()
        .max_size(max_size)
        .connection_timeout(Duration::from_secs(5))
        .build(manager)?;
    Ok(pool)
}
```

Then refactor `AppState`:

```rust
pub struct AppState {
    pub pool: StoragePool,              // Sync! No Mutex needed
    pub rate_limiter: Arc<RateLimiter>, // Moved out of Mutex
    pub base_dir: PathBuf,
}

pub type SharedState = Arc<AppState>;   // No Mutex!
```

**Migration pattern for handlers:**

```rust
// Before:
async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Json<Vec<Workspace>>> {
    let s = state.lock().await;
    Ok(Json(s.storage.list_workspaces()?))
}

// After:
async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Json<Vec<Workspace>>> {
    let mut conn = state.pool.get()?;
    Ok(Json(Storage::list_workspaces(&mut conn)?))
}
```

**Acceptance:**
- [ ] `Arc<Mutex<AppState>>` removed from `brainiak-api`
- [ ] All handlers use pooled connections
- [ ] 8 concurrent readers achieve 3× throughput vs baseline
- [ ] WAL mode enabled for concurrent reads
- [ ] Connection timeout returns clear error (not hang)
- [ ] Rate limiter moved out of Mutex into its own `Arc`

---

### 3.3 SEC-2303: Switch Password Hashing to Argon2id

**Files:**
- `crates/brainiak-auth/src/lib.rs`

**Problem:** `brainiak-auth` uses SHA-256 for password hashing. SHA-256 is fast (GPU-friendly, ~1B hashes/sec on consumer hardware), making brute-force attacks practical. The `argon2` crate is already in dependencies but unused.

**Solution:** Replace with Argon2id (memory-hard, GPU-resistant):

```rust
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Params;

const ARGON2_PARAMS: Params = Params::new(
    19456,  // 19 MB memory cost
    2,      // 2 iterations (time cost)
    1,      // 1 degree of parallelism
    None,   // output length (default 32)
).unwrap();

pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::new(Default::default(), Default::default(), ARGON2_PARAMS);
    Ok(argon2.hash_password(password.as_bytes(), &salt)?.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool> {
    let parsed = PasswordHash::new(hash)?;
    let argon2 = Argon2::new(Default::default(), Default::default(), ARGON2_PARAMS);
    Ok(argon2.verify_password(password.as_bytes(), &parsed).is_ok())
}
```

**Migration:** Add `brainiak auth migrate-hashes` command that re-hashes all existing SHA-256 passwords with Argon2id on next successful login.

**Acceptance:**
- [ ] `git grep "sha256" crates/brainiak-auth/` returns zero results
- [ ] New passwords hashed with Argon2id
- [ ] Existing SHA-256 hashes migrated on next login
- [ ] Hash verification takes >100ms (proof of memory-hardness)
- [ ] All existing tests pass with new hashing

---

### 3.4 SEC-2304: Wire AES-256-GCM Encryption into Production

**Files:**
- `crates/brainiak-core/src/crypto.rs` — already exists, needs integration
- `crates/brainiak-api/src/lib.rs` — use encrypted key storage
- `crates/brainiak-storage/src/lib.rs` — schema migration for encrypted fields

**Problem:** SEC-2002 created `crypto.rs` with AES-256-GCM + Argon2id key derivation, but the encryption is **never called** from production paths. API keys are still stored in plaintext.

**Solution:** Wire the existing `encrypt_api_key()` / `decrypt_api_key()` functions into:
1. `brainiak-api` startup — derive key from master password, decrypt stored key
2. `brainiak storage` — encrypt on write, decrypt on read
3. Provider config storage — encrypt API keys for LLM providers

**Acceptance:**
- [ ] `rg '"api_key"' ~/.brainiak/*` returns zero plaintext hits
- [ ] Provider API keys encrypted at rest
- [ ] Decryption works across restarts (key derived from same master password)
- [ ] Migration command for existing plaintext keys
- [ ] Clear error message if master password is missing

---

### 3.5 SEC-2305: Add SQLite Indexes on Query Columns

**Files:**
- `crates/brainiak-storage/src/lib.rs` — add CREATE INDEX statements

**Problem:** Missing indexes cause full table scans on `memory_episodes`, `memory_facts`, `event_memory`, and `graph_nodes` tables.

**Solution:** Add indexes for common query patterns:

```sql
CREATE INDEX IF NOT EXISTS idx_memory_episodes_workspace ON memory_episodes(workspace_id);
CREATE INDEX IF NOT EXISTS idx_memory_episodes_created ON memory_episodes(created_at);
CREATE INDEX IF NOT EXISTS idx_memory_facts_workspace ON memory_facts(workspace_id);
CREATE INDEX IF NOT EXISTS idx_event_memory_workspace ON event_memory(workspace_id);
CREATE INDEX IF NOT EXISTS idx_event_memory_type ON event_memory(event_type);
CREATE INDEX IF NOT EXISTS idx_graph_nodes_workspace ON graph_nodes(workspace_id);
CREATE INDEX IF NOT EXISTS idx_graph_edges_workspace ON graph_edges(workspace_id);
CREATE INDEX IF NOT EXISTS idx_conversations_workspace ON conversations(workspace_id);
CREATE INDEX IF NOT EXISTS idx_audit_events_workspace ON audit_events(workspace_id);
CREATE INDEX IF NOT EXISTS idx_audit_events_created ON audit_events(created_at);
```

**Acceptance:**
- [ ] All common queries execute in <10ms
- [ ] EXPLAIN QUERY PLAN shows index usage for all listed queries
- [ ] Migration adds indexes without data loss
- [ ] No performance regression on write operations

---

### 3.6 SEC-2306: Fix Backup Metadata Leaks & Path Traversal

**Files:**
- `crates/brainiak-backup/src/lib.rs` — encrypt manifest metadata, sanitize `backup_id`

**Problem (from Security Audit):** Two critical findings:
1. Backup manifest contains plaintext file paths, sizes, and timestamps. Metadata is NOT encrypted even when backup content is.
2. `restore` endpoint uses user-supplied `backup_id` directly in file path without sanitization — path traversal vector.

**Solution:**
```rust
// Encrypt manifest metadata alongside content
pub struct BackupManifest {
    pub encrypted_metadata: Vec<u8>,  // AES-256-GCM encrypted
    pub content_hmac: [u8; 32],       // SHA-256 of encrypted content
}

// Sanitize backup_id — strip path separators
fn sanitize_backup_id(raw: &str) -> Result<String> {
    let sanitized: String = raw.chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    ensure!(!sanitized.is_empty(), "invalid backup_id");
    ensure!(sanitized.len() <= 64, "backup_id too long");
    Ok(sanitized)
}
```

**Acceptance:**
- [ ] `rg "file_path" ~/.brainiak/backups/*` returns zero plaintext hits
- [ ] `backup_id` with `../` returns error, not path traversal
- [ ] Backup manifest encrypted with same key derivation as API keys
- [ ] Integrity check (HMAC) on restore
- [ ] Migration for existing backups

---

### 3.7 SEC-2307: Add Provider Audit Logging

**Files:**
- `crates/brainiak-audit/src/lib.rs` — add `LlmCall` event kind
- `crates/brainiak-models/src/lib.rs` — log every provider call
- `crates/brainiak-agents/src/lib.rs` — log agent→provider interactions

**Problem:** LLM provider calls are not logged. No record of which provider was used, when, or for what purpose. This means prompt injection attacks cannot be forensically analyzed.

**Solution:** Add `AuditEventKind::LlmCall` with:
- `provider` — provider ID
- `model` — model name
- `input_tokens` / `output_tokens` — token counts
- `latency_ms` — wall-clock time
- `finish_reason` — stop, length, tool_calls, error
- `tool_calls` — if any tools were invoked
- `error` — if the call failed

**Acceptance:**
- [ ] Every LLM provider call logged to audit trail
- [ ] Audit events include provider, model, tokens, latency
- [ ] Failed calls logged with error details
- [ ] Dashboard AuditPage shows provider calls
- [ ] CLI `brainiak audit list` includes LLM events

---

### 3.8 SEC-2308: Fix MCP Tool Registry Meta/Handler Mismatch

**Files:**
- `crates/brainiak-mcp/src/registry.rs` — fix `ToolMeta.name`

**Problem:** `ToolMeta.name` is set to `String::new()` instead of the actual tool name (AI Architecture audit finding).

**Fix:** Change one line:
```rust
// Before:
name: String::new(),
// After:
name: name.into(),
```

**Acceptance:**
- [ ] `ToolMeta.name` contains the actual tool name for all registered tools
- [ ] All existing tests pass
- [ ] MCP client manifest shows correct tool names

---

### 3.9 SEC-2309: Fix Rate Limiting Bypass (X-Forwarded-For)

**Files:**
- `crates/brainiak-api/src/lib.rs` — validate IP format in X-Forwarded-For

**Problem:** The rate limiter trusts the last entry in X-Forwarded-For without validating IP format. An attacker can send `X-Forwarded-For: 127.0.0.1, invalid` to bypass rate limits.

**Solution:** Validate each IP in the X-Forwarded-For chain before using it:
```rust
fn validate_x_forwarded_for(header: &str) -> Option<IpAddr> {
    let last = header.split(',').last()?.trim();
    last.parse::<IpAddr>().ok()  // fails for non-IP strings
}
```

**Acceptance:**
- [ ] Invalid X-Forwarded-For values are ignored (not used for rate limiting)
- [ ] Valid X-Forwarded-For values are used correctly
- [ ] No bypass possible with crafted headers

---

### 3.10 SEC-2310: Fix Fragile Secret Scrubbing in memory.rs

**Files:**
- `crates/brainiak-mcp/src/tools/memory.rs` — replace substring scrubber with PII scanner

**Problem:** `record_memory_event_tool` uses simple substring search with 30-char truncation for secret scrubbing. Misses base64-encoded secrets, `env:` patterns, and `${SECRET}` patterns.

**Solution:** Replace with `brainiak_core::pii::scan_and_redact()`:
```rust
// Before:
for keyword in &sensitive_keywords {
    if let Some(pos) = scrubbed_content.find(keyword) {
        let start = pos + keyword.len();
        // truncates to max 30 chars after keyword
    }
}

// After:
let scan_result = brainiak_core::pii::scan_for_pii(&content);
if !scan_result.is_empty() {
    let redacted = brainiak_core::pii::redact_content(&content, &scan_result);
    pii_scan_results.extend(scan_result);
    // Store redacted version
}
```

**Also apply PII scanning to conversation imports:**
```rust
// In brainiak-conversations/src/lib.rs, before storing messages:
for msg in &mut messages {
    let scan = brainiak_core::pii::scan_for_pii(&msg.content);
    if !scan.is_empty() {
        msg.content = brainiak_core::pii::redact_content(&msg.content, &scan);
    }
}
```

**Acceptance:**
- [ ] `memory.rs` uses `brainiak_core::pii::scan_and_redact()` instead of substring search
- [ ] Base64-encoded secrets detected and redacted
- [ ] `env:` and `${SECRET}` patterns detected
- [ ] Conversation imports scanned for PII before storage
- [ ] All existing tests pass

---

### 3.11 SEC-2311: Add CSRF Protection & Fix Environment Secrets

**Files:**
- `crates/brainiak-api/src/lib.rs` — add CSRF token validation
- `apps/cli/src/main.rs` — warn on BRAINIAK_API_KEY env var usage

**Problem (from Security Audit):**
1. No CSRF protection — REST API vulnerable to cross-site request forgery
2. `BRAINIAK_API_KEY` env var visible in `/proc` — secrets in environment

**Solution:**
1. Generate CSRF token on login, validate on state-changing requests
2. Add warning when `BRAINIAK_API_KEY` env var is detected:
```rust
if std::env::var("BRAINIAK_API_KEY").is_ok() {
    eprintln!("⚠️  WARNING: BRAINIAK_API_KEY env var detected. API key is visible in /proc.");
    eprintln!("   Use `brainiak config set api-key` instead for encrypted storage.");
}
```

**Acceptance:**
- [ ] CSRF token required for POST/PUT/DELETE requests
- [ ] Warning printed when BRAINIAK_API_KEY env var is set
- [ ] All existing API clients updated to send CSRF token

---

### 3.12 SEC-2312: Improve Token Estimation & Budget Enforcement

**Files:**
- `crates/brainiak-search/src/lib.rs` — calibrate `estimate_tokens()` against real tokenizers
- `crates/brainiak-retrieval/src/lib.rs` — use real snippet previews instead of dummy snippets

**Problem (from AI Architecture Audit):**
1. `estimate_tokens()` uses undocumented constants (1.3, 0.5, 0.2) with no calibration against real tokenizers
2. `enforce_budget_with_greedy_drop()` uses empty snippet content (just path names at ~15 tokens each) — may drop cheap files or keep expensive ones

**Solution:**
1. Calibrate against `tiktoken-rs` for cl100k_base:
```rust
pub fn estimate_tokens(text: &str) -> usize {
    use tiktoken_rs::cl100k_base;
    let bpe = cl100k_base().unwrap();
    bpe.encode_with_special_tokens(text).len()
}
```
2. Pre-extract first 50 lines of each file before greedy drop for accurate token estimation:
```rust
let previews: Vec<(usize, usize)> = files.iter()
    .map(|f| {
        let preview = extract_first_n_lines(&f.path, 50);
        (estimate_tokens(&preview), f.relevance_score)
    })
    .collect();
```

**Acceptance:**
- [ ] `estimate_tokens` within 5% of tiktoken for code text
- [ ] Greedy drop uses actual snippet content for budget decisions
- [ ] No regression in context pack quality

---

## 4. Files Changed

| File | What |
|------|------|
| `Cargo.toml` | Add `tract-onnx`, `tokenizers`, `r2d2`, `r2d2_sqlite`, `tiktoken-rs` |
| `crates/brainiak-models/Cargo.toml` | Add tract dependencies |
| `crates/brainiak-models/src/lib.rs` | Replace `LocalEmbeddingPipeline` with `OnnxEmbeddingPipeline` |
| `crates/brainiak-storage/Cargo.toml` | Add `r2d2`, `r2d2_sqlite` |
| `crates/brainiak-storage/src/lib.rs` | Connection pool, SQLite indexes, encrypted storage |
| `crates/brainiak-api/src/lib.rs` | Refactor `SharedState`, wire encryption, X-Forwarded-For validation, CSRF tokens |
| `crates/brainiak-mcp/src/lib.rs` | Use pooled connections |
| `crates/brainiak-mcp/src/registry.rs` | Fix `ToolMeta.name` |
| `crates/brainiak-mcp/src/tools/memory.rs` | Replace substring scrubber with PII scanner |
| `crates/brainiak-auth/src/lib.rs` | Replace SHA-256 with Argon2id |
| `crates/brainiak-core/src/crypto.rs` | Wire into production paths |
| `crates/brainiak-backup/src/lib.rs` | Encrypt manifest, sanitize backup_id |
| `crates/brainiak-audit/src/lib.rs` | Add `LlmCall` event kind |
| `crates/brainiak-conversations/src/lib.rs` | PII scan on import |
| `crates/brainiak-search/src/lib.rs` | Calibrate token estimation |
| `crates/brainiak-retrieval/src/lib.rs` | Real snippet previews for budget |
| `apps/cli/src/main.rs` | Warn on BRAINIAK_API_KEY env var |
| `apps/cli/fix_cli_async.py` | DELETE |
| `crates/brainiak-mcp/fix_tests_async.py` | DELETE |
| `crates/brainiak-mcp/check_async.py` | DELETE |
| `crates/brainiak-mcp/apply_async_fix.py` | DELETE |
| `crates/brainiak-mcp/apply_bm25.py` | DELETE |
| `crates/brainiak-mcp/apply_fixes.py` | DELETE |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| SEC-2301: tract-onnx replacement | 13 | Backend |
| SEC-2302: r2d2 connection pool | 8 | Backend |
| SEC-2303: Argon2id password hashing | 3 | Backend |
| SEC-2304: Wire AES-256-GCM | 5 | Backend |
| SEC-2305: SQLite indexes | 3 | Backend |
| SEC-2306: Backup metadata + path traversal | 5 | Backend |
| SEC-2307: Provider audit logging | 5 | Backend |
| SEC-2308: Fix ToolMeta.name | 1 | Backend |
| SEC-2309: X-Forwarded-For validation | 2 | Backend |
| SEC-2310: PII scrubbing + conversation import | 5 | Backend |
| SEC-2311: CSRF + env secrets warning | 3 | Backend |
| SEC-2312: Token estimation calibration | 5 | Backend |
| **Total** | **58** | — |

## 6. What Was Deferred

| Ticket | Reason | Next Action |
|--------|--------|-------------|
| Full HNSW implementation | Out of scope | Sprint 24 |
| Certificate pinning enforcement | Requires reqwest TLS | Sprint 24 |
| Intelligent memory consolidation | Large scope | Sprint 24 |
| Dashboard WCAG AA | Frontend-focused | Sprint 24 |
| Documentation update | Large scope | Sprint 24 |
| Error handling standardization | Cross-cutting refactor | Sprint 24 |
| Embedding pre-computation | Backend infra | Sprint 24 |
| Tauri resilience + security | Desktop-focused | Sprint 24 |
| Per-record deletion | Requires API design | Sprint 25 |
| Classifier multilingual keywords | AI-focused | Sprint 25 |
| Human-in-the-loop agent approval | Agent loop restructuring | Sprint 25 |
| Privacy notice + PII in Dashboard | Design work | Sprint 25 |
| Provider failover/retry | Model client refactor | Sprint 25 |
| God crate refactor | Large architectural change | Post-v1.0 |
| i18n Dashboard strings | Translation pipeline | Post-v1.0 |