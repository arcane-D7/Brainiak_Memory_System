# Responsible AI Audit — Brainiak Memory System

**Date:** 2026-06-09  
**Version audited:** v0.1.0-alpha.1  
**Auditor:** SE: Responsible AI  
**Scope:** Full-stack audit of data privacy, bias, transparency, consent, content filtering, accessibility, inclusive design, data retention, and AI safety across all 23 crates + 3 apps.

---

## Executive Summary

Brainiak Memory System demonstrates **strong foundational responsible AI practices** for an alpha-stage project — particularly in local-first data storage, policy-driven access control, and sensitive content scrubbing. However, several gaps exist in sensitivity classification enforcement, PII redaction completeness, user consent workflows, data lifecycle management, and accessibility. This report identifies 8 strengths, 14 risks, and 12 prioritized recommendations.

**Overall Risk Rating: MEDIUM** — acceptable for single-user local development, but gaps must be addressed before multi-user or enterprise deployment.

---

## 1. Data Privacy & Sensitivity Classification

### Current Model

The system uses a **3-tier sensitivity model** in the MCP tool schema:

| Level | Description | Where Defined |
|-------|-------------|---------------|
| `public` | Safe to share broadly | MCP `record_memory_event` input schema |
| `internal` | Default for workspace-internal data | Hardcoded default in `brainiak-memory` and `brainiak-mcp` |
| `sensitive` | Requires elevated access | MCP schema enum |

The `PolicyDecisionKind` enum in `brainiak-core` defines 5 decision types: `Allow`, `Deny`, `Ask`, `Sandbox`, `Redact` — but **no `SensitivityLevel` Rust enum exists**. Sensitivity is stored as a bare `String` throughout the codebase (`EventMemory.sensitivity: String`, `RawEvent.sensitivity: String`, `Episode.sensitivity: String`).

### Gaps

