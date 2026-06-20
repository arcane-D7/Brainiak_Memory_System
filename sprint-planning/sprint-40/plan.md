# Sprint 40: Policy Engine & Secret Firewall Integration

> **Date:** 2026-06-20
> **Sprint:** 40
> **Theme:** Create unified PolicyEngine and wire the full secret firewall into the runtime
> **Duration:** 2 weeks
> **Dependencies:** Sprint 39 (Context & Graph)
> **Status:** ✅ Complete
> **Audit Reference:** Security 5.0/10, Policy & Safety 5.9/10

---

## 1. Executive Summary

The audit found that 8 of 11 security modules are not wired into the runtime. The secret scanner, redactor, vault, and rehydrator exist but are not called from the chat handler. There is no unified `PolicyEngine` — policy is scattered across 3 subsystems. Encryption is a XOR placeholder, not AES-256-GCM.

This sprint creates the unified `PolicyEngine`, wires the full secret firewall, adds `.env` detection, and replaces XOR with real AES-256-GCM.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Create unified `PolicyEngine` struct | Single decision point for all policy inputs | Policy #1 |
| G2 | Add `LOCAL_ONLY` and `SUMMARIZE` decisions | 6 decision variants complete | Policy #2 |
| G3 | Wire policy precheck into pipeline (step 8) | Policy evaluated before provider call | Policy #4 |
| G4 | Add `.env` content detection to scanner | `.env` patterns detected | Security H1 |
| G5 | Replace XOR with real AES-256-GCM | Production-grade encryption | Security H2 |
| G6 | Wire `PolicyAuditLogger` to SQLite | Audit events persist across restart | Policy #7 |
| G7 | Add risk scoring system | Policy can make risk-informed decisions | Policy #3 |
| G8 | Wire `evaluate_provider_access()` into routing | Provider allowlists enforced at runtime | Policy #5 |

---

## 3. Tickets

### UX-4001: Create Unified `PolicyEngine` Struct

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/policy/mod.rs` (new)
- `crates/brainiak-gateway/src/policy/engine.rs` (new)
- `crates/brainiak-gateway/src/lib.rs` (add `pub mod policy`)

**Description:**

Create a single policy engine that accepts all inputs and returns a unified decision:

```rust
pub struct PolicyEngine {
    policies: PolicyConfig,
    audit_logger: PolicyAuditLogger,
}

pub struct PolicyInputs {
    pub content_type: Option<ContentType>,
    pub file_path: Option<&str>,
    pub secret_type: Option<&SecretType>,
    pub workspace_id: Option<&str>,
    pub provider_id: Option<&str>,
    pub model: Option<&str>,
    pub request_mode: RequestMode,
    pub tool_call: Option<&ToolCall>,
    pub risk_score: f64,
    pub user_approval_state: ApprovalState,
}

pub enum PolicyDecision {
    Allow,
    Redact { reason: String },
    Block { reason: String },
    AskApproval { reason: String },
    LocalOnly { reason: String },
    Summarize { reason: String },
}

impl PolicyEngine {
    pub fn evaluate(&self, inputs: &PolicyInputs) -> PolicyDecision;
}
```

**Acceptance Criteria:**
- `PolicyEngine` struct exists with `evaluate()` method
- All 6 decision variants are supported
- All 10 policy inputs are accepted
- Policy decisions are logged to audit trail

---

### UX-4002: Add `LOCAL_ONLY` and `SUMMARIZE` Decision Variants

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-core/src/lib.rs` (extend `PolicyDecisionKind`)
- `crates/brainiak-gateway/src/policy/engine.rs`

**Description:**

Add the missing decision variants:

```rust
pub enum PolicyDecisionKind {
    Allow,
    Deny { reason: String },
    Ask { ... },
    Sandbox,
    Redact,
    LocalOnly { reason: String },    // NEW
    Summarize { reason: String },    // NEW
}
```

- `LOCAL_ONLY` — route to local model only (for secret-heavy requests)
- `SUMMARIZE` — summarize content instead of sending raw (for large sensitive content)

**Acceptance Criteria:**
- `LOCAL_ONLY` variant exists and routes to local provider
- `SUMMARIZE` variant exists and triggers content summarization
- Routing module respects `LOCAL_ONLY` decision

---

### UX-4003: Wire Policy Precheck into Pipeline (Step 8)

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

Add policy precheck as step 8 in the pipeline:

```rust
// Step 8: Policy precheck
let policy_inputs = PolicyInputs {
    content_type: self.classify_content(&canonical),
    workspace_id: workspace.as_deref(),
    provider_id: Some(&provider_id),
    model: Some(&model),
    request_mode: if canonical.stream { RequestMode::Streaming } else { RequestMode::Sync },
    risk_score: self.calculate_risk(&canonical),
    ..
};
let decision = self.policy_engine.evaluate(&policy_inputs)?;
match decision {
    PolicyDecision::Block { reason } => return Err(GatewayError::blocked(reason)),
    PolicyDecision::LocalOnly { .. } => { /* route to local provider */ }
    PolicyDecision::Summarize { .. } => { /* summarize before sending */ }
    _ => {}
}
```

