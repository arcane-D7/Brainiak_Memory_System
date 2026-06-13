# Security Audit Report: Brainiak Memory System — Sprint 20 Post-Hardening Review

> **Audit Date:** 2026-06-13
> **Auditor:** SE: Security (OWASP/Zero Trust/LLM Security Specialist)
> **Scope:** Full Rust workspace (25+ crates) + React/Vite Dashboard + Tauri 2 Desktop App
> **Previous Audit:** audits/SECURITY-AUDIT.md (v0.3.0, 2026-06-12)
> **Sprint Under Review:** Sprint 20 (Security Hardening Phase 2)

---

## Executive Summary

This audit evaluates the Brainiak Memory System after Sprint 20 security hardening. Sprint 20 was designed to address five critical/high security findings. Security posture has improved materially but several Critical and High findings remain. The system is not production-ready for multi-user or network-exposed deployments, though acceptable for single-user local development.

| Category | Pre-Sprint 20 | Post-Sprint 20 | Delta |
|----------|---------------|----------------|-------|
| Critical Findings | 2 | 2 | No change |
| High Findings | 3 | 3 | 1 partially addressed |
| Medium Findings | 5 | 3 | 2 addressed |
| Low Findings | 5 | 5 | No change |

---

## Sprint 20 Ticket Verification

| Ticket | Status | Details |
|--------|--------|---------|
| SEC-2001 | ✅ Fixed | Path traversal via BrainiakError::PathTraversal with canonicalization |
| SEC-2002 | ⚠️ Partial | crypto.rs exists (AES-256-GCM + Argon2id) but NOT wired into production paths |
| SEC-2003 | ⚠️ Partial | PinningVerifier exists but is a stub — validates format only |
| SEC-2004 | ✅ Full | 9 regex patterns (email, SSN, CC, API keys, tokens) with tests |
| SEC-2005 | ⏸️ Deferred | r2d2_sqlite version conflict with rusqlite — Sprint 21 |

3 of 4 implemented tickets are "staged" — code exists but is not wired into production paths.

---

## Key Findings

### Critical
1. SHA-256 password hashing — brainiak-auth uses SHA-256 (fast, GPU-friendly) instead of Argon2id (memory-hard). Argon2id is imported but unused.
2. Backup metadata leaks — backup manifest contains plaintext file paths, sizes, and timestamps. Metadata is not encrypted.
3. backup_id path traversal — restore endpoint uses user-supplied backup_id in file path without sanitization.

### High
4. No provider audit log — LLM provider calls are not logged. No record of which provider was used, when, or for what purpose.
5. Unsafe test races — Integration tests use shared state without synchronization.

### Medium
6. Rate limiting bypass via header spoofing — X-Forwarded-For parsing trusts the last entry but doesn't validate IP format.
7. No CSRF protection — REST API has no CSRF tokens or SameSite cookie enforcement.
8. Secrets in environment — API key can be passed via BRAINIAK_API_KEY env var, visible in /proc.

---

## OWASP Top 10 Mapping

| Category | Findings | Severity |
|----------|----------|----------|
| A01: Broken Access Control | No per-user policy enforcement | HIGH |
| A02: Cryptographic Failures | SHA-256 hashing, staged AES-GCM | CRITICAL |
| A06: Vulnerable Components | r2d2 deferred, Python subprocess | HIGH |
| A07: Identification/Auth Failures | No MFA, no session timeout | MEDIUM |
| A08: Data Integrity Failures | No integrity checks on backups | MEDIUM |
| A10: SSRF | Model provider URLs not validated | MEDIUM |

---

## Recommendations

### P0 (Immediate)
1. Switch password hashing from SHA-256 to Argon2id
2. Wire AES-256-GCM encryption into API key storage path
3. Add backup_id sanitization in restore endpoint

### P1 (Sprint 21)
4. Implement r2d2 connection pool (SEC-2005)
5. Add provider audit logging
6. Add input validation for X-Forwarded-For

