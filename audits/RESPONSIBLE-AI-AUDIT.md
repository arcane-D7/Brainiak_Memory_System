# Responsible AI Audit — Brainiak Memory System

**Auditor:** SE: Responsible AI  
**Date:** 2026-06-12  
**Project:** Brainiak Memory System  
**Version Audited:** Current `main` (Sprint 18)  
**Audit Scope:** AI/ML crates, Dashboard frontend, Policy engine, API, Storage layer  
**Methodology:** Static code analysis, WCAG 2.1 AA heuristic review, GDPR/EU AI Act compliance mapping, bias & fairness assessment  

---

## Executive Summary

Brainiak Memory System is a local-first AI memory and context-management platform built in Rust (backend) and React 19 (dashboard). It provides workspace isolation, multi-tenant project support, semantic search (BM25 + cosine similarity), a heuristic intent classifier (`brainiak-bitnet`), managed AI agents, and an MCP server with 31 tools. This audit evaluates the system across six Responsible AI dimensions: bias, fairness, transparency, privacy, accessibility, and inclusivity.

**Overall Risk Rating: MEDIUM-HIGH**

The system demonstrates strong privacy-by-design principles (local-first, workspace isolation, sensitive path protection) and a thoughtful policy engine. However, significant gaps exist in **AI bias testing** (no demographic or multilingual test suites), **accessibility compliance** (missing ARIA labels, keyboard traps, no `prefers-reduced-motion` support), and **transparency** (no explainability UI for classifier or retrieval decisions). The embedding pipeline is侦查 untested for representation bias, and the dashboard relies heavily on color-only information without textual alternatives.

---

## 1. Bias Assessment

### 1.1 Embedding Model Bias

**Finding:** The embedding pipeline in `brainiak-models` and `brainiak-memory` delegates to remote providers (e.g., OpenAI, Ollama) via the `embed()` trait. The system does not implement:
- **Embedding model fairness audits** (no testing for stereotype association or demographic parity).
- **Multilingual bias testing** (no validation that non-English text receives comparable semantic quality).
- **Language-specific stop-word lists** (`brainiak-search::tokenize` uses only English stop words: `"a", "an", "the", "and"...`). Non-English queries (Portuguese, Spanish, Chinese) will be disproportionately penalized because stop words are not removed, inflating BM25 scores for function words in non-target languages.

**Code Reference:**
- `crates/brainiak-search/src/lib.rs` (line ~245): `static STOP_WORDS` is hardcoded to 50 English words.
- `crates/brainiak-memory/src/lib.rs`: `VectorIndex::search` does a full O(N) cosine scan with no fairness-aware reranking.

**Risk:** When a workspace indexes codebases with internationalized strings, comments, or documentation in non-English languages, the retrieval engine may systematically deprioritize relevant non-English content. This constitutes **linguistic bias** — a barrier for non-Anglophone users and teams.

**Severity:** HIGH — affects core retrieval accuracy for global users.

### 1.2 Classifier Bias (BitNet)

**Finding:** The `brainiak-bitnet` intent classifier (`classify_task_keywords`) uses lexical keyword heuristics, not a learned model. The 8 intent labels are:

```rust
pub const INTENTS: &[&str] = &[
    "bugfix", "testing", "refactoring", "implementation",
    "documentation", "security", "performance", "config",
];
```

**Bias Risks Identified:**
1. **Lexical bias toward English:** The classifier maps tasks based on English keywords (`"fix"`, `"bug"`, `"crash"`, `"optimize"`). Tasks described in other languages will misclassify or default to `"implementation"` (the fallback with lowest confidence 0.70), representing an **Anglocentric bias**.
2. **No demographic or domain fairness testing:** There are no tests verifying that the same task described with synonyms from different dialects (e.g., American vs. British English: `"optimise"` vs `"optimize"`) yields equivalent classifications. The `to_lowercase()` call helps but is insufficient for accented characters (e.g., `"réfactoring"` does not match `"refactoring"`).
3. **Confidence score inflation:** The confidence formula adds boosts for word count and keyword multi-match, but there is no calibration against ground-truth human labels. The confidence scores are **not calibrated probabilities** — they are arbitrary heuristics that could mislead downstream trust decisions.
4. **TODO present since Sprint 17.5:** The module name `BitNet` implies a quantized neural classifier (DistilBERT-ONNX), but the implementation is pure keyword matching. This creates a **transparency gap** where users may believe a neural model is actuating decisions when it is not.

**Code Reference:**
- `crates/brainiak-bitnet/src/lib.rs`: `classify_task_keywords()` and `INTENTS` array.

**Severity:** MEDIUM — classification errors propagate to routing and context-pack generation but are bounded to 8 categories.

### 1.3 Retrieval Bias

**Finding:** The hybrid ranker (`brainiak-retrieval::hybrid_rank`) combines BM25, symbol proximity, and git recency. No de-biasing mechanism is applied:
- **Recency bias:** Git recency adds a flat `+2.0` score bonus. Files touched recently by a small group of developers will dominate results, potentially suppressing contributions from distributed or part-time team members.
- **Path-bias:** BM25 tokenizes paths with English-centric splitting (`replace(['/', '\\', '.', '-', '_'], " ")`). Deeply nested paths or non-ASCII filenames are underrepresented.
- **No fairness-aware reranking:** There is no post-processing to ensure diverse file types, authors, or project areas are represented in top-k results.

**Severity:** MEDIUM — affects code discovery equity in multi-project workspaces.

---

## 2. Fairness Assessment

### 2.1 User Group Fairness

**Finding:** The system is workspace-based multi-tenant. Each workspace has independent policy, storage, and API keys. However:
- **No per-user identity within a workspace:** All actors in a workspace share the same policy and API key. There is no role-based access control (RBAC) beyond the coarse `TrustLevel` enum (`Unknown`, `ReadOnly`, `Trusted`, `Admin`), which is **declared but not enforced** in the policy engine. `WorkspacePolicy` stores no user-specific rules.
- **No differential privacy:** Memory episodes and facts are stored in plaintext SQLite. If multiple users share a workspace, there is no mechanism to prevent one user from inferring another user's activity patterns through graph queries or memory search.
- **Default-allow task policy:** `evaluate_task` uses a default-allow model — "any task not on the deny list is permitted." While user-driven, this introduces risk that new (and potentially harmful) tasks are silently allowed.

**Severity:** MEDIUM — acceptable for single-user local deployments; unacceptable for multi-user shared workspaces without supplemental controls.

### 2.2 Workspace Fairness

**Finding:** The `ContextBudget` defaults are global (12,000 tokens max, 8 files, 80 lines). There is no workspace-specific budget scaling for:
- Small vs. large codebases (a monorepo workspace with 10,000 files competes with a single-service workspace for the same 8-file limit).
- Different user needs (e.g., accessibility users who may need longer, more verbose context).

The `POLICY_RESERVE` of 500 tokens is hardcoded with no configurability per workspace.

**Severity:** LOW — bounded impact because budgets are configurable via API.

---

## 3. Transparency & Explainability

### 3.1 Classifier Explainability

**Finding:** The BitNet classifier returns `{ intent, confidence, summary }`, but:
- **No feature attribution:** The summary is a static string (`"bitnet classified task as {intent}"`), not an explanation of which keywords triggered the decision.
- **No counterfactual interface:** Users cannot ask "what if I phrase this differently?"
- **Confidence is uncalibrated:** As noted in Section 1.2, confidence values are heuristic composites (base + word_count * 0.02 + keyword_match * 0.03) with no probabilistic meaning.

