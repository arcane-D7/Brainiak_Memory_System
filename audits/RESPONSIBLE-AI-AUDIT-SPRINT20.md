# Responsible AI Audit — Brainiak Memory System (Sprint 20)

**Auditor:** SE: Responsible AI  
**Date:** 2026-06-13  
**Project:** Brainiak Memory System  
**Version Audited:** Current `main` (Sprint 20)  
**Audit Scope:** All crates, Dashboard frontend (React 19 + Vite 7), Tauri v2 desktop app, CLI, policy engine, retrieval pipeline, telemetry, and documentation  
**Methodology:** Static code analysis, differential review against Sprint 18 audit, WCAG 2.1 AA heuristic review, GDPR/EU AI Act compliance mapping, bias & fairness assessment

---

## Executive Summary

Brainiak Memory System is a local-first AI memory and context-management platform built in Rust (25 crates) and React 19 (dashboard). It provides workspace isolation, multi-tenant project support, semantic search (BM25 + cosine similarity), a lexical intent classifier (`brainiak-bitnet`), managed AI agents with seven subagent blueprints, and an MCP server with 31+ tools. This Sprint 20 audit follows the Sprint 18 baseline (`audits/RESPONSIBLE-AI-AUDIT.md`) and evaluates progress across eight Responsible AI dimensions: bias, fairness, transparency, privacy, accessibility, inclusivity, human oversight, and environmental impact.