### P2 (Sprint 22)
7. Implement certificate pinning enforcement
8. Add CSRF protection
9. Add session timeout and MFA support

---

## Cross-Review

*This section reserved for other audit agents to append their security-specific findings and cross-references.*

### AI Architecture Cross-Review (by ai-architect) — 2026-06-13

#### Executive Summary
The Security Audit correctly identifies cryptographic failures (SHA-256, staged AES-GCM) and missing provider audit logs as critical. From an AI architecture perspective, three additional concerns are paramount: (1) the Python embedding subprocess is an injection vector, (2) the HNSW vector index stub lacks integrity validation, and (3) the MCP tool registry's `ToolMeta.name` mismatch means a malformed tool manifest could confuse AI clients. The Security Audit's OWASP mapping should explicitly include AI/LLM security categories.

#### AI-Specific Security Concerns

**1. Python Subprocess Embedding — Remote Code Execution via Crafted Input (Severity: CRITICAL)**
- The Security Audit flags "Python subprocess" under A06: Vulnerable Components. The AI architecture assessment reveals a more critical issue: the `LocalEmbeddingPipeline` in `brainiak-models/src/lib.rs:722–795` constructs a Python script via string formatting:
  ```rust
  let script = format!("...{input}...\n", input = escaped_text);
  ```
- If `escaped_text` (user-provided workspace content or task text) bypasses the escaping logic, arbitrary Python code can be injected into the subprocess. This is a **command injection vector** in the embedding pipeline.
- **AI-Specific Impact:** LLM-generated responses (via agent tools) could contain maliciously crafted content designed to trigger this injection and execute arbitrary Python on the user's machine.
- **Recommendation (Sprint 21):** Replace Python subprocess with `tract-onnx` (as already planned in TODO). As an interim mitigation, use `std::process::Command::stdout(Stdio::piped())` with a whitelist of allowed characters for the embedding input, and enforce a strict timeout (30s) with `tokio::time::timeout`.

**2. HNSW Vector Index — Data Integrity on Untrusted Persistence (Severity: MEDIUM-HIGH)**
- The Security Audit does not cover the vector index. The AI architecture audit notes that `VectorIndex` stores embeddings as BLOBs in SQLite and has planned HNSW graph persistence. When HNSW is implemented:
  - Graph files on disk could be tampered with by malware or a malicious workspace JSON import.
  - Loading a poisoned HNSW graph could cause out-of-bounds memory access or incorrect search results that leak data across workspace boundaries.
- **Recommendation:** The Security Audit's recommendation for backup integrity checks (P2) should extend to the vector index. Add a SHA-256 checksum of the HNSW graph file on disk, validated at load time. Rebuild from BLOBs if the checksum fails.

**3. MCP Tool Registry `ToolMeta.name` Mismatch — Manifest Injection Risk (Severity: MEDIUM)**
- The AI architecture audit found a bug where `ToolMeta.name` is set to `String::new()` instead of the actual tool name. The security implication: if an MCP client uses the `ToolMeta` object to validate tool identity, a crafted tool manifest could exploit this mismatch to masquerade as another tool. For example, a malicious tool registered as `"run_command"` with empty `meta.name` might be mapped to a different handler during dispatch.
- **Recommendation:** The Security Audit should verify that MCP tool names are validated during registration and that the `meta()` function sets `ToolMeta.name` correctly. This is a defense-in-depth control for tool identity.

**4. No Provider Audit Log — Prompt Injection Forensics Gap (Severity: HIGH)**
- The Security Audit correctly flags "No provider audit log" as a High finding. The AI-specific gap is that without provider audit logging, **prompt injection attacks cannot be forensically analyzed**. If an attacker crafts an MCP tool input that bypasses the system prompt and extracts sensitive data via the LLM provider, there is no record of:
  - Which provider received the malicious prompt
  - What tokens were returned
  - Whether the response contained sensitive data