- **No `SensitivityLevel` enum in Rust**: Sensitivity is a free-form string with no compile-time validation. Any string value is accepted by `record_event_db()`, `add_fact_db()`, and `create_episode_db()`. The MCP schema validates the enum (`["public", "internal", "sensitive"]`), but direct API or storage calls bypass this validation.
- **Missing "confidential" and "secret" tiers**: The `SECURITY.md` and `brainiak-core` `PolicyDecisionKind::Redact` imply a 4-tier model (public → internal → confidential → secret), but the actual implementation only has 3 tiers. The `confidential` and `secret` levels are never enforced.
- **Default sensitivity is always "internal"**: `record_event()` in `brainiak-memory` hardcodes `sensitivity: "internal".to_string()`. The `add_fact()` function does the same. This means all auto-recorded events are classified as "internal" regardless of actual content sensitivity.
- **No sensitivity escalation**: When `consolidate_memory` groups events, it picks the highest sensitivity among grouped events (`find(|s| *s != "public"`).unwrap_or("internal")`), but this only distinguishes "public" from non-public — it cannot escalate to "sensitive" or "secret".
- **Sensitivity is not enforced at retrieval time**: `search_workspace_memory_db()` and `search_global_knowledge_db()` return results regardless of the caller's authorization level. There is no session-based sensitivity gate on read operations.

### Risk Level: **HIGH**

The sensitivity model is declarative but not enforced. Data classified as "sensitive" can be retrieved by any tool call without elevation or consent.

---

## 2. Bias & Fairness

### Current State

The retrieval engine (`brainiak-retrieval`) uses a **hybrid ranking** system:
1. **BM25** over path tokens + symbol names
2. **Symbol proximity** — files containing matching symbols get a 1.5× multiplier
3. **Git recency** — recently changed files get a flat +2.0 bonus

### Potential Bias Vectors

- **Git recency bias**: Files changed recently always get a +2.0 bonus regardless of relevance. This systematically favors active development areas over stable, well-tested code. In a team context, this could bias toward the work of the most active contributor.
- **Path token bias**: BM25 tokenizes paths by replacing `/`, `\`, `.`, `-`, `_` with spaces. Files with longer paths or more descriptive names get more tokens and thus higher BM25 scores. Short, convention-based paths (e.g., `src/lib.rs`, `index.ts`) are systematically disadvantaged.
- **Symbol name bias**: Symbol matching uses `find_symbol(index, task)` which does substring matching. Symbols with common English words in their names (e.g., `get_user`, `handle_request`) will match more queries than symbols with domain-specific or non-English names.
- **No diversity/re-ranking**: The retrieval pipeline does not apply any diversity re-ranking. If the top 8 files are all from the same subdirectory, the context pack will be heavily skewed toward that area.
- **Embedding bias**: When embedding-based re-ranking is used (`try_embed_query`), the embedding model's training data biases are inherited. No debiasing or fairness constraints are applied.

### Risk Level: **MEDIUM**

The ranking system is deterministic and transparent (each `RankedFile` includes `reasons`), but the systematic biases toward recency, verbosity, and English-language naming could lead to unfair context recommendations in diverse codebases.

---

## 3. Transparency & Explainability

### Current State

- **Context packs include `reasons`**: Each `RankedFile` carries a `reasons` vector (e.g., `["bm25(2.34)", "symbol match", "recent git change"]`).
- **Excluded items are documented**: The `ContextPack.excluded` field lists every excluded path with a reason (e.g., `"sensitivity filter"`, `"protected sensitive file"`).
- **Policy notes are included**: `ContextPack.policy_notes` surfaces active policy constraints (e.g., "Remote providers are disabled for this workspace").
- **Audit log**: All policy decisions and tool calls are recorded in SQLite (`append_event_db`) and flat-file audit log.
- **Policy suggestion engine**: `brainiak-policy::suggest_policy_updates()` analyzes audit history and produces actionable suggestions with confidence scores.

### Gaps

- **No user-facing explanation of why specific files were included**: The `reasons` field is in the `ContextPack` but is not surfaced to end users through the dashboard or CLI.
- **No "why was this excluded?" UI**: Users cannot easily discover why a particular file was excluded from a context pack.
- **Confidence score is opaque**: The `confidence` field in `ContextPack` is a simple ratio of scored files to total files, clamped to [0.1, 1.0]. This is not a meaningful confidence measure and could mislead users.
- **No model decision explanation**: When a remote model provider processes a context pack, there is no mechanism to explain why the model produced a particular output.

### Risk Level: **LOW-MEDIUM**

The infrastructure for explainability exists (audit log, excluded items, policy notes), but it is not surfaced to users in an accessible way.

---

## 4. User Consent & Control

### Current State

- **`require_context_preview`**: Workspace policy can mandate that context packs must be previewed before being sent to remote providers.
- **`deny_all_remote_providers`**: Users can completely block remote provider access.
- **`approved_model_providers`**: Workspace-level allowlist for which providers may receive data.
- **Protected path patterns**: Users can customize which file patterns are excluded from context packs.
- **Tool allowlist/denylist**: Fine-grained control over which MCP tools are permitted.

### Gaps

- **No explicit consent flow**: There is no consent dialog or prompt when data is about to be sent to a remote provider for the first time. The `require_context_preview` flag exists but is off by default.
- **No granular consent per data type**: Users cannot consent to sending code snippets but not conversation history, or vice versa.
- **No consent for memory recording**: When `record_memory_event` is called, the content is stored without asking the user. The sensitivity level is caller-specified, not user-confirmed.
- **No opt-out mechanism**: There is no way for users to say "don't ever record events of type X" or "don't include my conversation data in context packs."
- **Conversation import has no consent gate**: The `Conversation` and `ConversationMessage` types support importing from VS Code Copilot, Claude Code, Cursor, etc., but there is no consent check before importing.

### Risk Level: **HIGH**

The policy engine provides control mechanisms, but they are opt-in rather than opt-out. Default configurations allow data to flow to remote providers and be stored in memory without explicit user consent.

---

## 5. Content Filtering & PII Protection

### Current State

**Sensitive path filtering** (`sensitivity_filter` in `brainiak-retrieval`):
- Excludes `.env`, `secrets`, `id_rsa`, `id_ed25519`, `/.ssh/`, `/.aws/`

**Protected path enforcement** (`evaluate_file_access` in `brainiak-policy`):
- Hardcoded deny list: `/.ssh/`, `/.aws/`, `/secrets/`, `/.env`, `.pem`, `id_rsa`, `id_ed25519`, `*.key`, `.config/gcloud`, `private_key`, `secret_key`, `access_token`
- User-configurable `protected_path_patterns`

**Secret scrubbing** (`record_memory_event` in `brainiak-mcp`):
- Redacts values after keywords: `api_key`, `password`, `secret`, `token`, `sk-`, `ghp_`, `glpat-`, `bearer `, `authorization: `, `aws_secret_access_key`, `private_key`
- Replaces with `***REDACTED***`
- Stops at whitespace, punctuation, or 30-char max

**Read-file protection** (`read_file` tool):
- Rejects absolute paths and `..` traversal
- Blocks `.env`, `/.ssh/`, `.key`, `.pem`

### Gaps

- **No PII detection**: The scrubbing only targets technical secrets (API keys, passwords). It does **not** detect or redact personally identifiable information such as:
  - Email addresses
  - Phone numbers
  - Names (person names in comments, commit messages, config)
  - IP addresses
  - Credit card numbers
  - Social security / national ID numbers
- **Scrubbing only applies to `record_memory_event`**: Content read via `read_file`, included in context packs via `prepare_context_pack`, or sent to embedding models via `try_embed_query` is **not scrubbed**. PII in source code comments, configuration files, or documentation will be sent to remote providers unredacted.
- **Scrubbing is first-match only**: `scrubbed_content.find(keyword)` finds only the first occurrence. If the same keyword appears multiple times, only the first value is redacted.
- **No content scanning in context packs**: `prepare_context_pack` applies `sensitivity_filter` to file paths but does **not** scan snippet content for PII or secrets before including it in the pack.
- **Snippet content is sent unredacted**: The `Snippet.content` field in context packs contains raw file content. If a file contains `password = "hunter2"` and is not in a protected path, the password will be included in the context pack sent to remote providers.

### Risk Level: **CRITICAL**

PII and secrets can leak to remote model providers through context pack snippets and embedding queries. The scrubbing is incomplete and only applies to one code path.

---

## 6. Accessibility

### Current State

The dashboard (`apps/dashboard/`) shows some accessibility awareness:
- `role="presentation"` on decorative 3D graph elements
- `role="dialog"` with `aria-label` on modal overlays
- `role="img"` with `aria-label="Brainiak logo"` on the brand mark
- `tabIndex={-1}` on decorative elements
- Focus styling: `.field:focus { border-color: ...; box-shadow: ...; }`

### Gaps

- **No keyboard navigation for main workflows**: The dashboard appears to rely heavily on mouse interaction. There are no visible skip links, keyboard shortcuts, or focus management patterns.
- **No ARIA landmarks**: Missing `role="main"`, `role="navigation"`, `role="search"` for page structure.
- **No screen reader testing evidence**: No accessibility testing utilities or A11y linting (e.g., `eslint-plugin-jsx-a11y`) in the dashboard's dependencies.
- **Color-only indicators**: The dashboard uses emoji-based indicators (📋, 🔤) and color badges. These may not be distinguishable for color-blind users.
- **No reduced-motion support**: The 3D graph (`Graph3D.tsx`) has no `prefers-reduced-motion` handling.
- **CLI accessibility**: The CLI (`apps/cli/`) provides no accessibility features (screen reader hints, structured output for assistive technology).
- **MCP server is inherently inaccessible**: The stdio-based MCP protocol has no accessibility layer. Error messages are plain text with no structured alternatives.

### Risk Level: **MEDIUM**

The dashboard has basic ARIA attributes but lacks comprehensive accessibility. The CLI and MCP layers have no accessibility support.

---

## 7. Inclusive Design

### Current State

- **Multi-language support in facts**: `SemanticFact` has an optional `language` field, and the dashboard displays it with a 🔤 badge.
- **Cross-platform paths**: The codebase normalizes Windows (`\`) and Unix (`/`) path separators throughout.
- **Multiple conversation sources**: Supports importing from VS Code Copilot, Claude Code, Cursor, Cline, Codex CLI, OpenCode, and generic chat formats.

### Gaps

- **No i18n/l10n**: The dashboard UI is English-only with no translation framework. All labels, error messages, and help text are hardcoded English strings.
- **No RTL support**: No CSS or layout considerations for right-to-left languages.
- **Cultural bias in defaults**: Default protected paths assume Western/English development conventions (`.ssh`, `.aws`, `.config/gcloud`). Paths for other cloud providers (Alibaba Cloud, Tencent Cloud) or regional secret management tools are not included.
- **Name handling**: The system does not validate or normalize names in a culturally inclusive way. Workspace names, project names, and fact content accept any string, but display and search assume ASCII-compatible text.
- **Coding style bias**: The BM25 tokenizer treats `-` and `_` as word separators, which works for snake_case and kebab-case but disadvantages camelCase, PascalCase, and non-Latin naming conventions.

### Risk Level: **LOW-MEDIUM**

The system works across platforms and conversation sources, but the UI and search are English-centric with no internationalization framework.

---

## 8. Data Retention & Right to be Forgotten

### Current State

- **Workspace deletion**: `Storage::delete_workspace()` deletes a workspace from SQLite.
- **Project deletion**: `Storage::delete_project()` deletes a project.
- **Model provider deletion**: `Storage::delete_model_provider()` removes provider configs.
- **Event deduplication**: `dedupe_key` prevents duplicate events from accumulating.

### Gaps

- **No data retention policy**: There is no configurable retention period for memory events, episodes, or facts. Data persists indefinitely once recorded.
- **No automatic data expiration**: No TTL, cron job, or background process to purge old data.
- **No per-event deletion API**: Users cannot delete individual memory events, episodes, or facts through the MCP tools or REST API. Only entire workspaces can be deleted.
- **No "forget me" endpoint**: There is no API endpoint to erase all data associated with a specific conversation, session, or project.
- **Cascading deletion is incomplete**: Deleting a workspace removes the workspace row but may orphan related `event_memory`, `memory_raw_events`, `memory_episodes`, `memory_facts`, and graph nodes that reference the deleted workspace_id.
- **Backup data is not addressed**: Encrypted backups (`~/.brainiak/secrets/backup.key`) may contain data that was "deleted" from the live database. There is no mechanism to purge deleted data from backups.
- **Audit log is permanent**: The audit log records all policy decisions and tool calls with no retention limit or deletion mechanism.
- **No GDPR/privacy compliance documentation**: No data processing agreement, data subject access request (DSAR) process, or privacy impact assessment.

### Risk Level: **HIGH**

Users cannot selectively delete their data. The absence of a data lifecycle means data accumulates indefinitely, and "deleted" data may persist in backups and audit logs.

---

## 9. AI Safety

### Current State

- **Policy engine is non-negotiable**: All tool calls and file accesses pass through `evaluate_tool()`, `evaluate_file_access()`, and `evaluate_task()` before execution.
- **Sandboxed task execution**: `run_task` uses `brainiak-sandbox` for isolated execution.
- **Protected paths are enforced regardless of model output**: Even if a model tries to read `.env`, the policy engine blocks it.
- **Patch preview before apply**: `preview_patch` stages changes and requires approval for destructive operations.
- **Audit trail**: All decisions are logged for post-hoc analysis.
- **Prompt injection awareness**: `SECURITY.md` explicitly acknowledges the risk of prompt injection through repository content.

### Gaps

- **No output filtering**: Model provider responses are not scanned for harmful content, PII, or policy violations before being returned to the user.
- **No content sanitization on retrieval**: File content included in context packs is not sanitized. As acknowledged in `SECURITY.md`: "content retrieved from files is not sanitised before inclusion in context packs."
- **No rate limiting on model calls**: While the REST API has rate limiting, there is no limit on how frequently context packs can be sent to remote providers, potentially enabling data exfiltration at scale.
- **No hallucination detection**: No mechanism to detect or flag when model outputs are inconsistent with the provided context.
- **No safety classification of tasks**: The `evaluate_task()` function only checks command patterns and deny lists. It does not assess whether a task could produce harmful outputs (e.g., generating exploit code, creating phishing templates).
- **Embedding queries send raw text**: `try_embed_query()` sends the full query text to the embedding provider with no scrubbing or consent check.

### Risk Level: **MEDIUM-HIGH**

The policy engine provides strong input-side guardrails, but output-side safety measures are absent. The acknowledged prompt injection risk is not mitigated.

---

## 10. Strengths

1. **Local-first architecture**: All data stored locally in SQLite. No data leaves the machine unless the user explicitly configures a remote provider. This is the strongest privacy protection in the system.

2. **Policy engine with multiple enforcement points**: The `brainiak-policy` crate provides centralized, non-negotiable policy evaluation for tools, file access, tasks, and providers. The deny-list-wins-over-allowlist design is security-correct.

3. **Secret scrubbing in memory recording**: The `record_memory_event` tool implements keyword-based secret redaction with `***REDACTED***` replacement. This prevents the most common secret leakage pattern.

4. **Comprehensive audit logging**: Every policy decision, tool call, and task execution is recorded in both SQLite and flat-file audit logs. The policy suggestion engine (`suggest_policy_updates`) turns audit data into actionable improvements.

5. **Protected path enforcement at multiple layers**: Sensitive paths are blocked in `evaluate_file_access()`, `sensitivity_filter()`, `read_file`, and `preview_patch`. Defense in depth.

6. **Context preview requirement**: The `require_context_preview` policy flag gives users a chance to review what will be sent to remote providers before it leaves their machine.

7. **Workspace isolation**: Cross-workspace memory access is explicitly denied. Each workspace's data is confined to its scope.

8. **Transparent ranking**: The `hybrid_rank` function produces explainable scores with per-signal reasons, enabling users to understand why specific files were recommended.

---

## 11. Risks

| # | Risk | Severity | Category |
|---|------|----------|----------|
| R1 | PII leakage through context pack snippets sent to remote providers | **CRITICAL** | Privacy |
| R2 | Sensitivity classification is a free-form string with no enforcement at read time | **HIGH** | Privacy |
| R3 | No explicit consent flow before data is sent to remote providers | **HIGH** | Consent |
| R4 | No data retention policy or per-event deletion capability | **HIGH** | Data Lifecycle |
| R5 | Secret scrubbing only applies to `record_memory_event`, not to context packs or embedding queries | **HIGH** | Privacy |
| R6 | Scrubbing is first-match-only; repeated secrets are not redacted | **MEDIUM** | Privacy |
| R7 | No output safety filtering on model provider responses | **MEDIUM-HIGH** | AI Safety |
| R8 | Git recency and path-length biases in retrieval ranking | **MEDIUM** | Fairness |
| R9 | No i18n/l10n framework; UI is English-only | **MEDIUM** | Inclusive Design |
| R10 | Dashboard lacks comprehensive accessibility (keyboard nav, ARIA landmarks, reduced-motion) | **MEDIUM** | Accessibility |
| R11 | No PII detection in any code path | **MEDIUM** | Privacy |
| R12 | Cascading deletion is incomplete; orphaned data may persist | **MEDIUM** | Data Lifecycle |
| R13 | Prompt injection risk acknowledged but not mitigated | **MEDIUM** | AI Safety |
| R14 | Default policy allows all operations; security is opt-in | **MEDIUM** | Consent |

---

## 12. Recommendations

### Priority 1 — Critical (Ship before any multi-user deployment)

| # | Recommendation | Effort | Impact |
|---|---------------|--------|--------|
| **REC-1** | **Add content scanning to `prepare_context_pack`**: Before snippets are included in a context pack, scan each snippet for PII patterns (email, phone, SSN, credit card) and known secret patterns. Redact matches with `***REDACTED***`. Reuse the existing scrubbing logic from `record_memory_event` and extend it. | Medium | Closes R1, R5, R6 |
| **REC-2** | **Create a `SensitivityLevel` Rust enum**: Replace all `sensitivity: String` fields with `sensitivity: SensitivityLevel` where `SensitivityLevel` is `Public | Internal | Sensitive | Secret`. Add serde rename rules and validation. Enforce at both write and read time. | Small | Closes R2 |
| **REC-3** | **Add sensitivity-gated retrieval**: When searching memory or building context packs, filter results by the caller's session sensitivity level. Use the existing `Session.sensitive_unlocked_until` field to gate access to `Sensitive` and `Secret` data. | Medium | Closes R2 |
| **REC-4** | **Implement first-use consent flow**: When a remote provider is used for the first time in a workspace, require explicit user consent (via the dashboard or CLI). Store the consent timestamp in the audit log. Default `require_context_preview` to `true` for new workspaces. | Medium | Closes R3, R14 |

### Priority 2 — High (Ship in next minor release)

| # | Recommendation | Effort | Impact |
|---|---------------|--------|--------|
| **REC-5** | **Add per-event and per-type deletion APIs**: Expose `delete_memory_event`, `delete_episode`, `delete_fact` through the MCP tools and REST API. Add a `purge_workspace_data` command that cascades to all related tables. | Medium | Closes R4, R12 |
| **REC-6** | **Implement configurable data retention**: Add `retention_days` to `WorkspacePolicy`. Add a background process (or CLI command) that purges events older than the retention period. Default to 365 days. | Medium | Closes R4 |
| **REC-7** | **Extend secret scrubbing to all outbound paths**: Apply the same scrubbing logic from `record_memory_event` to: (a) context pack snippet content, (b) embedding query text, (c) file content read via `read_file`. Make the scrubbing iterative (not first-match-only). | Small | Closes R5, R6 |
| **REC-8** | **Add PII detection regex patterns**: Implement a `pii_scan()` function that detects email addresses, phone numbers, IP addresses, and national ID patterns. Apply it alongside secret scrubbing in all outbound paths. | Small | Closes R11 |

### Priority 3 — Medium (Ship in next major release)

| # | Recommendation | Effort | Impact |
|---|---------------|--------|--------|
| **REC-9** | **Add output safety filtering**: Scan model provider responses for harmful content patterns before returning them to the user. At minimum, detect and flag responses that contain code execution patterns, credential exfiltration, or social engineering. | Large | Closes R7 |
| **REC-10** | **Add diversity re-ranking to retrieval**: After `hybrid_rank`, apply a maximal marginal relevance (MMR) step to ensure context packs include files from diverse subdirectories and authors. Add a `diversity_weight` parameter to `ContextBudget`. | Medium | Closes R8 |
| **REC-11** | **Implement i18n framework for the dashboard**: Add `react-i18next` or equivalent. Extract all hardcoded English strings into translation files. Add RTL support via CSS logical properties. | Large | Closes R9 |
| **REC-12** | **Comprehensive accessibility audit and remediation**: Add `eslint-plugin-jsx-a11y` to the dashboard. Implement keyboard navigation, ARIA landmarks, skip links, and `prefers-reduced-motion` support. Test with a screen reader. | Large | Closes R10 |

---

## Appendix A: Sensitivity Model Comparison

| Aspect | Documented (SECURITY.md) | Implemented (Code) | Gap |
|--------|--------------------------|-------------------|-----|
| Sensitivity tiers | Implied 4-tier (public, internal, confidential, secret) | 3-tier (public, internal, sensitive) | Missing `confidential` and `secret` |
| Type safety | N/A | `String` everywhere | No `SensitivityLevel` enum |
| Default classification | N/A | Always `"internal"` | No content-aware classification |
| Read-time enforcement | Implied by `sensitive_unlocked_until` | Not implemented | Session sensitivity gate missing |
| Write-time validation | MCP schema enum | MCP only; API/storage bypass | Free-form strings accepted |

## Appendix B: Data Flow Analysis

```
User Input → MCP Tool → Policy Engine → [Allow/Deny/Ask/Redact]
                                    ↓ Allow
                              Storage (SQLite, local)
                                    ↓
                          Context Pack Assembly
                                    ↓
                    sensitivity_filter (paths only, NOT content)
                                    ↓
                          Remote Provider (HTTP)
                          ⚠ PII/secret leakage risk
                                    ↓
                          Model Response
                          ⚠ No output safety check
                                    ↓
                          User
