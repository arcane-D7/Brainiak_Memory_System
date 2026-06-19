# Sprint 31: Local AI Gateway — Secret Firewall

> **Date:** 2026-06-19
> **Sprint:** 31
> **Theme:** Create secret scanner, placeholder vault, redaction, rehydration, and policy audit log
> **Duration:** 2 weeks
> **Dependencies:** Sprint 30 (Provider Adapters & Capabilities)
> **Status:** ✅ Complete
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P2 (§3.8, §3.9, §3.10, §3.11, §3.12)
> **Completed:** 2026-06-19 — 135 gateway tests + 17 storage tests passing, clippy clean, workspace compiles

---

## 1. Executive Summary

Sprint 31 creates the **secret firewall** — the security layer that ensures secrets, API keys, tokens, and private keys never leave the local environment. Every request is scanned, secrets are replaced with secure placeholders, and rehydration only happens locally in the final response under strict policy control.

**Goal:** Secrets never reach the provider. Placeholders are rehydrated safely only when policy permits.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Secret scanner detects API keys, tokens, private keys | 95%+ detection rate on test fixtures |
| G2 | Secure placeholder vault (memory-only) | Secrets stored in memory, never persisted |
| G3 | Request redaction (all surfaces) | No secret reaches provider |
| G4 | Safe rehydration in response | Placeholders rehydrated only when authorized |
| G5 | Policy audit log | All redaction/rehydration events logged |

---

## 3. Technical Specification

### GW-3101: Secret Scanner

**Priority:** P2 — HIGH
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/scanner.rs` — NEW

**Solution:** Detect:
- API keys (OpenAI, Anthropic, OpenRouter, Umans)
- GitHub tokens
- JWT
- Private keys (SSH, PGP)
- `.env` content
- Database URLs
- OAuth secrets
- Cloud credentials (AWS, GCP, Azure)
- Cookies/session tokens
- Passwords
- Supabase/Stripe/Vercel/Cloudflare keys

Implementation:
- Regex patterns for known formats
- Entropy detection for unknown secrets
- Provider-specific detectors
- Allowlist/false positive suppression
- File path context awareness
- Semantic labels (what type of secret)

**Acceptance:**
- [ ] Scanner detects all listed secret types
- [ ] Entropy detection catches unknown high-entropy strings
- [ ] Allowlist suppresses known false positives
- [ ] File path context improves detection accuracy
- [ ] Unit tests with real-world secret fixtures (redacted)

---

### GW-3102: Placeholder Vault

**Priority:** P2 — HIGH
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/vault.rs` — NEW

**Solution:** Use secure placeholders (NOT hash):
```txt<SECRET_REF:req_42:item_3>
```

Mapping (memory-only by default):
```txt
placeholder_id -> original_secret
scope -> request/session/project
policy -> rehydrate_allowed?
```

Storage options:
- `memory_only` — preferred for sensitive secrets
- `encrypted_sqlite` — optional, for session-scoped secrets
- `never_store` — for complete private keys

If fingerprinting is needed: `HMAC-SHA256(secret, local_machine_key)` — never SHA-256 pure.

**Acceptance:**
- [ ] Placeholders use `<SECRET_REF:req_id:item_id>` format
- [ ] Vault stores mappings in memory by default
- [ ] Encrypted SQLite option available for session scope
- [ ] Private keys never stored (never_store policy)
- [ ] HMAC fingerprinting (not plain hash) when needed
- [ ] Unit tests for vault operations

---

### GW-3103: Request Redaction

**Priority:** P2 — HIGH
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/redactor.rs` — NEW

**Solution:** Redact secrets from all request surfaces:
- User messages
- System messages
- Injected context
- File snippets
- Terminal output
- Tool arguments
- Tool results
- Conversation history

Flow:
```txt
scan request -> detect secrets -> replace with placeholders -> store in vault -> forward redacted request
```

**Acceptance:**
- [ ] All request surfaces scanned and redacted
- [ ] Secrets replaced with secure placeholders
- [ ] Original secrets stored in vault (memory-only)
- [ ] Redacted request forwarded to provider
- [ ] No secret appears in logs or telemetry
- [ ] Unit tests for each surface type

---

### GW-3104: Safe Rehydration

**Priority:** P2 — HIGH
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/rehydrator.rs` — NEW

**Solution:** Never do blind global replace. Rules:
1. Only rehydrate placeholders that existed in the original sanitized prompt
2. Only rehydrate if policy permits
3. Only rehydrate in the final local response
4. Never send rehydrated secret to provider
5. Never save rehydrated secret in telemetry raw

**Risk mitigation** (model invents `<SECRET_REF:github_token>`):
- Placeholder must exist in `request_secret_map`
- Placeholder must match exact generated ID
- Placeholder must be authorized for response rehydration

**Acceptance:**
- [ ] Only original placeholders rehydrated (not model-invented ones)
- [ ] Policy check before rehydration
- [ ] Rehydrated content only in local response (not sent to provider)
- [ ] Telemetry stores placeholder IDs, not rehydrated secrets
- [ ] Unit tests for rehydration safety checks

---

### GW-3105: Policy Audit Log

**Priority:** P2 — HIGH
**Story Points:** 3
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/security/audit.rs` — NEW
- `crates/brainiak-storage/src/lib.rs` — add `policy_audit_log` table

**Solution:** Store locally:
```txt
request_id
timestamp
workspace_id
provider
model
secrets_detected
secrets_redacted
pii_detected
blocked_items
rehydrated_items
policy_decision
reason
```

Never store the secret in clear text by default.

**Acceptance:**
- [ ] Audit log table created in SQLite
- [ ] Every redaction/rehydration event logged
- [ ] Secrets never stored in clear text
- [ ] Log queryable by request_id, workspace, date
- [ ] Unit tests for audit logging

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/security/scanner.rs` | NEW — secret scanner |
| `crates/brainiak-gateway/src/security/vault.rs` | NEW — placeholder vault |
| `crates/brainiak-gateway/src/security/redactor.rs` | NEW — request redaction |
| `crates/brainiak-gateway/src/security/rehydrator.rs` | NEW — safe rehydration |
| `crates/brainiak-gateway/src/security/audit.rs` | NEW — policy audit log |
| `crates/brainiak-gateway/src/security/mod.rs` | NEW — security module |
| `crates/brainiak-storage/src/lib.rs` | Add policy_audit_log table |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3101: Secret scanner | 8 | Backend |
| GW-3102: Placeholder vault | 5 | Backend |
| GW-3103: Request redaction | 5 | Backend |
| GW-3104: Safe rehydration | 5 | Backend |
| GW-3105: Policy audit log | 3 | Backend |
| **Total** | **26** | — |

## 6. Expected Outcome

```txt
Secrets never leave the local environment.
Placeholders are rehydrated safely only when permitted.
All redaction events are audited.
```