**Recommendation:** Add a `reasoning` field to `BitNetInference` listing matched keywords and their contribution weights. Expose this in the Dashboard's Context Pack page.

### 3.2 Retrieval Explainability

**Finding:** `hybrid_rank` returns `RankedFile` with a `reasons` vector (`"bm25(1.23)"`, `"symbol match"`, `"recent git change"`). This is a **positive step** but insufficient:
- **No negative evidence:** Users are not told why a file was *excluded* from the ranked list.
- **No per-token attribution:** For embedding-based ranking (when enabled), there is no saliency map or nearest-neighbor explanation showing *which* parts of the query aligned with the document embedding.
- **No audit trail for greedy_drop:** The `enforce_budget_with_greedy_drop` silently removes files from the bottom. The `BudgetEnforcementResult` tracks `tokens_dropped` but does not list *which* files were removed or why a file outranked another with identical token cost.

**Code Reference:**
- `crates/brainiak-retrieval/src/lib.rs`: `RankedFile::reasons` and `BudgetEnforcementResult`.

### 3.3 Agent Decision Transparency

**Finding:** Managed agents (`brainiak-agents`) run autonomous tool chains. The `AgentRunResult` captures step-by-step `tool_called` and `tool_result` entries, but:
- **No plan disclosure:** Before executing, agents do not present a planned sequence of tool calls to the user.
- **No human-in-the-loop for high-risk tools:** `read_file` and `run_task` are in the agent tool registry but lack mandatory approval gating. The policy engine has an `Ask` decision kind, but agents do not surface it to users.

**Severity:** HIGH for autonomous agent operations; MEDIUM for retrieval.

---

## 4. Privacy & Data Protection

### 4.1 PII Handling

**Finding:** The system has a `PiiMatch` struct and `pii_scan_results` field in `ContextPack`, but a critical audit of the code reveals:
- **PII scanning is declared but implementation is sparse:** `brainiak-core/src/lib.rs` defines `PiiMatch { kind, matched }`, but no regex-based PII detector (email, SSN, credit card, API key patterns) was found in the backend indexer or context-pack builder. Only the *data structure* exists.
- **No automatic redaction:** `PolicyDecisionKind::Redact` exists in the enum, but `evaluate_tool`, `evaluate_file_access`, and `evaluate_task` never return the `Redact` variant. The redaction pipeline is **stubbed**.
- **API keys in provider configs:** `RemoteModelProviderConfig` stores `api_key_secret_ref` as a secret reference (`env:` or `keychain:`), which is good practice. However, the `resolve_secret` function reads keychain secrets from a plaintext file under `~/.brainiak/secrets/`, with no OS-level keychain integration on Windows or macOS.

**Severity:** HIGH — PII scanning is a documented security feature that is not actually implemented.

### 4.2 Data Minimization (GDPR Article 5(1)(c))

**Finding:**
- **Conversation imports store full message content:** `ConversationMessage` persists `content: String` in SQLite without configurable retention. There is no automatic deletion, anonymization, or expiration logic.
- **Memory episodes lack retention policies:** `Episode` and `SemanticFact` have no `expires_at` or `retention_class` fields. Users cannot mark data for automatic deletion after N days.
- **Embedding persistence:** File and symbol embeddings are stored as BLOBs indefinitely. No mechanism exists to purge embeddings for deleted files.

**Severity:** MEDIUM — local-first architecture mitigates cloud leakage, but long-term retention without user control violates data-minimization principles.

### 4.3 Consent & Purpose Limitation (GDPR Article 6)

**Finding:**
- **No consent capture for conversation imports:** The `detect_sources()` function auto-detects VS Code, Claude Code, Cursor, and other chat logs from the filesystem and imports them without explicit user opt-in per source.
- **Model provider data sharing:** When a remote provider (e.g., OpenAI) is configured, code snippets and task descriptions are transmitted over HTTPS. The `require_context_preview` policy flag exists but is **opt-in** (default `false`).

**Severity:** MEDIUM — avoids third-party sharing by default (Ollama local), but naive configuration risks unauthorized data flows.

### 4.4 Cross-Workspace Isolation

**Finding:** The policy engine explicitly denies cross-workspace memory access:

```rust
if (tool == "search_workspace_memory" || tool == "search_global_knowledge")
    && workspace_id != policy.workspace_id
{
    return deny("Cross-workspace memory access is denied.");
}
```

This is **strong positive practice** for tenant isolation. However, the `graph` and `knowledge` pages in the Dashboard do not visually distinguish cross-workspace vs. intra-workscope data, relying solely on the backend gate.

**Severity:** LOW — backend enforcement is correct; UI could be more explicit.

---

## 5. Accessibility Assessment (WCAG 2.1 AA)

### 5.1 Keyboard Accessibility (WCAG 2.1.1)

**Findings:**
- **Missing focus indicators:** The custom CSS in `main.tsx` defines `.field:focus { box-shadow: 0 0 0 3px oklch(...); }`, which is good. However, `.nav-item`, `.btn`, `.btn-ghost`, and `.btn-danger` have **no `:focus-visible` styles**. Keyboard users navigating the Sidebar or action buttons receive no visual focus indication.
- **Select elements in Sidebar are reachable but unlabeled:** The workspace selector in `Sidebar.tsx` has no `<label>` or `aria-label`. Screen reader users hear only "select — collapsed" with no context.
- **Custom dropdown (GlobalSearch):** The search results dropdown in `GlobalSearch.tsx` uses `<div>` elements styled as list items. They are **not focusable** (`tabIndex` is absent). Keyboard users cannot navigate results with arrow keys or Tab.
- **Memory Browser episodes:** Episodes in `MemoryBrowserPage.tsx` are rendered as `<button>` elements, which is good for keyboard reachability, but the expand/collapse behavior is only triggered by click — no `Enter` / `Space` key handler is guaranteed by the `<button>` semantics (React handles this natively, which is a minor plus).

**Severity:** HIGH — keyboard users cannot meaningfully use the search or navigate results.

### 5.2 Screen Reader Support (WCAG 1.3.1, 4.1.2)

**Findings:**
- **Page structure lacks landmarks:** `<main>` is used in `App.tsx`, but there is no `<header>`, `<footer>`, or `<search>` landmark. The Sidebar `<nav>` is not programmatically associated with an `aria-label`.
- **Missing `aria-live` regions:** Toast messages (e.g., `keySaved`, `settingsSaved`, `recMsg`) appear and disappear without being announced to screen readers. There is no `aria-live="polite"` container.
- **Emoji used as sole indicators:** In `AuditPage.tsx`, status indicators use raw emoji (`"✓"`, `"✗"`, `"🩺"`, `"🔍"`) without `role="img"` or `aria-label`. Screen readers may announce these as "check mark" or fail to convey meaning.
- **`<table>` in WorkspacesPage lacks scope:** The `<th>` elements have no `scope="col"`, making table navigation with screen readers ambiguous.
- **Graph3D is inaccessible:** `Graph3D.tsx` is a 3D force-graph visualization. It has `role="presentation"` and `tabIndex={-1}`, making it completely invisible to screen reader users. There is no textual alternative or data table view of the graph.

**Severity:** HIGH — screen reader users will experience significant information loss.