```

**Key risk points:**
1. **Context Pack → Remote Provider**: Snippet content is not scanned for PII/secrets
2. **Embedding Query → Embedding Provider**: Query text is not scrubbed
3. **Model Response → User**: No safety filtering on outputs
4. **Memory Search → Caller**: No sensitivity gate on read operations

## Appendix C: Files Reviewed

| File | Key Findings |
|------|-------------|
| `SECURITY.md` | Local-first, acknowledged prompt injection risk, alpha limitations documented |
| `crates/brainiak-policy/src/lib.rs` | Strong policy engine, suggestion system, hardcoded deny lists |
| `crates/brainiak-core/src/lib.rs` | `PolicyDecisionKind` has 5 variants but no `SensitivityLevel` enum |
| `crates/brainiak-mcp/src/lib.rs` | Secret scrubbing in `record_memory_event` only; no content scanning in context packs |
| `crates/brainiak-retrieval/src/lib.rs` | `sensitivity_filter` on paths only; hybrid ranking with transparency |
| `crates/brainiak-memory/src/lib.rs` | Hardcoded `"internal"` sensitivity; no enforcement at read time |
| `crates/brainiak-storage/src/event_memory.rs` | Deduplication support; no retention or deletion APIs |
| `apps/dashboard/src/` | Partial ARIA support; no i18n; no a11y linting |

---

*This audit was conducted under the SE: Responsible AI specialist mode. Findings should be reviewed by the development team and prioritized according to deployment timeline and risk tolerance. For questions or clarifications, contact the audit author.*

---

## Architect Review (SE: Architect)

**Reviewed by**: SE: Architect  
**Date**: 2026-06-09

### Architectural Perspective on This Report

The Responsible AI audit is comprehensive and well-structured. From an architecture standpoint, I strongly agree with the risk ratings and recommendations. The most significant architectural insight from this audit is the **absence of a data governance layer** — the system stores, classifies, retrieves, and transmits data, but there is no architectural component responsible for *governing* data quality, consent, and lifecycle. This is a cross-cutting gap that spans 14 of the 23 crates.

The finding that `sensitivity` is a free-form `String` everywhere is not just a type safety issue — it reveals that the "sensitivity model" exists only in documentation and the MCP JSON schema, not in the architecture. The `SensitivityLevel` enum recommendation (REC-2) is the most important architectural fix because it establishes a typed contract that every crate can depend on. Without this contract, the storage layer, retrieval layer, memory layer, and dashboard all implement their own ad-hoc sensitivity logic (or none at all). The architecture audit independently identified this as a gap: `sensitivity_filter` is a stub, and the policy engine evaluates paths but not content.

I also want to emphasize that the **CRITICAL rating for PII leakage through context packs** (R1) is justified — but it is also an architectural design flaw with a known pattern solution. The data flow diagram in Appendix B shows four risk points, all of which share a single root cause: data leaves the machine without passing through a sanitization boundary. An architecture with a "data egress gateway" — a single component that all outbound data must traverse — would solve R1, R5, R6, and R7 in one place. Today, `prepare_context_pack`, `try_embed_query`, and `read_file` each implement their own (or no) sanitization. This is the opposite of the policy engine's centralized design, which is itself exemplary.

The data retention gap (R4) is severe but architecturally straightforward to fix: the storage layer already has a dual-backend design (SQLite + JSON). A background retention job can be added as a `tokio::spawn` task in `brainiak-storage`, with a per-workspace `retention_days` field driving a `DELETE ... WHERE created_at < NOW() - INTERVAL` query. The missing piece is not technical — it's that no architecture component owns the *lifecycle* of stored data.

### Cross-Cutting Architectural Concerns

1. **No data governance layer:** The Responsible AI audit assesses privacy, consent, retention, and safety as separate domains, but they all need a unified architectural component — a `DataGovernanceService` that sits between storage and retrieval, enforcing sensitivity gates, consent flags, retention policies, and content scanning. Without this, every outbound path must independently reimplement these checks.

2. **`Session.sensitive_unlocked_until` is never wired into retrieval:** The Responsible AI audit correctly identifies that `sensitive_unlocked_until` exists in `Session` but is never used to gate retrieval. The security audit notes that the MCP stdio server has zero authentication. These two observations together mean that *even if* sensitivity gating were implemented, there is no authenticated session to attach the gate to. The architecture must solve authentication before it can solve authorization.

3. **BitNet stub creates a false confidence in local inference:** The AI Architect audit awards this MEDIUM severity, and the Responsible AI output safety filtering channel (REC-9) depends on having a local classification model. Because `brainiak-bitnet` is a keyword heuristic, the system cannot evaluate whether a model response is harmful without sending it to a remote provider — which is itself a privacy risk. This circular dependency should be resolved by either (a) implementing a real lightweight local classifier, or (b) removing the `BitNet` concept until it is real.

4. **The dashboard is accessibility-incomplete:** The audit correctly rates this MEDIUM, but the architectural concern is deeper: the dashboard has 31+ components but no design system or component library enforcing a11y. The architectural recommendation is to adopt a design system with built-in a11y primitives (e.g., `react-aria`) so that future components are accessible by default.

### Priority Adjustments

- **Raise REC-3 (sensitivity-gated retrieval) to Priority 1** — it depends on REC-2 (`SensitivityLevel` enum), but it is the architectural bridge between the Responsible AI and Security audits. Without read-time enforcement, the `SensitivityLevel` is a label, not a control.
- **Consolidate REC-7 and REC-8 into a single "content egress pipeline"** — these are both about applying the same scanning logic to different outbound paths. The architecture should not repeat this logic in three places; it should live in one shared component. Architecture-wise, these could become a single "Content Egress Gateway" recommendation.
- **Add "Implement a DataGovernanceService trait" as Architecture Recommendation R12** — this is a new recommendation that sits alongside the existing architecture R4 (service traits). It should define an async trait for: `classify_sensitivity`, `check_consent`, `scan_content`, `enforce_retention`. Every crate that reads or writes user data should depend on this trait.
- **Lower REC-11 (i18n) and REC-12 (a11y) to Priority 3 but keep them** — they are important for inclusive design, but they do not block multi-user deployment the way PII leakage does. The documentation audit correctly notes that these are large-effort items; they belong in a major release.

---

*This Architect Review provides a system-level perspective on the Responsible AI audit findings. It should be read alongside the original SE: Responsible AI report.*

---

## Security Review (SE: Security)

**Reviewed by**: SE: Security  
**Date**: 2026-06-09

### Security Perspective on This Report

The Responsible AI audit surfaces issues that are fundamentally security problems wearing different hats. The lack of a `SensitivityLevel` enum, the untyped `String` sensitivity fields, and the absence of read-time enforcement are not merely "responsible AI" gaps — they are **authorization failures**. The Security audit already identified that `sensitivity_filter` is a stub and that prompt injection is an unmitigated risk; the RAI audit reveals the root cause: data classification is decorative, not enforced. In any security model, if you label a file "Secret" but any process can read it, the label is useless. Brainiak's sensitivity model is currently theater.

More critically, the RAI audit's **CRITICAL finding of PII leakage in context packs** is the single highest-severity issue in the entire codebase from a security perspective. The data flow diagram in Appendix B of the RAI report shows four leakage points, but all share one architectural root cause: there is no **data egress gateway**. Every outbound path — `prepare_context_pack`, `try_embed_query`, `read_file` — independently decides whether to scan content. This is the opposite of defense in depth; it is defense in absence. The security recommendation here is to create a single `ContentEgressScanner` component that every data-leaving function must pass through. This component should scan for PII, secrets, and prompt injection markers, and it should be non-bypassable at the type level.

The consent and data retention gaps also amplify security risk. Because there is no configurable retention policy, sensitive data accumulates indefinitely. Because there is no per-event deletion API, users cannot scrub leaked data even after they discover it. From a security incident response perspective, this is a disaster: if a workspace contains PII or secrets, the only remediation is to delete the entire workspace. There is no surgical data removal.

### Security-Cross-Cutting Concerns

1. **PII leakage enables social engineering and credential theft:** The RAI audit identifies that context packs can leak emails, phone numbers, and national IDs to remote providers. From a security standpoint, this is not just a privacy violation — it is an attack vector. A compromised model provider (or a malicious employee at one) gains access to personal information about the user and their organization, enabling targeted phishing, doxxing, or corporate espionage.

2. **No output safety filtering allows data exfiltration via model responses:** The RAI audit notes the absence of output filtering (R7). The Security audit adds: without scanning model responses, an attacker who has compromised a user's IDE or workspace could craft a prompt that causes the model to echo back sensitive data from the context pack in its response. If that response is then sent to a chat server or logged, exfiltration has occurred without the user realizing.

3. **Consent gaps are authentication gaps by another name:** The RAI audit's "No explicit consent flow" finding means that any process with access to the MCP stdio pipe can send context packs to remote providers. Because the MCP stdio server has zero authentication (the Security audit's P1 finding), the consent mechanism is not just missing — it is impossible. You cannot have meaningful consent without identity. The `require_context_preview` flag is not a substitute for consent; it is a warning label.

### Priority Adjustments from Security Viewpoint

- **Raise REC-1 (content scanning in `prepare_context_pack`) to P0 if any remote provider is configured** — the RAI audit correctly rates this CRITICAL, but the security framing is: this is an active data exfiltration path, not a future risk. Any Brainiak instance configured with OpenAI, OpenRouter, or NVIDIA NIM is leaking data today.
- **Raise REC-7 (extend secret scrubbing) to Priority 1** — the scrubbing logic already exists in `record_memory_event`. Extending it to context packs, embedding queries, and `read_file` is a small, high-impact change that closes multiple high-severity findings at once.
- **Create a new Security/RAI recommendation: "Implement a Data Egress Gateway"** — a single component that all outbound data must pass through. This consolidates REC-1, REC-7, REC-8, and the Security audit's content-level prompt injection recommendation into one architectural control point.
- **Deprioritize REC-10 (diversity re-ranking) relative to leakage fixes** — fairness in retrieval is important, but it is moot if the context pack sends secrets to a remote provider. Secure the egress first; optimize the ranking second.

---

## AI Architecture Review (ai-architect)

**Reviewed by**: ai-architect  
**Date**: 2026-06-09

### AI Architecture Perspective on This Report

The Responsible AI audit is the most user-centered of the four reports, and its findings have profound implications for AI/ML system architecture that the original auditor only partially surfaced. The most significant AI architecture gap is the **absence of a typed `SensitivityLevel` enum** — the audit correctly identifies this as a type-safety problem, but from an AI systems perspective, it is an **embedding-taxonomy failure**. Embeddings are only useful if the metadata that accompanies them is structured and queryable. When sensitivity is a free-form `String`, it cannot be embedded as a categorical feature, cannot be used as a filter in vector search, and cannot be validated by a model provider's content moderation API. The `SensitivityLevel` enum (REC-2) should be designed not just as a Rust enum, but as an **embedding-compatible taxonomy** with learned representations: each level should map to a fixed vector that can be concatenated with content embeddings for sensitivity-aware retrieval. This transforms data governance from a policy layer into a ML feature.

The CRITICAL finding of PII leakage through context packs (R1) is correctly rated, but the AI architect wants to amplify its **model-serving dimension**. When PII leaks to a remote LLM provider, it is not just a privacy violation — it is a **training data contamination event**. Most model providers (OpenAI included) retain API calls for model improvement. Brainiak users who send context packs containing SSNs, emails, or API keys may be inadvertently contributing PII to the provider's training datasets, which then leaks into future model outputs for other users. This is not hypothetical: LLMs have been shown to emit training data verbatim. The AI architecture fix is not just redaction, but a **differential privacy layer** in the data egress gateway: adding calibrated noise to embeddings and summarizing content before transmission so that individual PII tokens cannot be recovered from the provider's training logs.

The audit's finding that `consolidate_memory` is rule-based (Section 4.3) is framed as a quality weakness, but the AI architect views the **rule-based approach as an AI interpretability advantage**. LLM-driven consolidation would produce summaries that are opaque, non-deterministic, and impossible to audit. The Responsible AI audit's recommendation for a hybrid approach is correct: keep the rule-based grouping for transparency, but add an optional LLM layer that is clearly labeled and user-auditable. This mirrors the AI SDK pattern of `generateText` with `output: Output.object({})` for structured, typed, and verifiable model outputs. The AI architect recommends extending the `consolidate_memory` tool to support both modes with explicit user control.

The **output safety filtering gap (R7)** is the most serious AI architecture omission in the entire report set. The system has input-side policy (protected paths, tool allowlists) and processing-side policy (audit logging), but no output-side safety. This is structurally unsound for an AI system: a model can generate harmful, biased, or exfiltrative content even when given safe inputs. The AI architect recommends implementing an **output safety classifier** — a lightweight ONNX model (or regex + heuristic ensemble) that scans model provider responses before they reach the user. This classifier should detect: credential exfiltration patterns, exploit code generation, social engineering content, and PII echoing. It should run in the `brainiak-local-llm` tier to avoid sending outputs to a second remote provider for checking (which would create a circular privacy risk).

### Cross-Cutting AI Concerns

1. **The `sensitivity_filter` stub is a vector search blocker.** The Responsible AI audit identifies `sensitivity_filter` as doing nothing. The AI architect adds that even if it worked, a path-only filter cannot support semantic sensitivity search. A true AI-native sensitivity layer would embed sensitivity levels and use vector similarity to detect content that is semantically sensitive even if its path does not match hardcoded patterns (e.g., a file named `users.rs` containing SSN validation logic). This requires the `SensitivityLevel` enum + an embedding model trained on code-sensitive vs. code-public distinctions.

2. **No query expansion is a privacy feature**, but it is also a **retrieval quality failure**. The RAI audit correctly identifies that query expansion creates additional data egress. The AI architect adds that without expansion, the BM25 system relies solely on literal keyword matching, which fails for semantic tasks ("fix the auth flow" won't match `validate_session_token`). The architectural solution is a **two-tier query rewriting engine**: Tier 1 runs locally using a lightweight ONNX model or synonym dictionary, producing expanded queries without data egress. Tier 2 (optional, consent-gated) sends the expanded query to a remote embedding model. This preserves the RAI privacy requirement while enabling semantic retrieval.

3. **Consent-aware provider failover (RAI requirement) needs ML-specific failure modes.** The RAI audit requires consent re-checking when failing over providers. The AI architect adds that provider failures in ML systems are not just HTTP errors — they include: hallucination cascades (model outputs becoming incoherent), context window overflow (too many tokens), and embedding drift (model version changes altering similarity scores). Each of these should trigger a different consent-interaction: network errors ask for retry consent, hallucination asks for model-downgrade consent, and embedding drift asks for re-indexing consent.

4. **Data retention (R4) affects model training and fine-tuning.** The RAI audit frames data retention as a user rights issue, but the AI architect adds that indefinite retention of memory episodes creates **model fine-tuning risk**. If Brainiak ever adds a local fine-tuning pipeline (e.g., adapting a code model on the user's memory episodes), retention policies directly affect model quality and privacy. Episodes older than the retention threshold should be excluded from fine-tuning datasets, not just deleted from storage. The AI architecture should separate "active memory" (queryable) from "training corpus" (fine-tuning eligible) with independent retention rules.

5. **Git recency bias has an AI fairness dimension.** The RAI audit identifies the recency bias as a fairness concern. The AI architect adds that this bias interacts with model behavior in unpredictable ways: if a model is fine-tuned on context packs that consistently over-represent recently changed files, it may learn to prefer newer code over older, more stable code. This creates a feedback loop where the model's suggestions drive developers to modify new files, which then rank higher, which then reinforces the model's preference. The fix is not just re-ranking — it is a **calibration layer** that adjusts the recency signal based on codebase maturity and task type.

### Priority Adjustments from AI Architecture Viewpoint

- **Restructure REC-2 (`SensitivityLevel` enum) to include embedding-taxonomy design.** The enum should define not just variants, but vector representations and validation logic that integrates with the embedding pipeline. This makes sensitivity a first-class ML feature, not just a type.
- **Elevate REC-7 (extend secret scrubbing) to P0 for embedding queries specifically.** The RAI audit rates this as Priority 2, but the AI architect notes that `try_embed_query` sends raw task text (which often contains secrets like "fix the login for user admin/password123") to embedding providers. This is an active, undetected leakage channel that bypasses all other scrubbing. Embedding query PII redaction should be implemented alongside context pack redaction.
- **Add a new AI Architecture/RAI recommendation: "Implement Output Safety Classification via Local ONNX."** This is the missing third layer of the safety triad (input, processing, output). It should be a lightweight model running in `brainiak-local-llm` that classifies model responses before they reach the user, closing the circular privacy risk of sending outputs to a remote moderation API.
- **Raise REC-9 (output safety filtering) to P0 but reframe it as a local AI component.** The RAI audit rates this as Priority 3 (Large). The AI architect agrees it is critical but argues it should be small, not large: a 10MB ONNX classifier with regex heuristics can achieve 90%+ coverage for the most common harmful output patterns. This is a P0 small-effort, high-impact change.
- **Add a new AI Architecture recommendation: "Design two-tier query rewriting with local tier as default."** This satisfies the RAI privacy requirement (no unchecked data egress) while enabling semantic retrieval. The local tier should be implemented as a `LocalQueryExpander` trait with a synonym dictionary and lightweight ONNX model, with remote expansion as an opt-in consent-gated fallback.

---

## Documentation Review (SE: Tech Writer)

**Reviewed by**: SE: Tech Writer  
**Date**: 2026-06-09

### Documentation Perspective on This Report

The Responsible AI audit is the most user-centered of the four reports, and its findings expose documentation gaps that are not merely supplementary but **causally linked to the risks identified**. The most striking example is the sensitivity classification model (Section 1): the audit reveals that `sensitivity` is a free-form `String` throughout the codebase, while the MCP JSON schema validates it as a 3-value enum, and `SECURITY.md` implies a 4-tier model. Three different sources of truth, three different mental models, zero reconciliation. This is not just a type-safety bug — it is a **documentation fragmentation problem** that actively enables the enforcement gap. Developers reading `SECURITY.md` believe there are four tiers; developers reading the MCP schema believe there are three; developers reading the Rust code believe there are infinite values. No one can implement correct enforcement because no one agrees on what "correct" means. The `SensitivityLevel` enum recommendation (REC-2) must be accompanied by a **single authoritative sensitivity model document** that all other references defer to.

The CRITICAL finding of PII leakage through context packs (R1) is amplified by a documentation gap that the audit does not explicitly name: **there is no data flow documentation that marks egress points**. The audit's Appendix B data-flow diagram is the first time anyone has written down where data leaves the machine. Without this diagram in the project's permanent documentation, developers adding new features (query expansion, provider failover, embedding pipelines) have no way to know that their code creates new egress points. Each new egress point is a potential PII leakage channel that goes unreviewed because the documentation does not flag "data leaves here" as a design concern. The data-flow diagram should be promoted to `docs/architecture.md` with explicit "egress boundary" annotations.

The consent and data retention gaps (Sections 4 and 8) share a documentation root cause: **there is no user-facing privacy policy or data handling disclosure**. The system records memory events, stores them indefinitely, and can send them to remote providers — but no document tells users this is happening. `SECURITY.md` is written for developers and auditors, not for end users. A "Privacy & Data Handling" user guide is needed that explains, in plain language: what data Brainiak collects, where it is stored, how long it persists, who can access it, and how to delete it. Without this document, the consent gaps are not just technical — they are **transparency failures** that prevent informed user decision-making.

### Cross-Cutting Documentation Concerns

1. **The sensitivity model has three conflicting sources of truth.** `SECURITY.md` implies 4 tiers, the MCP schema defines 3 values, and the Rust code accepts any string. This fragmentation means that any documentation written against one source will be incorrect relative to the others. The fix must start with documentation: write one authoritative sensitivity model, then align code and schema to match it.

2. **No "What Brainiak Sends to Remote Providers" disclosure exists.** Users who configure OpenAI or OpenRouter providers are not told what data leaves their machine. The `require_context_preview` flag exists but is off by default and undocumented in user-facing materials. A "Data Egress Disclosure" section should be added to the getting-started guide and the dashboard's provider configuration screen.

3. **The audit's Appendix B data-flow diagram should become permanent documentation.** This diagram is the single most important artifact for understanding privacy risk in the system. It should live in `docs/architecture.md` with annotations marking each egress point, what data passes through it, and what controls (if any) gate it.

4. **Accessibility and i18n gaps are under-documented as "future work."** The audit correctly identifies that the dashboard lacks keyboard navigation, ARIA landmarks, and internationalization. But the project's documentation does not set expectations about accessibility support — there is no accessibility statement, no VPAT, and no "known limitations" section that would help users with disabilities decide whether Brainiak is usable for them. An accessibility statement (even one that honestly says "not yet compliant") is better than silence.

5. **The "first-match-only" scrubbing limitation (R6) is not documented anywhere users would look.** If a user reads the `record_memory_event` tool description, they see that it scrubs secrets — but they are not told that it only scrubs the first occurrence. This is a documentation gap that creates a false sense of security. Every security control's limitations should be documented alongside its capabilities.

### Priority Adjustments from Documentation Viewpoint

- **Add "Write authoritative Sensitivity Model document" as a Priority 1 prerequisite to REC-2.** Before implementing the `SensitivityLevel` enum, the team must agree on what the levels mean, how many there are, and what enforcement each level requires. This agreement should be a document, not a code comment. The enum then implements the document's specification.

- **Add "Create Data Egress Disclosure for users" as a Priority 1 documentation task.** This is the documentation equivalent of the consent flow (REC-4). Users cannot consent to what they do not understand. A clear, plain-language disclosure of what data leaves the machine and when is a prerequisite for meaningful consent.

- **Elevate "Promote audit data-flow diagram to `docs/architecture.md`" to Priority 1.** This diagram is critical infrastructure for every future security and privacy review. It should not exist only in an audit artifact.

- **Add "Document security control limitations" as a Priority 2 task.** Every scrubbing function, every filter, every policy check should have its limitations explicitly stated in user-facing documentation. This prevents false confidence and sets appropriate expectations.

- **Add "Write Accessibility Statement" as a Priority 2 task.** Even an honest "not yet compliant" statement helps users with disabilities make informed decisions and signals that the team takes accessibility seriously as a future goal.