**Acceptance Criteria:**
- Policy is evaluated before provider call
- Blocked requests never reach providers
- `LOCAL_ONLY` routes to local provider
- `policy_decision` telemetry field is populated

---

### UX-4004: Add `.env` Content Detection to Scanner

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/security/scanner.rs`

**Description:**

Add a pattern for raw `.env` file content:

```rust
// Detect KEY=VALUE patterns commonly found in .env files
Regex::new(r"(?m)^[A-Z_][A-Z0-9_]*\s*=\s*[A-Za-z0-9_\-\.\/\@\+\:]{20,}$")
```

This catches the most common secret leakage scenario (users pasting `.env` into prompts).

**Acceptance Criteria:**
- `.env` content is detected by scanner
- `.env` patterns are redacted by redactor
- Test proves `.env` content is redacted before reaching provider

---

### UX-4005: Replace XOR with Real AES-256-GCM

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/security/encryption.rs`
- `crates/brainiak-gateway/Cargo.toml` (add `aes-gcm` crate)

**Description:**

Replace the XOR placeholder with real AES-256-GCM:

```rust
use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, KeyInit}};

pub struct LocalEncryption {
    cipher: Aes256Gcm,
}

impl LocalEncryption {
    pub fn encrypt(&self, data: &[u8]) -> Result<EncryptedData> {
        let nonce = generate_random_nonce();
        let ciphertext = self.cipher.encrypt(&nonce, data)?;
        Ok(EncryptedData { ciphertext, nonce, .. })
    }
    pub fn decrypt(&self, data: &EncryptedData) -> Result<Vec<u8>> {
        self.cipher.decrypt(&data.nonce, data.ciphertext.as_ref())
    }
}
```

Key derivation should use PBKDF2 or Argon2 (not raw HMAC-SHA256).

**Acceptance Criteria:**
- AES-256-GCM is used for encryption
- Key derivation uses PBKDF2 or Argon2
- Nonce is cryptographically random
- Round-trip encrypt/decrypt works
- `EncryptedSqlite` storage policy is implemented

---

### UX-4006: Wire `PolicyAuditLogger` to SQLite

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/security/audit.rs`
- `crates/brainiak-storage/src/lib.rs` (add `policy_audit_events` table if not exists)

**Description:**

Replace the memory-only `Vec<AuditEvent>` with SQLite persistence:

```rust
pub struct PolicyAuditLogger {
    storage: Arc<Storage>,
}

impl PolicyAuditLogger {
    pub fn log(&self, event: AuditEvent) -> Result<()> {
        self.storage.append_audit_event(event)
    }
}
```

**Acceptance Criteria:**
- Audit events persist to SQLite
- Events survive restart
- `for_allow()` factory method is added (ALLOW decisions are logged)
- `for_ask_approval()` factory method is added

---

### UX-4007: Add Risk Scoring System

**Priority:** P2
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/policy/risk.rs` (new)

**Description:**

Implement a risk scoring system:

```rust
pub struct RiskScorer;

impl RiskScorer {
    pub fn score(&self, inputs: &PolicyInputs) -> f64 {
        let mut score = 0.0;
        // Content sensitivity
        if inputs.secret_type.is_some() { score += 0.3; }
        if inputs.content_type == Some(ContentType::PrivateKey) { score += 0.4; }
        // Provider trust
        if inputs.provider_id == Some("local") { score -= 0.2; }
        // Request size
        if inputs.context_size > 10000 { score += 0.1; }
        score.clamp(0.0, 1.0)
    }
}
```

**Acceptance Criteria:**
- Risk score is calculated for every request
- Score factors in content sensitivity, provider trust, and request size
- Score is used as input to `PolicyEngine::evaluate()`
- `risk_score` is logged in audit events

---

### UX-4008: Wire `evaluate_provider_access()` into Routing

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/routing/router.rs`
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

Call `evaluate_provider_access()` before selecting a provider:

```rust
// In routing:
let access = brainiak_policy::evaluate_provider_access(provider_id, &workspace_policy)?;
if access.denied {
    return Err(GatewayError::provider_denied(access.reason));
}
```

**Acceptance Criteria:**
- Provider allowlists are enforced at runtime
- Denied providers are never called
- Denial is logged in audit trail

---

## 4. Pipeline Step Mapping

| Step | Sprint 40 Status |
|------|:---:|
| 8. Policy precheck | ✅ **NEW** |

**Sprint 40 wires 1 more step — bringing total from 16 to 17 of 20.**

---

## 5. Acceptance Criteria

```
Unified PolicyEngine exists with all 6 decision variants.
Policy precheck runs before every provider call.
.env content is detected and redacted.
AES-256-GCM encryption replaces XOR placeholder.
PolicyAuditLogger persists to SQLite.
Risk scoring system works.
Provider allowlists are enforced at runtime.
All existing tests still pass.
Health check: 7/7 gates pass.
```