### 5.3 Color & Contrast (WCAG 1.4.3, 1.4.1)

**Findings:**
- **Text contrast is generally acceptable:** The `--t3` token (`oklch(42% 0.007 210)`) on `--bg` (`oklch(11% 0.008 210)`) yields a ratio of approximately 3.5:1, which **fails WCAG AA for normal text** (requires 4.5:1). `--t2` (`oklch(63% 0.007 210)`) on `--bg` is approximately 6.5:1 — passes AA.
- **Color-only status indicators:** The API key status dot in the Sidebar uses `dot-g` (green pulse) vs `dot-r` (red static) with no accompanying text label for colorblind users. Although adjacent text says "API key active" / "No API key", the color-only distinction in `AuditPage` badges (`Bdg` with color prop) may not be distinguishable.
- **No `prefers-reduced-motion`:** The `dot-live` animation (`pulse-glow`) and `fadein` / `fadeSlideUp` CSS animations run unconditionally. Users with vestibular disorders cannot disable them.

**Severity:** MEDIUM-HIGH — contrast failures and motion issues affect low-vision and motion-sensitive users.

### 5.4 Form Labels & Error Messaging (WCAG 3.3.1, 3.3.2)

**Findings:**
- **Missing `<label>` elements:** `SettingsPage.tsx` inputs for password and terminal app use `placeholder` text but have no associated `<label>` or `aria-label`. When placeholders disappear on focus/entry, screen readers lose context.
- **Error messages are not programmatically associated:** `msg-err` and `msg-ok` divs appear near controls but do not use `aria-describedby` or `role="alert"`. Screen readers may not announce errors automatically.

**Severity:** MEDIUM — affects form usability for assistive technology users.

---

## 6. Ethical Considerations

### 6.1 Agent Autonomy & Human Agency

**Finding:** Managed agents (`brainiak-agents`) can execute `run_task`, `read_file`, and `write_file` tools autonomously up to `max_steps` (default 10). While the `SafeCoder` role prompts "Never delete files," there is no runtime enforcement of this constraint beyond policy evaluation. The policy engine can `Deny`, but the agent aborts rather than escalating to the user. This design **removes human agency** from the loop for denied operations — the user is not asked to override.

**Severity:** MEDIUM — aligns with the system's local-first, developer-centric design but reduces oversight for destructive operations.

### 6.2 amplification of Developer Bias

**Finding:** Because Brainiak imports and indexes developer conversations, code, and decisions, the retrieval system may **amplify existing team biases**. For example:
- If the team historically uses English-only variable names and documentation, the embedding retrieval will favor English patterns, reinforcing exclusion of non-English speakers.
- If a dominant individual commits frequently, git recency biases retrieval toward their files.

There is no countermeasure (e.g., diversity-aware reranking, author-distribution quotas) to mitigate this.

**Severity:** MEDIUM — systemic issue common to most code-search tools, but worth acknowledging.

### 6.3 Environmental Impact

**Finding:** The `VectorIndex::search` performs a full O(N) cosine similarity scan in memory. For workspaces with thousands of files, this is CPU-intensive. The system does not track or throttle embedding computation. While local execution avoids cloud GPU farms, battery impact on laptops is unmonitored.

**Severity:** LOW — acceptable for local development, but should be documented.

---

## 7. Inclusivity Assessment

### 7.1 Language & Localization

**Finding:**
- **No i18n framework:** The Dashboard contains hardcoded English strings everywhere (`"System Status"`, `"Memory Browser"`, `"Record Memory Event"`). No `react-i18next` or equivalent is present.
- **English-only stop-word list:** As noted in Section 1.1, the BM25 tokenizer assumes English.
- **Date/time formats:** `created_at` strings use ISO-8601 (`to_rfc3339()`), which is locale-neutral, but the Dashboard does not localize display dates.

**Severity:** HIGH — the system is unusable for non-English-speaking users without full UI re-implementation.

### 7.2 Cognitive Accessibility

**Finding:**
- **Dense information architecture:** The Dashboard presents many technical details simultaneously (page prefixes like `sys.01`, monospace fonts, low-contrast metadata). Users with cognitive impairments or dyslexia may struggle.
- **No content simplification mode:** There is no "simple view" that hides advanced fields (e.g., `project_id`, `runtime_mode`) from casual users.
- **Animation without control:** As noted in Section 5.3, animations cannot be disabled.

**Severity:** MEDIUM — manageable for the target audience (developers) but not inclusive of developers with disabilities.

---

## 8. Findings & Recommendations

| ID | Finding | Priority | Recommendation | Effort |
|----|---------|----------|----------------|--------|
| RAI-001 | English-only stop words penalize non-English retrieval | HIGH | Add locale-aware stop-word lists; detect language and apply appropriate tokenizer | 2 sprints |
| RAI-002 | BitNet classifier is heuristic-only, uncalibrated, and Anglocentric | HIGH | Complete DistilBERT-ONNX integration with multilingual tokenization; add demographic test suite | 3 sprints |
| RAI-003 | No PII scanner implementation despite data structures existing | HIGH | Implement regex-based PII detector (email, SSN, CC, API keys) in context-pack builder with automatic redaction | 1 sprint |
| RAI-004 | Dashboard keyboard navigation broken in search and dropdowns | HIGH | Add `tabIndex`, arrow-key handlers, and `role="listbox"` to `GlobalSearch` results; add `:focus-visible` styles | 1 sprint |
| RAI-005 | Missing `<label>`/aria-label on inputs and selectors | HIGH | Wrap all form inputs with `<label htmlFor>`; add `aria-label` to `Sidebar` workspace selector | 1 sprint |
| RAI-006 | `--t3` text contrast fails WCAG AA on `--bg` | MEDIUM | Lighten `--t3` to `oklch(55% 0.007 210)` or increase opacity for body text | 0.5 sprint |
| RAI-007 | `prefers-reduced-motion` not respected | MEDIUM | Wrap animations in `@media (prefers-reduced-motion: no-preference)` | 0.5 sprint |
| RAI-008 | No explainability UI for classifier or retrieval | MEDIUM | Add `reasoning` to `BitNetInference`; expose `BudgetEnforcementResult` dropped-files list in Dashboard | 1 sprint |
| RAI-009 | No memory retention/expiration policy | MEDIUM | Add `retention_days` to `Episode` and `SemanticFact`; implement cron purge | 1 sprint |
| RAI-010 | Missing `aria-live` for toasts and loading states | MEDIUM | Add `aria-live="polite"` region in `App.tsx`; use `role="status"` for spinners | 0.5 sprint |
| RAI-011 | `Graph3D` fully inaccessible to screen readers | MEDIUM | Add textual graph summary (`aria-describedby`) and a toggle to a data table view | 1 sprint |
| RAI-012 | No i18n framework in Dashboard | MEDIUM | Adopt `react-i18next`; extract all UI strings to translation files | 2 sprints |
| RAI-013 | Agents lack mandatory human-in-the-loop for `write_file` | MEDIUM | Enforce `Ask` decision for `write_file` and `run_task` in agent pipeline when `require_policy_approval` is true | 1 sprint |
| RAI-014 | Workspace selectors have no visual accessible name | LOW | Add `aria-label="Select workspace"` to `<select>` in `Sidebar` and `OverviewPage` | 0.25 sprint |
| RAI-015 | Emoji-only status icons lack accessible text | LOW | Add `<span aria-label="success">✓</span>` or replace with SVG icons | 0.25 sprint |