- **Recommendation:** Extend the provider audit log to include the **full request payload** (system prompt + messages) and **response summary** (token count, finish reason, tool_calls if any). This is critical for post-incident analysis of prompt injection or jailbreak attempts. Store this in `brainiak-audit` under a new `AuditEventKind::LlmCall` with restricted read access (Admin only).

**5. Certificate Pinning Is Validated but Not Enforced — Man-in-the-Middle on LLM Providers (Severity: MEDIUM)**
- The Security Audit notes the PinningVerifier is a stub. From the AI architecture perspective, this means all LLM provider HTTPS traffic (OpenAI, Anthropic, etc.) relies solely on the system CA store. A compromised CA or corporate MITM proxy could intercept:
  - API keys sent in the `Authorization` header
  - Prompts containing sensitive source code
  - Responses containing model-generated code
- **Recommendation:** Prioritize certificate pinning enforcement higher for LLM providers than for general web endpoints. The `PinningVerifier` should be integrated with `reqwest`'s TLS connector specifically for `brainiak-models` provider connections. This is an AI-specific security control.

**6. `memory.rs` Secret Scrubbing — Incomplete PII Protection in AI Memory (Severity: MEDIUM)**
- The Security Audit praises the PII scanner but doesn't cover the memory tool's secret scrubbing. The AI architecture audit found that `record_memory_event_tool` uses a simple substring search that misses base64-encoded secrets and variable substitution. This means AI-generated memory events (e.g., from the Context Librarian agent) may store secrets in plaintext that the general PII scanner later misses.
- **Recommendation:** Replace the substring scrubber in `memory.rs` with a call to `brainiak_core::pii::scan_and_redact()`, ensuring memory events use the same rigorous PII pipeline as context packs.

**7. SHA-256 Password Hashing — API Key Storage Implication (Severity: CRITICAL → links to SEC-2002)**
- The Security Audit flags SHA-256 for password hashing. The AI-specific concern: the API key used by LLM providers is stored (or passed) in a way that could leak. The staged AES-256-GCM implementation in `crypto.rs` is not yet wired into production. Until it is, API keys may be stored in plaintext or weakly hashed in the SQLite `provider_configs` table.
- **Recommendation:** The P0 priority for Sprint 21 (wire AES-256-GCM) should explicitly include encrypting LLM provider API keys, not just user passwords.

#### OWASP LLM Security Mapping (Missing from Security Audit)

| OWASP LLM Top 10 | Brainiak Status | Risk |
|-------------------|-----------------|------|
| LLM01: Prompt Injection | Partial — tool input validation exists, but no prompt sandboxing | MEDIUM |
| LLM02: Insecure Output Handling | Partial — PII scanner catches some leaks | MEDIUM |
| LLM03: Training Data Poisoning | N/A — no local training | N/A |
| LLM04: Denial of Service via Model | Unmitigated — no rate limiting on provider calls | HIGH |
| LLM05: Supply Chain (Models/Tools) | Partial — certificate pinning is a stub | HIGH |
| LLM06: Sensitive Data Disclosure | Partial — PII scanner active, but memory scrubbing weak | HIGH |
| LLM07: Insecure Plugin Design | Unassessed — MCP tool permissions are policy-gated | MEDIUM |
| LLM08: Excessive Agency | Mitigated — `max_steps`, tool allow/deny lists | LOW |
| LLM09: Overreliance on LLM | N/A — human-in-the-loop not enforced | N/A |
| LLM10: Model Theft | N/A — no model serving | N/A |

#### Recommendations
1. **Replace Python subprocess embedding in Sprint 21** — highest AI-security priority. Even an interim `tract-onnx` integration with a small English-only model is safer than a subprocess injection vector.
2. **Add HNSW graph integrity checks** alongside the Security Audit's backup integrity P2 recommendation.
3. **Scope provider audit logging to include prompt/response hashes** for forensic analysis of prompt injection.
4. **Prioritize AES-GCM wiring for provider API keys specifically** — not just user passwords.
5. **Add LLM-specific rate limiting** per provider to prevent DoS via expensive model calls (e.g., cap total tokens/day or requests/hour per API key).