**Overall Risk Rating: MEDIUM** (improved from Sprint 18's MEDIUM-HIGH)

The system demonstrates continued strong privacy-by-design principles (local-first, workspace isolation, sensitive path protection) and a maturing policy engine with automated suggestion heuristics. Sprint 20 delivered meaningful improvements: **multilingual stop-word support** (Portuguese, Spanish, French, CJK), **content-level PII scanning and redaction** in the context-pack pipeline, **Platt-scaled confidence calibration** for the intent classifier, and **embedding cache TTL/cleanup**. However, significant gaps remain in **Dashboard accessibility** (unchanged from Sprint 18), **human-in-the-loop enforcement** for agent write operations, **telemetry consent**, and **non-English classifier support**.

---

## 1. Bias Assessment

### 1.1 Embedding & Search Bias — IMPROVED

**Status vs Sprint 18:** The Sprint 18 audit identified English-only stop words as a HIGH severity linguistic bias. In Sprint 20, `brainiak-search::tokenize` was upgraded with `whatlang`-based language detection and locale-aware stop-word tables for **Portuguese (PT), Spanish (ES), French (FR), and CJK (Chinese, Japanese, Korean)**. This is a **positive step** that reduces BM25 scoring bias for non-English queries.

**Remaining Concerns:**
- The classifier (`brainiak-bitnet`) still uses **only English keywords** — non-English task descriptions continue to misclassify or fall back to `"implementation"`.
- No **fairness test suite** exists to verify equivalent retrieval quality across languages.
- The `VectorIndex::search` still performs a full O(N) cosine scan with no fairness-aware reranking.

**Code Reference:**
- `crates/brainiak-search/src/lib.rs` lines ~206–268: `tokenize()` with `whatlang` detection and multi-language `stop_words` module.

**Severity:** MEDIUM — linguistic bias mitigated in search but not in classification.

### 1.2 Classifier Bias (BitNet / LexicalIntentClassifier) — PARTIALLY IMPROVED

**Status vs Sprint 18:** Sprint 20 renamed `BitNetInference` to `LexicalIntentClassifier` with a backward-compatible type alias, addressing the **transparency gap** identified in Sprint 18 (users believing a neural model was active when it was heuristic-only). Platt scaling was added (`PLATT_A=1.2`, `PLATT_B=-0.3`) to calibrate raw confidence scores into `[0, 0.98]` sigmoid outputs.

**Remaining Concerns:**
- The confidence calibration uses **fixed synthetic parameters** with no evidence of fitting on real labeled data. The comment claims "fitted on a synthetic 2,000-task corpus" but no corpus or validation metrics are present in the repo.
- Still **Anglocentric:** `classify_task_keywords` matches only English terms (`"fix"`, `"bug"`, `"crash"`, `"optimize"`, `"refactor"`).
- No **counterfactual testing** or **demographic fairness tests** exist.
- The `summary` field remains static (`"bitnet classified task as {intent}"`) with no feature attribution.

**Code Reference:**
- `crates/brainiak-bitnet/src/lib.rs`: `LexicalIntentClassifier`, `platt_scale()`, `classify_task_keywords()`.

**Severity:** MEDIUM — transparency improved but multilingual bias persists.

### 1.3 Retrieval Bias — UNCHANGED

**Finding:** `brainiak-retrieval::hybrid_rank` still combines BM25, symbol proximity, and git recency with a flat `+2.0` recency bonus and no de-biasing mechanism. No diversity-aware reranking or author-distribution quotas exist.

**Code Reference:**
- `crates/brainiak-retrieval/src/lib.rs`: `hybrid_rank()` and `enforce_budget_with_greedy_drop()`.

**Severity:** MEDIUM — no change from Sprint 18.

---

## 2. Fairness Assessment

### 2.1 User Group Fairness — UNCHANGED

**Finding:** The `TrustLevel` enum (`Unknown`, `ReadOnly`, `Trusted`, `Admin`) remains **declared but not enforced** anywhere in the policy engine or agent pipeline. `WorkspacePolicy` stores no per-user rules. `ManagedAgentProfile::default()` sets `require_policy_approval: true`, but the agent runtime never surfaces the `Ask` decision to users — it silently denies and aborts.

**Code Reference:**
- `crates/brainiak-policy/src/lib.rs`: `TrustLevel` enum.
- `crates/brainiak-agents/src/lib.rs`: `run_managed_agent()` — policy_denied sets `json!({"error": ...})` without user escalation.

**Severity:** MEDIUM — acceptable for single-user; unacceptable for multi-user without supplemental controls.

### 2.2 Workspace Fairness — UNCHANGED

**Finding:** `ContextBudget` defaults remain global (12,000 tokens, 8 files, 80 lines). `POLICY_RESERVE` is still hardcoded at 500 tokens with no per-workspace configurability.

**Severity:** LOW — budgets are configurable via API.

---

## 3. Transparency & Explainability

### 3.1 Classifier Explainability — PARTIALLY IMPROVED

**Status:** The rename to `LexicalIntentClassifier` and Platt scaling improve transparency by making the heuristic nature explicit. However:
- **No feature attribution:** Still no `reasoning` field showing which keywords triggered the decision.
- **No Dashboard explainability UI:** The Context Pack page displays `confidence %` but not which terms matched or how the score was derived.
- **Confidence is black-box to users:** `platt_scale` parameters are undocumented beyond a code comment.

**Code Reference:**
- `crates/brainiak-bitnet/src/lib.rs` — `LexicalIntentClassifier`.
- `apps/dashboard/src/pages/ContextPackPage.tsx` — displays `result.confidence` as percentage only.

**Severity:** MEDIUM.

### 3.2 Retrieval Explainability — SLIGHTLY IMPROVED

**Status:** `RankedFile::reasons` still provides per-file signals (`"bm25(1.23)"`, `"symbol match"`, `"recent git change"`), which is positive. The `ContextPack` struct now includes `budget_enforced`, `tokens_dropped`, and `effective_budget` fields.

**Gap:** The Dashboard's `ContextPackPage` displays the redacted badge and file count but:
- **Does NOT show `tokens_dropped`** or **which files were removed by greedy_drop**.
- **Does NOT show `pii_scan_results`** — even though the struct carries a `Vec<PiiMatch>`, the Dashboard never renders the PII scan findings. Users do not know when PII was detected and redacted.

**Code Reference:**
- `crates/brainiak-core/src/lib.rs`: `ContextPack` fields `budget_enforced`, `tokens_dropped`, `effective_budget`, `pii_scan_results`.
- `apps/dashboard/src/pages/ContextPackPage.tsx`: renders `result.redacted` but not PII details.

**Severity:** MEDIUM — data exists but is not exposed to users.

### 3.3 Agent Decision Transparency — UNCHANGED

**Finding:** Managed agents (`brainiak-agents`) run autonomous tool chains up to `max_steps` (default 10). The `AgentRunResult` captures step-by-step `tool_called` and `tool_result`, but:
- **No plan disclosure** before execution.
- **No mandatory human-in-the-loop** for `write_file` or `run_task`. The `PolicyDecisionKind::Ask` variant exists in `brainiak-core`, but the agent pipeline only emits `json!({"error": ...})` upon policy denial without presenting an approval dialog.

**Code Reference:**
- `crates/brainiak-agents/src/lib.rs`: `run_managed_agent()` — `policy_denied` block.
- `crates/brainiak-core/src/lib.rs`: `PolicyDecisionKind::Ask` enum variant.

**Severity:** HIGH — autonomous agent operations lack mandatory approval gating.

---

## 4. Privacy & Data Protection

### 4.1 PII Handling — SIGNIFICANTLY IMPROVED

**Status vs Sprint 18:** Sprint 18 found PII scanning "declared but implementation sparse." Sprint 20 now has **two active PII pipelines**:

1. **`brainiak-core/src/pii.rs`**: Regex-based scanner for emails, SSNs, credit cards, OpenAI keys, GitHub/GitLab PATs, Slack tokens, AWS keys, and US phone numbers, with full `redact()` support and unit tests.
2. **`brainiak-retrieval/src/lib.rs`**: `scan_content_for_pii()` — scans snippet content during context-pack preparation and replaces matches with `[REDACTED_PII]`.

**The context-pack pipeline now actively scans and redacts PII** before returning snippets:

```rust
// crates/brainiak-mcp/src/tools/context.rs
let scan = scan_content_for_pii(&s.content);
let content = if let Some(ref redacted) = scan.redacted_content {
    pii_scan_results.extend(scan.found_pii);
    redacted.clone()
} else { s.content.clone() };
```

**Remaining Gaps:**
- `ContextPack.pii_scan_results` is populated but **never rendered in the Dashboard**.
- Email regex `[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}` may miss internationalized domain names with non-ASCII characters.
- No PII scanning is applied to **conversation imports** before storage.

**Code Reference:**
- `crates/brainiak-core/src/pii.rs`: Full scanner + `redact()`.
- `crates/brainiak-retrieval/src/lib.rs`: `scan_content_for_pii()` ~lines 211–268.
- `crates/brainiak-mcp/src/tools/context.rs`: Active PII integration at lines 81–95.

**Severity:** LOW — PII scanning is now operational; minor gaps in UI exposure and conversation coverage.

### 4.2 Data Minimization (GDPR Article 5(1)(c)) — PARTIALLY IMPROVED

**Status:** `EmbeddingCache` in `brainiak-memory` now supports **TTL-based expiration** (`DEFAULT_EMBEDDING_TTL_SECS = 24 hours`) and `cleanup_expired()` purges stale entries from SQLite. This is the first retention policy in the system.

**Remaining Gaps:**
- `ConversationMessage`, `Episode`, and `SemanticFact` still have **no retention or expiration fields**.
- No automatic purge for old conversations, memory episodes, or facts.
- Embeddings for deleted files are **not cleaned up** from the vector index.

**Code Reference:**
- `crates/brainiak-memory/src/lib.rs`: `EmbeddingCache` TTL logic.

**Severity:** MEDIUM — local-first mitigates cloud leakage, but long-term retention without user control still violates data-minimization.

### 4.3 Consent & Purpose Limitation (GDPR Article 6) — UNCHANGED

**Finding:**
- **No consent capture for conversation imports:** `detect_sources()` auto-detects VS Code, Claude Code, Cursor, etc. and imports without per-source opt-in.
- **No privacy notice UI anywhere in the Dashboard.** Users are never informed about what data is collected, stored, or under what terms.
- `require_context_preview` remains **opt-in** (default `false`).
- **No per-provider consent record:** If provider failover occurs, there is no mechanism to re-check consent for the fallback provider.

**Code Reference:**
- `crates/brainiak-policy/src/lib.rs`: `require_context_preview: false` in default policy.
- `apps/dashboard/src/pages/SettingsPage.tsx`: No privacy notice or consent management UI.

**Severity:** HIGH — GDPR Art. 13/14 (information to data subjects) is unmet.

### 4.4 Telemetry — NEW CONCERN

**Finding:** `brainiak-telemetry` records session-level events (`ToolCall`, `LlmCall`, `PolicyDecision`, `ContextPackPrepared`, `Error`) in-memory. The crate supports flushing to disk (`drain_events()`) but:
- There is **no opt-in/opt-out mechanism** for telemetry collection.
- `TelemetrySession` auto-generates a UUID on creation with no user awareness.
- There is **no privacy policy or notice** explaining what is collected.

**Code Reference:**
- `crates/brainiak-telemetry/src/lib.rs`: `TelemetrySession`, `EventKind`.

**Severity:** MEDIUM — telemetry is in-memory and local, but lacks consent infrastructure.

---

## 5. Accessibility Assessment (WCAG 2.1 AA)

### 5.1 Keyboard Accessibility (WCAG 2.1.1) — UNCHANGED

**Findings:**
- **GlobalSearch dropdown results** are still rendered as `<div>` elements with **no `tabIndex`**, **no `role="listbox"`**, and **no arrow-key handlers**.
- **`.nav-item`, `.btn`, `.btn-ghost`, `.btn-danger`** still have **no `:focus-visible` styles** beyond the base `.field:focus` rule.
- `MemoryBrowserPage` episodes use `<button>` (good) but expand/collapse is mouse-first.

**Severity:** HIGH — no Sprint 20 changes to address Sprint 18 findings.

### 5.2 Screen Reader Support (WCAG 1.3.1, 4.1.2) — UNCHANGED

**Findings:**
- **No `aria-live` regions:** Toast messages (`keySaved`, `settingsSaved`, `recMsg`) still appear without screen reader announcement.
- **`Sidebar.tsx` workspace selector** still has no `aria-label`.
- **`SettingsPage.tsx` inputs** (password, terminal app) still use `placeholder` without `<label>` or `aria-label`.
- **Emoji used as sole indicators** in `AuditPage.tsx` (`"✓"`, `"✗"`, `"🩺"`, `"🔍"`, `"⟳"`) without `role="img"` or `aria-label`.
- `Graph3D.tsx` remains fully inaccessible (`role="presentation"`, `tabIndex={-1}`).

**Severity:** HIGH — no improvement since Sprint 18.

### 5.3 Color & Contrast (WCAG 1.4.3, 1.4.1) — UNCHANGED

**Findings:**
- `--t3` (`oklch(42% 0.007 210)`) on `--bg` (`oklch(11% 0.008 210)`) still yields ~3.5:1, **failing WCAG AA** for normal text.
- Color-only status indicators (`dot-g` vs `dot-r`) in `Sidebar.tsx` still lack adjacent text redundancy for colorblind users.
- The `Bdg` (badge) component uses color-only distinction with no icon or text alternative for screen readers.

**Severity:** MEDIUM-HIGH — unchanged from Sprint 18.

### 5.4 Motion & Animation (WCAG 2.3.3) — UNCHANGED

**Finding:** `pulse-glow`, `fadein`, and `fadeSlideUp` CSS animations still run **unconditionally** with no `@media (prefers-reduced-motion)` support.

**Code Reference:**
- `apps/dashboard/src/main.tsx`: Keyframe animations (unchanged).

**Severity:** MEDIUM — affects users with vestibular disorders.

---

## 6. Safety & Guardrails

### 6.1 Tool Restrictions

**Strengths:**
- `evaluate_tool()` enforces explicit tool allow/deny lists, cross-workspace memory blocking, and unknown-tool rejection.
- `evaluate_file_access()` blocks sensitive paths (`.env`, `.ssh`, `.aws`, `id_rsa`, `secrets`) and enforces workspace-root confinement via `canonicalize_best_effort`.
- Agent blueprints in `brainiak-subagents` deny `write_file` and `run_task` by default for read-only agents (Context Librarian, Patch Reviewer, Error Log Summarizer).

**Gaps:**
- `SafeCoder` blueprint's system prompt says "Never delete files" but there is **no runtime enforcement** beyond policy evaluation.
- `evaluate_task` still uses **default-allow** for all tasks not on the deny list.

**Code Reference:**
- `crates/brainiak-policy/src/lib.rs`: `evaluate_tool()`, `evaluate_file_access()`, `evaluate_task()`.
- `crates/brainiak-subagents/src/lib.rs`: Blueprint tool deny lists.

### 6.2 Path Sandboxing

**Strength:** The `allowed_roots` policy field, combined with `canonicalize_best_effort`, provides effective sandboxing. All `absolute_denies` include common credential/secret patterns.

**Severity:** LOW — robust path protections.

---

## 7. Human Oversight

### 7.1 Agent Approval Gating — UNCHANGED / GAP PERSISTING

**Finding:** Despite the presence of `PolicyDecisionKind::Ask` in `brainiak-core`, the actual agent execution loop in `brainiak-agents` never uses it. When a tool is denied by policy, the agent:
1. Sets `policy_denied = true`
2. Returns `json!({ "error": "policy denied tool '...'" })` to the LLM
3. **Never surfaces the decision to the user for override**

This means even when `ManagedAgentProfile::require_policy_approval` is `true`, the user has no opportunity to approve a denied tool call.

**Recommendation:** Implement an approval queue in the Dashboard that intercepts `PolicyDecisionKind::Ask` and pauses the agent pending user confirmation.

**Code Reference:**
- `crates/brainiak-agents/src/lib.rs`: `run_managed_agent()` step loop.
- `crates/brainiak-core/src/lib.rs`: `PolicyDecisionKind::Ask` exists but is unused.

**Severity:** HIGH — autonomy without override is a significant safety gap.

### 7.2 Audit Trail — OPERATIONAL

**Strength:** `brainiak-audit` provides both flat-file and SQLite backends. Every policy decision is logged with `event_type`, `workspace_id`, `detail`, `actor`, `decision`, and `created_at`. The CLI provides `brainiak audit list` and `brainiak security audit` aliases. The Dashboard `AuditPage` displays events and includes a "System Doctor" diagnostics runner.

**Code Reference:**
- `crates/brainiak-audit/src/lib.rs`: `AuditEvent`, `append_event_db()`.
- `crates/brainiak-policy/src/lib.rs`: `suggest_policy_updates()` analyzes audit history.
- `apps/dashboard/src/pages/AuditPage.tsx`: Event listing and doctor UI.

**Severity:** LOW — audit trail is comprehensive.

---

## 8. Data Governance

### 8.1 Data Deletion

**Strength:** `delete_workspace` API exists and is tested. The CLI supports `brainiak workspace delete --id <id> --force`.

**Gap:** There is **no per-record deletion** for episodes, facts, or conversations. Users must destroy entire workspaces to remove individual records.

**Code Reference:**
- `crates/brainiak-api/src/lib.rs`: `delete_workspace()`.
- `apps/cli/src/main.rs`: `WorkspaceCommands::Delete`.

**Severity:** MEDIUM — per-record deletion is missing.

### 8.2 Retention Policies

**Finding:** Only `EmbeddingCache` has TTL-based expiration. All other data types (episodes, facts, conversations, events) are retained indefinitely.

**Severity:** MEDIUM.

---

## 9. Inclusivity Assessment

### 9.1 Language & Localization — SLIGHTLY IMPROVED

**Progress:**
- `brainiak-search::tokenize` now detects language and applies PT/ES/FR/CJK stop words.

**Persistent Gaps:**
- The **Dashboard has no i18n framework** — all UI strings remain hardcoded English.
- The **classifier is English-only** — task descriptions in other languages misclassify.
- `whatlang` requires ≥10 characters for reliable detection; very short queries default to English stop words.
- No **Arabic, Hindi, Russian, or German** stop-word support.

**Severity:** MEDIUM-HIGH — search bias reduced, but UI and classifier remain Anglocentric.

### 9.2 Cognitive Accessibility — UNCHANGED

**Finding:** No "simple view" mode exists. The Dashboard continues to present dense technical metadata (`sys.01` prefixes, monospace fonts, low-contrast `--t3` text) that may overwhelm neurodivergent users.

**Severity:** MEDIUM.

---

## 10. Environmental Impact

### 10.1 Energy Efficiency

**Finding:** No explicit energy-efficiency measures exist. Concerns:
- `VectorIndex::search` performs a **full O(N) cosine scan** — CPU-intensive for large workspaces.
- The `pulse-glow` CSS animation runs continuously in the Dashboard (GPU/CPU use).
- No battery-awareness or background-throttling controls.
- Embedding cache TTL (24h) helps by reducing redundant remote API calls, which indirectly saves energy.

**Severity:** LOW — acceptable for a developer tool, but should be documented.

---

## 11. Findings & Recommendations

| ID | Finding | Priority | Recommendation | Sprint Target |
|----|---------|----------|----------------|---------------|
| RAI-020-001 | Dashboard PII scan results never displayed to users | HIGH | Render `pii_scan_results` in `ContextPackPage.tsx` with expandable PII audit panel | Sprint 21 |
| RAI-020-002 | No privacy notice or consent UI in Dashboard | HIGH | Add privacy notice banner and consent management settings page | Sprint 21 |
| RAI-020-003 | Human-in-the-loop `Ask` decision never surfaced | HIGH | Implement approval queue in Dashboard; pause agent on `PolicyDecisionKind::Ask` | Sprint 22 |
| RAI-020-004 | Keyboard navigation broken in GlobalSearch dropdown | HIGH | Add `tabIndex`, `role="listbox"`, arrow-key handlers to search results | Sprint 21 |
| RAI-020-005 | `--t3` text contrast fails WCAG AA on `--bg` | HIGH | Lighten `--t3` to `oklch(55% 0.007 210)` in dark theme | Sprint 21 |
| RAI-020-006 | No `prefers-reduced-motion` support | MEDIUM | Wrap animations in `@media (prefers-reduced-motion: no-preference)` | Sprint 21 |
| RAI-020-007 | Classifier still English-only | MEDIUM | Add multilingual keyword mappings (PT, ES, FR, DE) to `classify_task_keywords` | Sprint 21 |
| RAI-020-008 | No per-record deletion (episodes, facts, conversations) | MEDIUM | Add DELETE endpoints and Dashboard UI for individual memory records | Sprint 22 |
| RAI-020-009 | Telemetry lacks opt-in/opt-out | MEDIUM | Add telemetry consent toggle in SettingsPage; disable collection when opted out | Sprint 21 |
| RAI-020-010 | No `aria-live` for toast/loading states | MEDIUM | Add `<div aria-live="polite">` container in `App.tsx`; use `role="status"` for spinners | Sprint 21 |
| RAI-020-011 | `Bdg` component is color-only for screen readers | MEDIUM | Add icon or text prefix to badges; include `aria-label` describing meaning | Sprint 21 |
| RAI-020-012 | `BudgetEnforcementResult` (dropped files) not exposed in Dashboard | MEDIUM | Add "Budget Enforcement" section to `ContextPackPage` showing `tokens_dropped` and removed files | Sprint 21 |
| RAI-020-013 | No i18n framework in Dashboard | MEDIUM | Adopt `react-i18next`; extract UI strings to translation files | Sprint 22 |
| RAI-020-014 | Email PII regex misses internationalized domains | LOW | Extend email regex to support Unicode domain names (e.g., `xn--` or UTF-8) | Sprint 22 |
| RAI-020-015 | No "simple mode" for cognitive accessibility | LOW | Add view-mode toggle (simple / advanced) to Dashboard with reduced metadata | Sprint 22 |

---

## 12. Sprint 20 Progress vs Sprint 18 Recommendations

| Sprint 18 Rec | Status in Sprint 20 | Evidence |
|---------------|---------------------|----------|
| RAI-001: Locale-aware stop words | **RESOLVED** | `brainiak-search/src/lib.rs` now has PT/ES/FR/CJK stop-word tables via `whatlang` |
| RAI-002: BitNet rename + calibration | **PARTIAL** | Renamed to `LexicalIntentClassifier`; Platt scaling added but still heuristic-only |
| RAI-003: PII scanner implementation | **RESOLVED** | `brainiak-core/src/pii.rs` + `scan_content_for_pii()` active in context-pack pipeline |
| RAI-004: Keyboard navigation | **UNRESOLVED** | No changes to `GlobalSearch.tsx` |
| RAI-005: Missing labels | **UNRESOLVED** | `Sidebar.tsx` and `SettingsPage.tsx` unchanged |
| RAI-006: Contrast fix | **UNRESOLVED** | `--t3` value unchanged |
| RAI-007: `prefers-reduced-motion` | **UNRESOLVED** | No media query added |
| RAI-008: Explainability UI | **PARTIAL** | `BudgetEnforcementResult` fields added but not rendered |
| RAI-009: Retention policies | **PARTIAL** | `EmbeddingCache` TTL added; no general retention for episodes/facts |
| RAI-010: `aria-live` | **UNRESOLVED** | No live regions added |
| RAI-011: `Graph3D` accessibility | **UNRESOLVED** | Still `role="presentation"` |
| RAI-012: i18n framework | **UNRESOLVED** | No `react-i18next` adoption |
| RAI-013: Human-in-the-loop for write_file | **UNRESOLVED** | `PolicyDecisionKind::Ask` still unused in agent loop |
| RAI-014: Workspace selector label | **UNRESOLVED** | No `aria-label` added |
| RAI-015: Emoji accessibility | **UNRESOLVED** | `AuditPage.tsx` still uses raw emoji |

---

## 13. Compliance Mapping

### GDPR Articles

| Article | Requirement | Sprint 20 Status |
|---------|-------------|-----------------|
| Art. 5(1)(a) — Lawfulness, fairness, transparency | Processing must be lawful and transparent | ⚠️ Partial — PII scanning active but no explainability UI |
| Art. 5(1)(c) — Data minimization | Collect only necessary data | ⚠️ Partial — EmbeddingCache TTL added; episodes/facts still indefinite |
| Art. 5(1)(d) — Accuracy | Ensure data accuracy | ✅ OK — Manual edit via API |
| Art. 13/14 — Information to data subjects | Notify users of processing | ❌ Gap — No privacy notice UI |
| Art. 15 — Right of access | Users can access their data | ✅ OK — SQLite locally inspectable, Dashboard browseable |
| Art. 17 — Right to erasure | Users can delete data | ⚠️ Partial — Workspace deletion exists; per-record deletion missing |
| Art. 22 — Automated decision-making | Rights regarding profiling | ⚠️ Partial — No opt-out for intent classification; no human override |
| Art. 25 — Data protection by design | Built-in privacy controls | ✅ OK — Local-first, policy engine, sensitive path blocking |
| Art. 32 — Security of processing | Encryption, resilience | ✅ OK — AES-256-GCM backups, constant-time auth, TLS pinning |

### EU AI Act (Provisional)

| Obligation | Applicability | Sprint 20 Status |
|------------|--------------|-----------------|
| Art. 10 — Data governance | Training data quality | N/A — uses remote provider models; no local training |
| Art. 13 — Transparency | Users informed they interact with AI | ⚠️ Partial — Agents operate without "AI is acting" disclosure |
| Art. 14 — Human oversight | Effective oversight mechanisms | ❌ Gap — `Ask` decision exists but never surfaced to users |
| Art. 15 — Accuracy, robustness, cybersecurity | System resilience | ✅ OK — Rate limiting, auth, input validation |
| Annex III — High-risk systems | Critical infrastructure | N/A — Brainiak is a dev tool, not high-risk per Annex III |

---

## 14. Conclusion

Brainiak Memory System has made **measurable progress** on Responsible AI in Sprint 20, particularly in **PII scanning/redaction**, **multilingual search tokenization**, and **classifier transparency** (rename + Platt scaling). These represent genuine improvements that reduce privacy risk and linguistic bias in the retrieval pipeline.

However, the **Dashboard accessibility deficit** remains entirely unaddressed, and the **human-in-the-loop gap** for agent operations — the most critical safety control — has not progressed. Without a user-facing approval mechanism for `PolicyDecisionKind::Ask`, the system continues to allow autonomous agents to operate without meaningful human oversight on potentially destructive tools.

### Responsible AI Strengths
1. **Privacy by Design:** Local-first, no cloud by default, workspace-scoped API keys, sensitive path protection, active PII redaction in context packs.
2. **Policy Engine Maturity:** Granular allow/deny lists, automated suggestion heuristics based on audit history, explicit cross-workspace blocking.
3. **Audit Trail:** Every policy decision is logged in SQLite; suggestion engine analyzes patterns to recommend safer policies.
4. **PII Protection (New in Sprint 20):** Both regex scanner and content-level snippet scanning now operational with `REDACTED_PII` substitution.
5. **Multilingual Search (New in Sprint 20):** `whatlang`-based language detection with PT/ES/FR/CJK stop-word support.

### Critical Weaknesses
1. **Accessibility Chasm:** The Dashboard has received zero WCAG remediation since Sprint 18. Keyboard traps, missing ARIA, color-only indicators, and motion sensitivity remain unaddressed.
2. **Missing Human Override:** `PolicyDecisionKind::Ask` exists but is dead code in the agent loop. Users cannot approve denied agent actions.
3. **No Privacy Notice:** No GDPR Art. 13/14 compliance. Users are never informed about what data is collected or why.
4. **English-Only Classifier:** Despite search improvements, task classification remains Anglocentric.
5. **Unbounded Data Retention:** Episodes, facts, conversations, and events have no TTL or automatic deletion.

### Required Actions Before Production
- [ ] Render PII scan results in the Dashboard's Context Pack page (`RAI-020-001`).
- [ ] Add privacy notice and consent UI to the Dashboard (`RAI-020-002`).
- [ ] Implement human-in-the-loop approval queue for agent tool denials (`RAI-020-003`).
- [ ] Fix GlobalSearch keyboard accessibility (`RAI-020-004`).
- [ ] Lighten `--t3` to meet WCAG AA contrast (`RAI-020-005`).
- [ ] Respect `prefers-reduced-motion` (`RAI-020-006`).
- [ ] Add multilingual keywords to the intent classifier (`RAI-020-007`).

**If it doesn't work for everyone, it's not done.**

### AI Architecture Cross-Review (by ai-architect) — 2026-06-13

#### Executive Summary
The Responsible AI audit correctly flags the human-in-the-loop gap, accessibility deficit, and English-only classifier as critical issues. From the AI architecture perspective, these are symptoms of deeper pipeline design gaps: the agent loop has no mechanism to suspend for human approval, the Dashboard's missing ARIA prevents screen-reader users from interacting with AI-powered features, and the `LexicalIntentClassifier` architecture makes multilingual extension unnecessarily difficult. The cross-review suggests structural fixes that align with Vercel AI SDK v6 Agent patterns.

#### AI Pipeline Implications

**1. `PolicyDecisionKind::Ask` Never Surfaced — Agent Loop Architecture (Severity: HIGH)**
- The Responsible AI audit correctly identifies this as a safety gap. The root cause is architectural: `run_managed_agent()` in `brainiak-agents/src/lib.rs` uses a **synchronous step loop** with no suspension primitive. When policy denies a tool, the code sets `policy_denied = true` and returns a JSON error to the LLM — it cannot "pause" and wait for an external event (user approval).
- To implement human-in-the-loop, the agent loop needs to be restructured:
  1. When `evaluate_tool()` returns `PolicyDecisionKind::Ask`, serialize the agent state (current messages, step count, tool call ID) to a queue table in SQLite.
  2. Return a `"requires_approval"` status to the caller (Dashboard or MCP client).
  3. The Dashboard receives this status via polling or SSE, renders an approval dialog.
  4. On user action, the Dashboard writes `"approved"` or `"denied"` back to the queue.
  5. A background worker (or the next poll) resumes the agent loop with the stored state.
- **Recommendation for Sprint 22:** Model this after Vercel Workflow DevKit's `DurableAgent` — use `Workflow.run()` to make the agent loop durable, with `step_name` tracking for idempotency. For non-Workflow projects, implement a `mpsc::channel` or SQLite-backed queue for approval events.

**2. Dashboard Accessibility Blocks AI Feature Access (Severity: HIGH)**
- The RAI audit flags keyboard and screen-reader issues. The AI-specific concern: AI-powered features like `ContextPackPage` (context pack generation), `ConversationsPage` (AI chat), and `SubagentsPage` (managed agents) are entirely inaccessible to users relying on assistive technology. These are not passive content pages — they are **interactive AI interfaces** that require keyboard navigation and ARIA live regions to convey streaming LLM responses and tool-call states.
- **Specific gaps:**
  - `GlobalSearch` keyboard trap prevents assistive-tech users from searching AI memory.
  - No `aria-live` means screen-reader users don't hear LLM response streaming.
  - The `ContextPackPage` shows `confidence %` but not which intent was classified or why — an explainability gap that a screen reader cannot compensate for without structured markup.
- **Recommendation:** Before adding new AI features, require an accessibility gate: every AI-powered page and component must pass axe-core tests and keyboard-only navigation before merge.

**3. Classifier English-Only — Embedding-Based Intent Routing (Severity: MEDIUM)**
- The RAI audit flags English-only keyword matching. Architecturally, the `LexicalIntentClassifier` uses hardcoded keyword lists (`"fix"`, `"bug"`, `"optimize"`, etc.) in a single `classify_task_keywords()` function. Extending to PT/ES/FR/DE requires duplicating these lists and scaling linearly.
- **Better architecture:** Replace keyword matching with embedding-based classification:
  1. Pre-compute embeddings for a curated set of intent examples per language.
  2. At classification time, embed the task text and find the nearest neighbor in the example set.
  3. This generalizes to any language the embedding model supports (all-MiniLM-L6-v2 already handles 100+ languages) with zero code changes.
  4. Falls back to keyword matching if the embedding model is unavailable offline.
- **Effort:** 1–2 sprints. The existing `EmbeddingCache` and `VectorIndex` can store intent embeddings.

**4. PII Scan Results Not Rendered — AI Transparency Gap (Severity: MEDIUM)**
- The Responsible AI audit notes that `pii_scan_results` is populated but never shown. From an AI architecture perspective, this means users cannot audit the AI's redaction decisions. When a context pack returns `[REDACTED_PII]`, the user doesn't know:
  - What was redacted (email? SSN? API key?)
  - Where it was found (which file, which line)
  - Whether the redaction was correct or overzealous
- **Dashboard architecture:** Add an expandable "PII Audit" section to `ContextPackPage` that renders `pii_scan_results` as a structured list with file paths, match types, positions, and an "Unredact for this session" override button. This requires the Dashboard to receive PII metadata as structured JSON, not just redacted strings.

**5. Telemetry Consent — AI Provider Cost Transparency (Severity: MEDIUM)**
- The audit flags missing telemetry opt-in. From an AI architecture perspective, there is a specific subclass of telemetry users would want: **per-provider cost and latency**. When a user configures OpenAI + Anthropic + local fallback, they should see how many tokens were spent on each provider, what the latency distribution was, and how many fallback activations occurred.
- **Recommendation:** Make the telemetry dashboard AI-specific. Track `LlmCall` events with `provider`, `model`, `input_tokens`, `output_tokens`, `latency_ms`, `cost_usd`. Display this in a "AI Usage" panel in Settings, with opt-in consent.

**6. Budget Enforcement Results Not Exposed — AI Explainability (Severity: MEDIUM)**
- The audit notes `tokens_dropped` and `effective_budget` exist in `ContextPack` but are never rendered. The AI-specific concern: when the LLM receives fewer files than expected because budget enforcement dropped them, the user (and the LLM itself) should know which files were excluded and why. This is a core AI transparency feature.
- **Recommendation:** Add a "Budget Breakdown" section to the context pack response UI showing: total candidate files, files included with token counts, files dropped for exceeding budget, and the policy reserve allocation. This helps users calibrate token budgets per workspace.

**7. No `aria-live` for AI Streaming Responses — Screen Reader Equity (Severity: HIGH)**
- While the UX/RAI audits flag missing `aria-live` generally, the AI-specific concern is that streaming LLM responses (visible in ConversationsPage and TerminalPanel) are dynamic content that assistive technology users are entirely blind to. A screen reader user has no way of knowing when an AI agent has finished generating a response or what the response contains.
- **Recommendation:** Wrap AI response containers in `<div aria-live="polite" aria-atomic="false">` so streaming text is announced incrementally. For the TerminalPanel, use `role="log"` with `aria-live="polite"`.

#### EU AI Act Implications

The Responsible AI audit maps GDPR and EU AI Act. From the AI architecture perspective, **Art. 13 (Transparency)** and **Art. 14 (Human Oversight)** are unmet because the Agent loop architecture lacks the primitives to support them:
- **Art. 13:** Requires AI systems to inform users they interact with AI. The Dashboard should add a persistent "Powered by [Provider]" badge when an agent is active, with model name and version.
- **Art. 14:** Requires effective human oversight. The `PolicyDecisionKind::Ask` primitive exists but cannot be surfaced because the agent loop is not interruptible. This is an architectural blocker for EU AI Act compliance.

#### Prioritization (AI Architecture Lens)

| RAI Finding | Sprint Target | AI Architecture Rationale |
|-------------|---------------|----------------------------|
| RAI-020-003 (Human-in-the-loop) | Sprint 22 | Requires agent loop suspension architecture |
| RAI-020-004 (Keyboard navigation) | Sprint 21 | Blocks all AI feature access for assistive-tech users |
| RAI-020-009 (aria-live) | Sprint 21 | Required for streaming LLM accessibility |
| RAI-020-001 (PII results) | Sprint 21 | AI transparency — users must audit redaction |
| RAI-020-007 (Classifier i18n) | Sprint 21 | Embedding-based approach solves all languages at once |
| RAI-020-012 (Budget enforcement) | Sprint 21 | AI explainability — why were files dropped? |
| RAI-020-002 (Privacy notice) | Sprint 21 | AI-specific telemetry opt-in for costs/latency |
| RAI-020-013 (i18n Dashboard) | Sprint 22 | Required for non-English-speaking AI users |

#### Recommendations
1. **Restructure the agent loop for suspension:** Use an event queue (SQLite or in-memory `mpsc`) to pause on `PolicyDecisionKind::Ask`. Store agent state in a serializable struct. Resume via Dashboard action or API endpoint.
2. **Implement embedding-based intent classification:** Use the existing `EmbeddingCache` to store intent example embeddings. Compute task embedding, find nearest neighbor, return intent + cosine distance as confidence. This replaces all keyword lists.
3. **Add AI-specific telemetry schema:** Track per-provider token usage, latency, and fallback events. Export to Dashboard "AI Usage" panel with explicit user consent.
4. **Block all new AI Dashboard features on accessibility gates:** require axe-core + keyboard-only tests for any new agent/chat/context-pack UI before merge.

### Security Cross-Review (by SE: Security)

**Date:** 2026-06-13

#### 🔴 CRITICAL: `PolicyDecisionKind::Ask` Is Dead Code = No Human Override for Autonomous Agents
The Responsible AI audit correctly flags this as a HIGH severity finding. From a security perspective, this is a **critical access control failure**. The agent loop (`run_managed_agent`) can execute `write_file`, `run_task`, and other destructive tools without any human confirmation. The `PolicyDecisionKind::Ask` variant exists in `brainiak-core` but is **never surfaced to users**. This means an attacker who compromises the model provider API key or poisons the LLM system prompt can cause arbitrary file writes, code execution, or data destruction with no user approval. **Mitigation:** Implement the approval queue in Sprint 22 as recommended, but add an *emergency kill switch* — a CLI command and dashboard button that immediately terminates all running agents and revokes their session tokens.

#### 🔴 HIGH: No Privacy Notice = GDPR Non-Compliance with Security Implications
The lack of a privacy notice (RAI-020-002) is not only a legal gap but a **security transparency gap**. Users cannot audit what data is collected, stored, or shared. Without this baseline, users cannot make informed security decisions — e.g., whether to store API keys in the local secrets store (`keychain:` scheme) or to enable provider failover. **Mitigation:** Add privacy notice banner in Sprint 21. Include a "Security & Privacy" section that lists: (a) what data is stored locally, (b) what is sent to remote providers, (c) how API keys are encrypted (AES-256-GCM + Argon2id), and (d) how to audit the audit trail.

#### 🟡 HIGH: Telemetry Without Consent Is a Privacy/Security Risk
`brainiak-telemetry` auto-generates a UUID and records session events (`ToolCall`, `LlmCall`, `PolicyDecision`, `Error`) without opt-in. While the data is local-only today, the infrastructure is ready for remote flush. An attacker who gains local file access can read telemetry logs to reconstruct user behavior patterns (which files were accessed, which providers were used, which tools failed). **Mitigation:** (1) Add opt-in consent toggle in settings (RAI-020-009); (2) Encrypt telemetry at rest with the same key derivation used for API keys; (3) Add a "Clear telemetry" button.

#### 🟡 HIGH: PII Scan Results Hidden from Users = Security Through Obscurity
The Dashboard does not render `pii_scan_results` (RAI-020-001) even though the backend actively scans and redacts. Users cannot verify that redaction occurred, cannot review what was detected, and cannot appeal false positives. This creates a **trust failure** — users may paste sensitive content into an LLM context unaware that it was supposed to be redacted (or conversely, falsely confident that redaction succeeded). **Mitigation:** Render PII scan results in `ContextPackPage` with severity levels. Add an "Override redaction" toggle for trusted workspaces (with audit logging).

#### 🟡 MEDIUM-HIGH: English-Only Classifier Enables Prompt Injection via Translation
Non-English task descriptions fall back to the generic "implementation" intent. An attacker could craft a malicious task in another language that bypasses intent-based policy enforcement (e.g., a Portuguese task that should trigger `Deny` but is misclassified as `implementation`). **Mitigation:** Add multilingual keyword mappings (RAI-020-007) AND add a default-deny policy for unclassified intents when the confidence score is below a threshold.

#### 🟡 MEDIUM: No Per-Record Deletion = Data Retention Risk
Users must delete an entire workspace to remove a single episode containing sensitive data. This violates **data minimization** and creates a **retention risk** — sensitive data persists longer than necessary. In a breach scenario, an attacker gains access to more data than the user intended to keep. **Mitigation:** Add DELETE endpoints for individual episodes, facts, and conversations (RAI-020-008) with audit logging.

#### 🟡 MEDIUM: `TrustLevel` Declared but Not Enforced
The `TrustLevel` enum (`Unknown`, `ReadOnly`, `Trusted`, `Admin`) exists but is unused. If multi-tenancy is ever introduced without this being wired, the system will default to full access for all users. **Mitigation:** Wire `TrustLevel` into the policy engine before any multi-user feature ships. Default to `ReadOnly` for new workspace members.

#### 🟢 LOW: Email Regex Misses Internationalized Domains
The `[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}` pattern misses Unicode domain names (e.g., `user@例え.jp`). PII in these formats will bypass redaction. **Mitigation:** Extend regex or use the `regex` crate's Unicode property support (`\p{L}`).

**Security Verdict:** The Responsible AI audit flags several issues that are **security-critical** (dead-code approval, missing privacy notice, unconsented telemetry). The `PolicyDecisionKind::Ask` gap is the single most critical security finding — autonomous destructive tools without human oversight is an unacceptable risk for production.