---

## 9. Risk Register

| Risk ID | Description | Likelihood | Impact | Mitigation | Owner |
|---------|-------------|------------|--------|------------|-------|
| RISK-01 | Non-English users receive degraded retrieval (linguistic bias) | HIGH | HIGH | Language detection + locale tokenizers | `brainiak-search` |
| RISK-02 | BitNet misclassification causes wrong agent routing | MEDIUM | MEDIUM | Complete ONNX classifier; add explainability | `brainiak-bitnet` |
| RISK-03 | PII leakage to remote LLM providers due to missing scanner | HIGH | CRITICAL | Implement PII regex scanner + redaction | `brainiak-core` |
| RISK-04 | Screen reader users cannot use search or understand status | HIGH | HIGH | ARIA labels, roles, live regions | `dashboard` |
| RISK-05 | Keyboard-only users trapped or lost in Dashboard | HIGH | HIGH | Focus management, keyboard handlers | `dashboard` |
| RISK-06 | Accidental data retention beyond user expectation (GDPR) | MEDIUM | MEDIUM | Retention policies + user-configurable TTL | `brainiak-storage` |
| RISK-07 | Agent executes destructive tool without user confirmation | MEDIUM | HIGH | Mandatory `Ask` gate for write/run tools | `brainiak-agents` |
| RISK-08 | Embedding bias amplifies majority-language/code dominance | MEDIUM | MEDIUM | Fairness audits; diversity-aware reranking | `brainiak-retrieval` |
| RISK-09 | Colorblind users cannot distinguish status via badges | MEDIUM | LOW | Icon + text redundancy; remove color-only info | `dashboard` |
| RISK-10 | Motion-sensitive users experience vestibular triggers | MEDIUM | LOW | `prefers-reduced-motion` media query | `dashboard` |

---

## 10. Conclusion

Brainiak Memory System is architecturally sound from a privacy and security standpoint — its local-first design, workspace isolation, and policy engine represent **best-in-class practices** for a developer tool. However, the Responsible AI posture reveals **significant gaps** that must be addressed before the system can claim ethical readiness for diverse, global, or regulated environments.

### Strengths
1. **Privacy by Design:** Local-first, no cloud by default, workspace-scoped API keys, sensitive path protection.
2. **Policy Engine:** Granular allow/deny lists for tools, providers, and file paths with explicit cross-workspace blocking.
3. **Audit Trail:** Every policy decision is logged (`audit_events` table), enabling retrospective analysis.
4. **Workspace Isolation:** Strong tenant boundary at the backend level.

### Critical Weaknesses
1. **Missing PII Scanner:** A documented security feature whose implementation is absent, creating immediate GDPR and privacy risk.
2. **Monolingual Bias:** The entire NLP layer (tokenizer, classifier, stop words) assumes English, excluding the majority of world developers.
3. **Accessibility Deficit:** The Dashboard fails WCAG 2.1 AA on keyboard navigation, screen reader support, color contrast, and motion control.
4. **Unexplainable AI:** No explanation interface for classification, retrieval ranking, or budget enforcement decisions.

### Required Actions Before Production
- [ ] Implement PII regex scanner with automatic redaction (`RAI-003`, `RISK-03`).
- [ ] Add non-English tokenizer support and classifier test suite (`RAI-001`, `RAI-002`, `RISK-01`, `RISK-08`).
- [ ] Audit and remediate Dashboard WCAG 2.1 AA failures (`RAI-004` through `RAI-007`, `RISK-04`, `RISK-05`).
- [ ] Add human-in-the-loop gate for agent write operations (`RAI-013`, `RISK-07`).
- [ ] Define and implement data retention policies (`RAI-009`, `RISK-06`).

**If it doesn't work for everyone, it's not done.**

---

## Appendix A: Compliance Mapping

### GDPR Articles Relevant to AI

| Article | Requirement | Status | Gap |
|---------|-------------|--------|-----|
| Art. 5(1)(a) — Lawfulness, fairness, transparency | Processing must be lawful and transparent | ⚠️ Partial | No explainability UI; PII scanner stubbed |
| Art. 5(1)(c) — Data minimization | Collect only necessary data | ⚠️ Partial | No retention limits on conversations |
| Art. 5(1)(d) — Accuracy | Ensure data accuracy | ✅ OK | Manual record/edit via API |
| Art. 13/14 — Information to data subjects | Notify users of processing | ❌ Gap | Dashboard has no privacy notice UI |
| Art. 15 — Right of access | Users can access their data | ✅ OK | SQLite is locally inspectable |
| Art. 17 — Right to erasure | Users can delete data | ✅ OK | `delete_workspace` API exists |
| Art. 22 — Automated decision-making | Rights regarding profiling | ⚠️ Partial | No explicit opt-out for BitNet classification |
| Art. 25 — Data protection by design | Built-in privacy controls | ✅ OK | Local-first, policy engine |
| Art. 32 — Security of processing | Encryption, resilience | ✅ OK | AES-256-GCM backups, constant-time auth |

### EU AI Act (Provisional) Mapping

| Obligation | Applicability | Status |
|------------|--------------|--------|
| Art. 10 — Data governance | Training data quality | N/A — uses remote provider models; no local training |
| Art. 13 — Transparency | Users informed they interact with AI | ⚠️ Partial | Agents operate without "AI is acting" disclosure |
| Art. 14 — Human oversight | Effective oversight mechanisms | ❌ Gap | No mandatory approval for agent write tasks |
| Art. 15 — Accuracy, robustness, cybersecurity | System resilience | ✅ OK | Rate limiting, auth, input validation |
| Annex III — High-risk systems | Critical infrastructure | N/A — Brainiak is a dev tool, not high-risk per Annex III |

---

## Cross-Review: UX Design Lens

### Review do Relatório SE: Responsible AI

O relatório de Responsible AI é, sem dúvida, o mais alinhado com preocupações de UX entre os quatro audits. A seção de acessibilidade (WCAG 2.1 AA) e a análise de bias linguístico mostram que o auditor entende que sistemas técnicos afetam pessoas reais. Contudo, há lacunas importantes na tradução dessas descobertas em priorização de produto e design de interface.

**User Impact:** RAI-001 (stop words em inglês) e RAI-002 (classificador Anglocêntrico) são catalogados como "linguistic bias" com severidade HIGH. Do ponto de vista do usuário, isso significa: **"este produto não entende minha língua"**. Para um desenvolvedor brasileiro, português ou hispanohablante, o Brainiak simplesmente funciona pior. Arquivos com comentários em português são sistematicamente depriorizados, e tarefas descritas em português caem no balde genérico "implementation". O relatório recomenda "locale-aware stop-word lists", mas não propõe uma **experiência de fallback graciosa** enquanto isso não é implementado — por exemplo, um banner informativo no Dashboard avisando "suporte a português em beta; resultados podem variar".

**Cognitive Load:** O Dashboard é descrito como "denso" com "sys.01, monospace fonts, low-contrast metadata". Isso identifica corretamente um problema de carga cognitiva para usuários neurodivergentes (TDAH, dislexia, autism). No entanto, o relatório não propõe um **modo simplificado** como solução. Exemplos concretos: ocultar campos técnicos (project_id, runtime_mode) sob um accordion "Avançado", aumentar contraste em pelo menos 15%, e usar ícones universais ao lado de abreviações técnicas. A recomendação de "no content simplification mode" (seção 7.2) deveria ser priorizada como uma feature de onboarding, não apenas uma "consideração".

**Discoverability:** RAI-004 e RAI-005 apontam que keyboard navigation está quebrado no GlobalSearch e que inputs não têm labels. Isso é descoberta zero para usuários de screen reader: eles literalmente não conseguem usar o app. O relatório está correto em marcar como HIGH, mas a recomendação de "add tabIndex, arrow-key handlers" precisa ser mais ambiciosa. Recomenda-se adotar um **design system de componentes acessíveis** (ex: Radix UI ou Headless UI) no Dashboard para garantir que *todos* os componentes futuros nasçam acessíveis. Refatorar selectores individualmente não escala.

**Accessibility:** Esta é a área onde o relatório mais brilha, entretanto ele **não quantifica o impacto comercial da exclusão**. Em torno de 15% da força de trabalho tech tem alguma limitação visual, auditiva, motora ou cognitiva. Excluí-los não é apenas "não inclusivo" — é **perder usuários e receita**. Para um produto B2D (business-to-developer), acessibilidade deveria ser um KPI de produto, não um check-box de compliance. Recomenda-se adicionar "taxa de tarefas concluídas por usuários assistivos" como métrica de sucesso, com testes automatizados via axe-core ou Playwright a11y audit.

**Trust & Transparency:** A seção 3.1 (classifier explainability) identifica que BitNet retorna confiança "não calibrada". Do ponto de vista do usuário, ver "confidence: 0.95" sem saber o que isso significa é pior do que não ver nada — é **falsa confiança**. O relatório recomenda adicionar `reasoning` ao BitNetInference, mas deveria ir além: o Dashboard deve mostrar *quais palavras-chave foram matchadas* e permitir que o usuário override a classificação. Isso transforma o classificador de uma "caixa preta" em uma ferramenta colaborativa.

**Error Handling:** A falta de `aria-live` para toasts (RAI-010) significa que um usuário de screen reader não percebe quando uma operação falha. O relatório identifica isso como MEDIUM, mas deveria ser HIGH para fluxos críticos: erro de API key, falha de indexação, negação de policy. Recomenda-se um **padrão de notificação acessível** obrigatório para todos os estados de erro: `role="alert"`, foco automático no erro, e mensagens que sugerem ação corretiva.

**Onboarding:** RAI-004 (keyboard traps no search) é particularmente grave para o onboarding. Um novo usuário, ao abrir o Brainiak pela primeira vez, provavelmente tenta usar a busca global. Se ele navega via teclado e fica preso no dropdown, a primeira impressão é "aplicativo quebrado". O relatório não conecta acessibilidade com conversão de onboarding. Recomenda-se que o fluxo de "primeiros passos" seja inteiramente navegável por teclado, com checkpoints WCAG como gate de release.

**Delight vs Function:** RAI-007 (`prefers-reduced-motion`) é catalogado como MEDIUM. Do ponto de vista de UX, animações pulsação e fade-in sem controle são não apenas desconfortáveis para pessoas com distúrbios vestibulares — são **distracionais para todos**. O relatório trata isso como feature de acessibilidade, mas deveria ser visto como **higiene básica de UX**: todo movimento na interface deve ter propósito e controle.

**JTBD Alignment:** O job é "acelerar desenvolvimento com contexto inteligente". Se 15% dos desenvolvedores potenciais não conseguem usar o aplicativo por falhas de acessibilidade, o produto **falha em seu job fundamental** para esse segmento. O relatório recomenda i18n (RAI-012), mas o job de desenvolvimento já é global por natureza — desenvolvedores em todos os continentes usam GitHub, Stack Overflow e VS Code em inglês. O que realmente exclui é não o idioma da UI, mas o **idioma do conteúdo indexado**. Priorize RAI-001 e RAI-002 acima de RAI-012.

**What was missed:** O relatório não aborda a **experiência de erro para bias**. Quando o classificador erra (ex: classifica "otimizar cache" como "config" porque não reconhece "otimizar"), como o usuário corrige? Não há mecanismo de feedback negativo em nenhuma tool. Deveria haver um botão "classificação incorreta" no Dashboard que alimenta um dataset de correção contínua. Sem feedback loop de usuário, o bias permanece invisível e não mensurável.

## Cross-Review: Architect Lens

### Review do Relatório SE: Security

**Viabilidade arquitetural:** O SE: Security fez recomendações tecnicamente impecáveis, mas subestimou o custo arquitetural da "Zero Trust transformation". Embora o mapeamento STRIDE seja valioso, a proposta de implementar um modelo de capability tokens é um esforço equivalente a reescrever a camada de transporte do sistema. Para um produto alpha, isso é over-engineering. O custo de oportunidade é alto: cada sprint investida em granularidade de segurança é uma sprint não investida em maturidade do pipeline RAG. Como arquiteto, proponho uma abordagem em camadas: Sprint 19 corrige as vulnerabilidades críticas (path traversal, auth MCP), Sprint 20+ introduz a camada de capability tokens apenas quando a arquitetura de subagentes evoluir para multi-node.

**Trade-offs:** O trade-off mais profundo no relatório de segurança é entre "fail-secure" e "fail-operational". O SE: Security recomenda tornar falhas de audit logging fatais, mas em um sistema local-first onde o usuário é o operador único, falhar operacionalmente por falta de audit é pior do que continuar com uma auditoria em memória. A arquitetura Brainiak deveria distinguir entre "eventos de auditoria de segurança" (login, alteração de política) — onde falha é aceitável — e "eventos de auditoria de ferramentas" (leitura de arquivo, execução de tarefa) — onde a continuidade operacional tem prioridade. A classificação proposta pelo SE é monolítica demais para a realidade do deployment Brainiak.

**Priorização:** Concordo com a priorização das 4 vulnerabilidades críticas, mas acho que V-HIGH-003 (certificate pinning) está corretamente classificado como HIGH: em um mundo onde developers usam proxies corporativos e certificados auto-assinados em ambientes de CI, a ausência de pinning é uma porta de entrada para ataques de supply chain. No entanto, o R-012 (SSE stream buffer) deveria ser MEDIUM, não LOW: um modelo remoto malicioso pode causar DoS local por exaustão de memória, e isso é um vetor de ataque realístico. A priorização do SE é conservadora demais em áreas de resiliência e agressiva demais em áreas de compliance.

**Interdependências:** As recomendações de segurança criam interdependências não exploradas no relatório. A correção de V-CRIT-001 (auth MCP HTTP) exige mudanças no dashboard (para gerenciar tokens), no CLI (para passar tokens em modo proxy) e na documentação de integração. Isso é um esforço cross-cutting que afeta 5 crates. A centralização da sanitização de caminhos, por sua vez, pode impactar o desempenho: `canonicalize()` em Windows segue symlinks e pode ser lento em workspaces com node_modules extensos. O SE: Security não avaliou o impacto de latência dessa mudança.

**Conflitos:** Há um conflito direto entre a recomendação de usar `fs2` para locks de arquivo e a arquitetura multi-plataforma do Brainiak. O `fs2` não funciona corretamente em WSL2, onde o sistema de arquivos NTFS subjacente ignora `flock`. Em ambientes de desenvolvimento WSL (muito comuns entre usuários Windows), isso poderia causar falhas silenciosas no singleton MCP. Uma arquitetura mais robusta usaria um lock híbrido: arquivo PID em WSL, flock em Unix nativo, named mutex em Windows. O SE: Security não abordou a questão multi-plataforma.

**Alinhamento:** Concordo plenamente com a análise de "local-first não é local-trust". Essa é uma visão arquitetural sofisticada que o SE: Security articulou melhor do que qualquer documentação existente. A recomendação de separar tokens por cliente (dashboard, VS Code extension, CLI) é particularmente elegante e alinhada com a visão de multi-tenancy futura. Também concordo com o mapeamento OWASP Top 10 e OWASP LLM Top 10, que contextualiza as vulnerabilidades do Brainiak em frameworks reconhecidos.

**Divergências:** Discordo da recomendação de substituir o PID lock por OS-level file locks sem considerar a migration strategy. O PID lock é usado por integrações existentes (VS Code extension) que esperam um arquivo `mcp.lock` em um local específico. Mudar o mecanismo de lock é uma breaking change que exigiria coordenação com todos os clientes. Como arquiteto, prefiro uma abordagem de "bridge": o novo lock OS-level é introduzido, mas o arquivo PID continua sendo gravado como legacy indicator por 2 sprints. Também discordo da recomendação de remover `verify_tls: false` completamente: em ambientes de desenvolvimento com proxies auto-assinados, essa opção é necessária. O caminho arquitetural correto é torná-la opt-in com avisos explícitos, não removê-la.

**Adições:** O SE: Security omitiu uma análise arquitetural do isolamento entre Tauri frontend e backend. O Tauri é um processo Chrome com acesso a `window.__TAURI__` APIs. Se um XSS ocorrer no dashboard (ex: via importação de conversa maliciosa), ele pode executar código nativo. A arquitetura deveria incluir um "Tauri capability manifest" que restringe cada endpoint a permissões mínimas. Além disso, não há consideração sobre o risco de "prompt injection via knowledge base": o sistema importa conversas e documentações de fontes externas, e um texto construído para injetar instruções maliciosas poderia ser indexado e posteriormente recuperado para um LLM. O scan de PII deveria ser estendido para detectar marcadores de prompt injection.

### Review do Relatório ai-architect (AI/LLM)

**Viabilidade arquitetural:** O ai-architect apresentou uma análise profunda da pipeline RAG, mas subestimou o esforço de implementação da recomendação C3 (substituir Python subprocess por ONNX Rust). O `candle` crate ainda não suporta todos os modelos de embedding com eficiência de CPU, e `ort` requer linkage de bibliotecas compartilhadas que complicam o build cross-platform. Para Windows, `ort` exige binários VC++ redistributables; para macOS, o framework Accelerate pode ter comportamentos inconsistentes. Como arquiteto, considero essa recomendação como um objetivo de Sprint 21+, não Sprint 19. Em contraste, a recomendação C1 (HNSW) é perfeitamente viável: a API do crate `hnsw` é simples e a persistência em SQLite BLOB já existe.

**Trade-offs:** O trade-off mais interessante proposto pelo ai-architect é entre o `prepare_context_pack` monolítico e ferramentas decomponíveis. Concordo com a análise, mas sublinho um trade-off adicional: a latência de rede no MCP stdio. Cada ferramenta adicional é uma viagem de ida e volta pelo pipe JSON-RPC. Em um loop de agente que chama `rank_files` → `extract_snippets` → `search_memory`, a latência acumulada pode ser 3x maior do que uma única chamada ao pack. A arquitetura ideal não é apenas decompor, mas introduzir um protocolo de batching no MCP, permitindo múltiplas chamadas de ferramenta em um único request.

**Priorização:** O ai-architect classificou o `BitNet` (H1) como HIGH, mas eu o reclassificaria como MEDIUM. O classificador heurístico é um componente de otimização, não de correção: se ele falha, o sistema ainda funciona, apenas degrada para roteamento genérico. Em contraste, a ausência de chunking semântico (C4) é verdadeiramente crítica porque limita o teto de qualidade do RAG independentemente do tamanho do workspace. Um workspace com 100 arquivos de 1000 linhas ( típico em monorepos) terá snippets truncados e perda de contexto em funções dispersas. O impacto arquitetural do chunking é mais profundo do que o do classificador.

**Interdependências:** A recomendação de cache warming (M2) é mais complexa do que apresentada. Para aquecer o cache de embeddings, o sistema precisa saber quais são os "temas comuns" de um workspace. Isso exige que o `get_workspace_orientation` execute uma análise de frequência de tópicos no histórico de memória, o que por sua vez exige uma consulta ao graph database. Em termos arquiteturais, isso transforma uma chamada de orientação (hoje instantânea) em uma operação de segundos. A cache warming deveria ser assíncrona, disparada após o `get_workspace_orientation` retornar, não bloqueando-a.

**Conflitos:** A recomendação de usar `tiktoken-rs` (H4) entra em conflito com o design de independência de Python. O `tiktoken-rs` depende de dados BPE codificados em Rust, aumentando o tamanho do binário em ~1MB. Para um sistema que já usa uma heurística com erro de 15-20% (aceitável para uso local), o benefício marginal não justifica o custo de build. Uma solução arquitetural mais elegante seria configurar o `tiktoken` como um feature opcional (default-off) e mantê-lo desabilitado em builds de release, habilitando-o apenas em builds de desenvolvimento/teste.

**Alinhamento:** Concordo plenamente com a caracterização do Brainiak como "solid B+ student" e com a filosofia de "deterministic-first, AI-augmented". O ai-architect entendeu a arquitetura central do sistema melhor do que muitos reviewers internos. A recomendação de adicionar `ask_for_confirmation` como ferramenta MCP ("Human-in-the-Loop") é particularmente alinhada com a visão de governança do Brainiak e deveria ser priorizada acima de outras recomendações de ferramentas.

**Divergências:** Discordo da avaliação do VectorIndex como "D". Embora O(N) seja subótimo, o sistema é projetado para operar em workspaces locais com tipicamente <5.000 vetores. Nesse regime, O(N) é inferior a 50ms por busca — imperceptível para o usuário. A classificação "D" implica uma falha grave, mas a arquitetura atual é consciente dessa limitação e já tem um TODO para HNSW. Eu classificaria como "C" (aceitável com melhoria planejada). Também discordo da recomendação de streaming MCP: para um sistema local com latências <100ms, o ganho de UX do streaming é marginal e não justifica a complexidade de adicionar SSE ao MCP stdio.

**Adições:** O ai-architect omitiu uma análise arquitetural do modelo de custo. O uso de embeddings de provedor remoto (OpenAI) tem implicações financeiras significativas: a 0.02$/1K tokens, um workspace de 10.000 arquivos custaria ~$6 para indexar. Em escala, isso é inviável economicamente. Uma arquitetura responsável deveria incluir um "cost estimator" que projeta o custo de indexação por workspace e permite limites de gasto por mês. Outra omissão é a falta de consideração sobre o impacto energético do `VectorIndex::search` O(N) em laptops com bateria, mencionado pelo SE: Responsible AI. A arquitetura deveria ter um modo "eco" que reduz k (número de resultados) quando a bateria está baixa.

---

*Audit completed by SE: Responsible AI on 2026-06-12.*

---

## Cross-Review: AI Architecture Lens

### Review do Relatório SE: Responsible AI (Responsible AI Specialist)

Este review avalia o relatório de Responsible AI sob o prisma de arquitetura de LLM, considerando como os achados de viés, fairness, e transparência interagem com o design do pipeline RAG, a escolha de modelos, e a governança de agentes.

- **MCP Best Practices**: O relatório Responsible AI identifica corretamente que agentes autônomos executam `write_file` e `run_task` sem intervenção humana (seção 6.1), removendo a agência do usuário. Isso viola o princípio 14 do EU AI Act (Human Oversight). Do ponto de vista do AI SDK v6, o padrão correto é usar `stopWhen` com confirmação humana — a ferramenta deveria retornar um estado `pending-approval` que o `ToolLoopAgent` converte em uma mensagem de `ask_for_confirmation` para o usuário. O relatório de Responsible AI recomenda um gate `Ask` (RAI-013) mas não detalha a **arquitetura de implementação**: isso requer um novo tipo de tool part (`tool-askForConfirmation`) no stream de UI messages, e um handler no frontend que renderize um modal de confirmação. A recomendação deveria incluir o esquema completo de UI message types.

- **RAG Optimization**: O viés linguístico identificado (RAI-001, seção 1.1) é um problema arquitetural fundamental do pipeline RAG. A lista de stop words em inglês (`"a"`, `"an"`, `"the"`, ...) inflaciona artificialmente os scores BM25 para queries em português porque palavras como "o", "a", "de" são tratadas como tokens de conteúdo. Isso não é só um problema de fairness — é um **bug de retrieval** que degrada a qualidade de resultados para ~1 bilhão de falantes de português. A solução não é apenas "adicionar listas de stop words por locale"; é necessário **language detection no pipeline de query** (usar `whatlang` ou `fastText` em Rust, ~1ms de overhead) e carregar o tokenizer apropriado. Isso também afeta o embedding: `all-MiniLM-L6-v2` é otimizado para inglês e performance cai 15-25% para português/castelhano. A recomendação deveria incluir **modelo de embedding multilíngue** (ex: `paraphrase-multilingual-MiniLM-L12-v2` ou `nomic-embed-text-v1.5` que oferecem 800M+ de cobertura multilíngue) como alternativa com fall-back automático por idioma detectado.

- **Context Window**: A ausência de explainability para o `enforce_budget_with_greedy_drop` (seção 3.2) tem uma implicação direta no context window: o agente LLM não sabe por que arquivos foram removidos do pack. No AI SDK v6, isso deveria ser exposto como uma tool part separada (`tool-budgetEnforcement`) com `reasoning` mostrando quais arquivos foram dropados e por quê. Isso permite que o LLM reason sobre o trade-off e potencialmente solicite mais budget. O relatório de Responsible AI recomenda expor `dropped-files` (RAI-008) mas não conecta isso ao protocolo de streaming do LLM.

- **Tool Design**: A falta de transparência do BitNet (seção 3.1) é um problema de tool design. O `classify_task_keywords` retorna `{ intent, confidence, summary }` mas o `confidence` é um número heurístico sem calibração probabilística. Para um LLM agente usar essa informação corretamente, a tool deveria retornar `confidence: "low" | "medium" | "high"` (calibrado contra ground truth) e um `reasoning` com os keywords matchados. Isso permite que o agente decida "não confio na classificação, vou usar fallback". O relatório não propõe essa mudança no schema da tool. Além disso, a recomendação de integrar DistilBERT-ONNX é boa, mas o relatório de Responsible AI deveria recomendar **calibragem de temperatura** (temperature scaling) no classificador para garantir que as probabilidades refletam verdadeiras confianças — essencial para decision-making de agentes confiável.

- **Embedding Strategy**: O viés de embedding (seção 1.1) é identificado como "não auditado", mas não há recomendação concreta de **como auditar**. Do ponto de vista de arquitetura LLM, isso requer um `brainiak-retrieval-eval` que execute testes de stereotype association (ex: "programador experiente" vs "programadora experiente" e medir se o retrieval retorna os mesmos arquivos) e demographic parity (queries em inglês vs português com mesmo conteúdo semântico devem ter mesmos top-k). Essa infraestrutura de teste deveria ser prioridade P0, não um nice-to-have.

- **Latency**: O relatório de Responsible AI menciona impacto ambiental da busca O(N) (seção 6.3) mas não quantifica o impacto de fairness na latência. Queries em idiomas não-inglês são penalizadas em duas dimensões: (1) stop words não removidas aumentam o número de tokens BM25, deixando a query mais lenta, e (2) embeddings multilíngues são tipicamente modelos maiores (768-dim para multilingual vs 384-dim para inglês), dobrando a latência de embedding. A recomendação deveria incluir **trade-off explícito**: aceitar latência 2x maior para queries não-inglesas como preço do fairness, ou manter um índice separado por idioma.

- **Model Choice**: O relatório não avalia a **diversidade de modelos** disponíveis para usuários não-anglófonos. A configuração default aponta para OpenAI, mas modelos como Qwen (Alibaba), Yi (01.AI), e Llama 3.1 8B têm melhor suporte multilíngue nativo. A recomendação de Responsible AI deveria incluir **model cards** para cada provider, documentando cobertura linguística, bias conhecido, e limitações — exigência do EU AI Act Art. 13.

- **Fallbacks**: A falta de scanner PII (RAI-003) é classificada como HIGH, mas o fallback proposto é "regex-based PII detector" — que é exatamente o que o relatório de segurança mostrou ser insuficiente (V-MED-004, V-MED-005). Do ponto de vista de arquitetura LLM, o fallback correto é uma **cascata**: (1) regex rápido para padrões conhecidos, (2) entropia para secrets genéricos, (3) LLM pequeno (`gpt-5.2`) para detecção de PII estrutural em contexto. A recomendação de Responsible AI deveria ser específica sobre essa cascata, não só "implementar regex".

- **Evaluation**: O relatório propõe testes de fairness (RAI-002) mas não define métricas. Para LLM retrieval, as métricas padrão são: **Disparate Impact Ratio** (ratio de resultados relevantes para grupo A vs grupo B), **Equal Opportunity** (true positive rate balanceado), e **Calibration** (confiança alinhada com acurácia). Essas métricas deveriam ser calculadas automaticamente no CI para cada mudança no ranker. O relatório deveria recomendar um crate `brainiak-fairness-metrics` com essas implementações.

- **Integration**: A recomendação de i18n (RAI-012) é necessária mas insuficiente. Para um sistema AI-native, i18n não é só tradução de UI — é **adaptação do prompt de sistema** por idioma. O prompt "You are a helpful coding assistant" em inglês pode ser traduzido literalmente para português, mas o tom, formalidade, e expectativas culturais diferem. Recomendo que o relatório inclua **prompt localization** como requirement: cada persona de agente (`SafeCoder`, `ContextLibrarian`, etc.) deve ter variantes de prompt validadas por falantes nativos, não tradução automática.

- **What was missed**: O relatório Responsible AI não aborda **bias de tooling** — a ferramenta assume que todos os usuários têm acesso a GPUs para modelos locais (Ollama) e conhecimento técnico para configurar providers. Usuários em regiões com baixa conectividade ou hardware limitado ficam excluídos. Recomendo adicionar **modo lightweight** que use apenas BM25 (sem embeddings) e modelos CPU de 7B params, garantindo funcionalidade básica sem GPU. Outra omissão é **auditoria de bias em tempo real**: o dashboard deveria mostrar um "Fairness Panel" que exibe métricas de retrieval por idioma, região, e tipo de arquivo em tempo real, permitindo que usuários identifiquem quando o sistema está sendo injusto. Finalmente, não há menção a **consentimento para dados de treinamento** — quando o sistema envia dados para OpenAI/Anthropic, os termos de uso desses providers permitem re-treinamento. O relatório deveria recomendar **opt-out explícito** de treinamento via headers de API (`X-OpenAI-Opt-Out`, etc.) e documentação clara para o usuário.

---
*Cross-review acrescentado por `ai-architect` em 2026-06-12.*

---

## Cross-Review: Security Lens

### Review do Relatório SE: Responsible AI (Responsible AI Audit)

O SE: Responsible AI produziu um relatório rigoroso sobre viés, fairness, transparência, privacidade, acessibilidade e inclusão. Do ponto de vista da segurança, este relatório é duplamente valioso: ele mapeia superfícies de ataque que os agentes de segurança tradicionais frequentemente ignoram, como viés linguístico e discriminação algorítmica. No entanto, há lacunas de segurança que precisam ser destacadas para garantir que as correções de RAI não introduzam novos riscos.

**Security implications das recomendações do Responsible AI:**

- **RAI-001 (Stop words em inglês):** A recomendação de adicionar listas de stop words por locale introduz um vetor de **supply chain attack**. Se os arquivos de stop words forem carregados de pacotes npm ou crates externos não auditados, um atacante pode injetar palavras que manipulem o ranking BM25 para suprimir ou promover arquivos específicos. A recomendação deveria exigir que todas as listas de stop words fossem embedded no binário (`rust-embed` ou `const` arrays), não carregadas em runtime de fontes externas.
- **RAI-002 (BitNet ONNX):** A substituição do classificador heurístico por um modelo ONNX aumenta a superfície de ataque de **model poisoning**. O Responsible AI não menciona que modelos ONNX podem conter opset maliciosos (e.g., `Loop`, `If` com side effects) que executam código arbitrário durante inference. A segurança exige sandboxing do runtime ONNX (`ort` com `SessionOptions::enable_mem_pattern` desligado e execução em processo separado).
- **RAI-003 (PII scanner):** Embora essencial para GDPR, implementar regex-based PII detection pode ser explorado por um atacante via **ReDoS (Regular Expression Denial of Service)**. O Responsible AI não avalia a complexidade temporal das regex propostas. Um atacante que controle o conteúdo do workspace pode inserir strings cuidadosamente projetadas para causar backtracking exponencial no PII scanner, transformando uma feature de privacidade em um vetor DoS.

**Vulnerabilidades não mencionadas pelo Responsible AI:**

1. **Prompt injection via conteúdo indexado não-inglês:** O auditor identifica o viés linguístico, mas não o risco de segurança associado. Um repositório com comentários em russo ou chinês pode conter instruções de jailbreak que o classificador heurístico (ou mesmo o futuro modelo ONNX) não detecta por falta de treinamento multilíngue. Isso é um vetor OWASP LLM01 não mapeado pelo RAI.

2. **Cross-workspace isolation visual:** O RAI nota que o Dashboard não distingue visualmente dados intra vs. inter-workspace (seção 4.4), mas classifica isso como LOW. Sob a ótica de segurança, isso é um risco de **UI spoofing/confusion** que pode levar um usuário a revelar dados sensíveis ao context pack errado. Deveria ser MED-HIGH.

3. **Consent para importação de conversas:** O RAI identifica a falta de consentimento (seção 4.3) como gap GDPR, mas não como vetor de **data exfiltration**. Se o Brainiak estiver rodando em um ambiente corporativo, a importação automática de logs de chat pode capturar conversas de outros usuários do mesmo sistema, incluindo PII de terceiros sem consentimento. Isso é tanto um problema de compliance quanto de insider threat.

**Supply chain & Attack Surface:**

- A recomendação de adotar `react-i18next` (RAI-012) adiciona uma dependência npm ao Dashboard. Cada nova dependência aumenta a superfície de ataque de supply chain. O RAI não recomenda pinning de versão ou SRI para recursos de i18n.
- A implementação de `detect-secrets` (implícita em RAI-003) pode depender de regras de comunidade que não são criptograficamente verificáveis. Um modelo Zero Trust exigiria que todas as regras PII fossem assinadas pelo mantenedor do projeto.

**Data flows sensíveis:**

- O RAI corretamente preocupa-se com a retenção indefinida de conversas (seção 4.2), mas não discute o fluxo de **dados sensíveis através do classificador BitNet**. Quando o classificador envia o texto da tarefa para um modelo remoto (em modo híbrido), o texto pode conter descrições de vulnerabilidades ou código proprietário. Isso é um canal de exfiltração de dados sensíveis que não está mapeado no Data Flow Analysis do RAI.

**Compliance (GDPR, OWASP, SOC2):**

- O mapeamento GDPR do RAI é excelente, mas não conecta os artigos aos controles SOC2. Por exemplo, Art. 32 (Segurança do Processamento) requer controles técnicos e organizacionais — o RAI menciona AES-256-GVM para backups, mas não cita a falta de TLS na API (OWASP A02) como gap GDPR.
- O RAI mapeia Art. 22 (Decisões automatizadas), mas não menciona que o **BitNet classifier pode ser considerado profiling sob GDPR** se usado para categorizar tarefas de desenvolvedores e inferir habilidades ou performance. Isso tem implicações de compliance que vão além de "transparência".

**Zero Trust Assessment:**

- O relatório do RAI assume **confiança no usuário final** quando propõe "human-in-the-loop" (RAI-013). Em um modelo Zero Trust, o loop humano é uma compensação, não uma garantia. O RAI deveria propor que o `Ask` decision também exigisse autenticação reforçada (e.g., TOTP ou hardware key) para ferramentas destrutivas (`write_file`, `run_task`), não apenas um clique de aprovação.
- A recomendação de retenção de dados (RAI-009) propõe `cron purge`, mas não menciona que um processo cron é um novo processo com seus próprios riscos de escalonamento de privilégios e acesso ao sistema de arquivos.

**AppSec Implications:**

- As correções de acessibilidade (ARIA labels, focus management) introduzem código JavaScript adicional no Dashboard. Cada handler de evento de teclado (`onKeyDown`, `onKeyUp`) é um potencial vetor de XSS se os dados renderizados não forem escapados corretamente. O RAI não recomenda Content Security Policy ou sanitização adicional para os novos componentes acessíveis.
- A adição de `aria-live` regions (RAI-010) pode ser explorada para **data exfiltração via screen reader** em um cenário de ataque sofisticado (anúncio de dados sensíveis em região live sem controle de visibilidade).

**Conclusão:** O relatório do SE: Responsible AI é indispensável para garantir que o Brainiak seja ético e inclusivo. Toda recomendação de RAI deve, no entanto, passar por um **gate de segurança** antes da implementação. Recomendo que a equipe crie uma matriz de risco conjunta RAI×Security para cada item do backlog, priorizando aqueles que resolvam gaps de compliance (GDPR Art. 32, OWASP LLM Top 10) sem introduzir novas dependências não auditadas.

---

*Cross-review produzido por SE: Security em 2026-06-12.*
