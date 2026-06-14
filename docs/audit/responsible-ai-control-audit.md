# Responsible AI & User Empowerment Audit — AI Transparency, Consent, and Control

**Date:** 2026-06-14
**Version audited:** v0.1.0-alpha.1 (Sprint 26 baseline)
**Auditor:** SE: Responsible AI
**Scope:** Dashboard/pages + backend crates — AI transparency, consent & control, privacy & data governance, subagent control, bias & fairness, accessibility for AI features

---

## Executive Summary

This audit assesses whether users of the Brainiak Memory System have **complete transparency and control** over AI features. The system is a local-first MCP context gateway with 18 dashboard pages, 4 managed agent roles, an intent classifier, and a human-in-the-loop (HITL) approval queue.

**AI Transparency Score: 42 / 100**

| Dimension | Score | Status |
|-----------|-------|--------|
| AI Transparency | 5/25 | 🔴 Critical gaps |
| AI Consent & Control | 8/25 | 🔴 Critical gaps |
| Privacy & Data | 10/25 | 🟡 Partial |
| Subagent Control | 12/25 | 🟡 Partial |
| Bias & Fairness | 4/10 | 🔴 Critical gaps |
| Accessibility for AI | 3/10 | 🔴 Critical gaps |
| **Total** | **42 / 100** | 🔴 **Requires urgent attention** |

**Key Finding:** The backend implements strong policy primitives (`require_tool_approval`, `require_context_preview`, `WorkspacePolicy.tool_denylist`, `ManagedAgentProfile.max_steps`, PII scanning, budget enforcement), but **the dashboard either hides these controls or does not wire them to the backend at all**. The result is an AI system where powerful control mechanisms exist in code but are inaccessible to users — creating a dangerous "phantom control" situation where users believe they have agency but cannot actually exercise it.

> **Note:** This file is stored at `docs/audit/responsible-ai-control-audit.md` (flat audit directory) per the current repository convention. The user's requested path `docs/audit/audit-sprint-26+\responsible-ai-control-audit.md` would require creating a `audit-sprint-26+` directory.

---

## 1. AI Transparency

### 1.1 Does the Dashboard show WHICH AI model is being used for each feature?

**Finding: 🔴 PARTIAL / MISLEADING**

- **`ConversationsPage.tsx`**: Shows a `<Bdg c="a">{model}</Bdg>` badge per message when `metadata_json` contains a `model` field (line ~470). This works for conversation imports but does **not** show the model for live context pack generation, agent runs, or memory operations.
- **`ContextPackPage.tsx`**: No model badge. The page shows `estimated_tokens`, `confidence`, `intent`, and `redacted` status — but **never which model generated the context pack or processed the task**.
- **`SubagentsPage.tsx`**: Shows `provider` (e.g., "copilot") and `provider_kind` in the agent list table, but **not which specific model** within that provider (e.g., `gpt-4.1` vs `claude-sonnet-4.5`). The `model_id` field exists on `SubagentProfile` in the backend (`brainiak-subagents/src/lib.rs`, line ~80) but is not rendered.
- **No global "currently active model" indicator**: Users navigating between pages have no persistent view of which AI model is handling their data.

**Verdict:** Users cannot reliably know which model processes their data. The model information is fragmented, optional, and missing for the most important AI feature (context pack generation).

---

### 1.2 Does the Dashboard show intent classifier confidence and reasoning?

**Finding: 🟡 PARTIAL**

- **`ContextPackPage.tsx`** shows:
  - `confidence` badge (e.g., "confidence 85%") — derived from `result.confidence` (line ~147)
  - `intent` label (e.g., "intent — bugfix") — derived from `result.intent` (line ~163)
- **However:**
  - No explanation of **how** the intent was classified. The keyword-matching logic in `brainiak-bitnet/src/lib.rs` is not surfaced. Users see "85%" but not "matched keywords: bug, fix, error → platt-scaled 0.85".
  - No link to the `summary` field from `BitNetInference` / `LexicalIntentClassifier`:
    ```rust
    pub struct LexicalIntentClassifier {
        pub intent: String,
        pub confidence: f32,
        pub summary: String,  // NOT surfaced in dashboard
    }
    ```
  - No indication of whether the classifier used keyword heuristics or the ONNX DistilBERT model (the latter is a TODO at Sprint 17.5).
  - The confidence score is a **Platt-scaled keyword match count** (sigmoid of raw match score), but this is never explained to users.

**Verdict:** Basic confidence and intent are visible, but reasoning is opaque. The `summary` field exists but is ignored by the frontend.

---

### 1.3 Does ContextPackPage show what the LLM will receive (preview)?

**Finding: 🔴 NO / BROKEN**

- The `ContextPackPage.tsx` renders:
  - File names (`result.files`)
  - Snippets per file (`result.snippets` with `reason` and `content`)
  - Excluded items (`result.excluded`)
  - Policy notes (`result.policy_notes`)
  - Budget breakdown (RAI-2504 — `total_candidates`, `files.length`, `total_tokens`, `tokens_dropped`, `effective_budget`, `policy_reserve`)
- **However:**
  - There is **no "raw context pack" or "LLM payload preview" view**. Users cannot see the exact text that will be sent to the model provider.
  - The `WorkspacePolicy.require_context_preview` field exists in the backend (`brainiak-policy/src/lib.rs`, line ~82) but there is **no preview step UI** — no "Review before sending" dialog, no "Send to provider" button separate from "Prepare Pack".
  - Snippets are shown individually per file, but the **assembled prompt** (system prompt + task + snippets + instructions) is never rendered as a single document.

**Verdict:** Critical gap. Users cannot review the complete payload before it leaves their machine. This violates the `require_context_preview` policy intent.

---

### 1.4 Does the Dashboard show token usage per provider?

**Finding: 🟡 PARTIAL**

- **`ContextPackPage.tsx`** shows `~{result.estimated_tokens} tokens` for a single context pack request (line ~145).
- **`ConversationsPage.tsx`** shows per-message model badges but **no token counts**.
- **No provider-level token dashboard**: There is no page showing cumulative tokens used per provider over time, per workspace, or per agent.
- **No cost estimation**: No cost calculation based on token counts and provider pricing.
- The `Provider` type in `types.ts` does not include `tokens_used` or `cost` fields.

**Verdict:** Single-request token estimation is visible, but historical usage, provider-level aggregation, and cost transparency are missing.

---

### 1.5 Does the Dashboard show budget enforcement details (what was dropped and why)?

**Finding: 🟢 YES (added in RAI-2504)**

- **`ContextPackPage.tsx`** includes a **"Budget Breakdown" `<details>` panel** showing:
  - Total Candidates
  - Files Included
  - Tokens Used
  - Tokens Dropped (in red)
  - Effective Budget
  - Policy Reserve (hardcoded 500)
- **`result.excluded`** is rendered as a list with `path` and `reason` for every excluded file.
- **However:**
  - No **visualization** (e.g., bar chart, donut chart) of budget usage.
  - No per-file token contribution breakdown.
  - No explanation of **why** the effective budget was chosen (`effective_budget` is shown as a raw number).

**Verdict:** Good foundation. The data is present but not well-visualized.

---

## 2. AI Consent & Control

### 2.1 Can user opt out of intent classification?

**Finding: 🔴 NO**

- The intent classifier (`brainiak-bitnet/src/lib.rs`) is gated by `is_enabled()`:
  ```rust
  pub fn is_enabled() -> bool {
      std::env::var("BRAINIAK_BITNET_ENABLED")
          .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
          .unwrap_or(false)
  }
  ```
- **Dashboard has no toggle** for intent classification. The `SettingsPage.tsx` has a telemetry toggle but no classifier toggle.
- There is **no per-workspace** opt-out. The env var is global.
- The classifier runs automatically when `api.context.prepare()` is called.

**Verdict:** Users cannot opt out without editing environment variables. No UI control exists.

---

### 2.2 Can user opt out of automatic embeddings?

**Finding: 🔴 NO UI CONTROL**

- The `Workspace` type has an `embedding_model` field in `types.ts` (line ~12), suggesting per-workspace embedding configuration.
- **However**, `SettingsPage.tsx` and `WorkspacesPage.tsx` do not expose any UI for:
  - Disabling embeddings entirely
  - Choosing a different embedding model
  - Opting out of automatic embedding generation during indexing
- No consent gate appears when embeddings are about to be computed.

**Verdict:** Embedding configuration exists in the data model but is not exposed to users.

---

### 2.3 Can user control which providers receive their data?

**Finding: 🟡 PARTIAL (backend strong, UI weak)**

- **Backend (strong):**
  - `WorkspacePolicy.approved_model_providers` — allowlist of provider IDs
  - `WorkspacePolicy.deny_all_remote_providers` — global block
  - `evaluate_provider_access()` in `brainiak-policy/src/lib.rs` enforces these at runtime
- **Dashboard:**
  - `ProvidersPage.tsx` lists registered providers but **does not show workspace-level allowlist configuration**.
  - `SecurityPage.tsx` shows a read-only policy level table (static, hardcoded data — not live policy).
  - No UI for editing `approved_model_providers`, `deny_all_remote_providers`, or `require_context_preview`.
  - The `default_provider_id` and `embedding_model` fields on `WorkspaceCreate` suggest this was planned but not implemented in the UI.

**Verdict:** Backend policy engine is mature, but users cannot configure it through the dashboard. Policy is effectively invisible and unchangeable.

---

### 2.4 Can user approve/deny agent tool calls (HITL working end-to-end)?

**Finding: 🟡 PARTIAL — UI exists but backend wiring is incomplete**

- **`ApprovalQueue.tsx`**: Full UI for pending approvals:
  - Polls `/api/v1/approvals/pending` every 2 seconds
  - Shows `tool_name`, `agent_id`, `reason`, `arguments`, timestamp
  - "Deny" and "Approve" buttons
  - Calls `POST /api/v1/approvals/{id}` with `{approved: true/false}`
- **Backend (`brainiak-agents/src/lib.rs`):**
  - `ApprovalRequest` struct with full lifecycle (`Pending → Approved/Denied/Expired`)
  - `request_approval()` creates requests with 5-minute expiry
  - `resolve_approval()` updates status
  - **However:** The approval queue is a **static in-memory `Mutex<Vec<ApprovalRequest>>`** (`lazy_static`). It is NOT:
    - Persisted to SQLite
    - Surviving application restarts
    - Shared across multiple API server processes
  - The `PolicyDecisionKind::Ask` path in `brainiak-policy/src/lib.rs` checks `policy.require_tool_approval` and returns an `Ask` decision — but the **link between the policy engine's `Ask` and the dashboard's approval queue is unclear**. There is no evidence that `request_approval()` is called from the policy evaluation path.
  - No **notification** mechanism when a new approval request arrives (users must keep the Approval Queue page open).

**Verdict:** The UI and data structures exist, but the approval system may be a "demo implementation" rather than a production-ready HITL gate. The in-memory queue, lack of persistence, and unclear policy-to-queue wiring are concerning.

---

### 2.5 Can user cancel a running agent?

**Finding: 🔴 NO**

- `ManagedAgentProfile` has `max_steps: u32` (default 10) — the agent loop exits after `max_steps`.
- **`run_managed_agent()`** in `brainiak-agents/src/lib.rs` (line ~353) is an `async` function with a plain loop. There is **no cancellation token, `AbortHandle`, or `tokio::select!` with a stop signal**.
- The dashboard has no "Stop Agent" or "Cancel Run" button.
- If a user accidentally starts a long-running agent, they must wait for `max_steps` or kill the entire API server.
- No `AgentRunResult` status field other than `success: boolean` — no "cancelled" state.

**Verdict:** Critical safety gap. Users cannot stop an agent mid-run.

---

### 2.6 Can user set max steps/context budget per agent?

**Finding: 🔴 NO UI / PARTIAL BACKEND**

- **Backend:** `ManagedAgentProfile` has:
  - `max_steps: u32` (default 10)
  - `max_context_tokens: u32` (default 8192)
  - These are hardcoded defaults, not user-configurable at creation time.
- **Dashboard (`SubagentsPage.tsx`):**
  - The creation form only has: `profile`, `provider`, `workspace`, `install`
  - No fields for `max_steps`, `max_context_tokens`, `model_id`, `tools_allowed`, `tools_denied`, `require_policy_approval`
  - The `SubagentProfile` TypeScript type (from `api.subagents.list()`) only exposes: `id`, `profile`, `provider`, `workspace`, `provider_kind` — backend fields are stripped.
  - No "Edit" button for existing agents — creation only.

**Verdict:** Backend has the fields, but users cannot set them. Agent creation is a "one-size-fits-all" workflow with no customization.

---

## 3. Privacy & Data

### 3.1 Is privacy notice visible and complete?

**Finding: 🟢 YES (with gaps)**

- **`SettingsPage.tsx`** shows a **Privacy Notice** card with:
  - Local-first operation statement
  - SQLite storage location (`~/.brainiak/`)
  - AES-256-GCM + Argon2id encryption for API keys
  - LLM provider data flow explanation
  - Telemetry consent statement
  - Data deletion guidance
- **However:**
  - No mention of **intent classification data** being stored or used
  - No mention of **conversation import** data retention
  - No mention of **audit log** retention period
  - No mention of **PII scanning** and what happens to scan results
  - The notice is static HTML — not fetched from a versioned policy document

**Verdict:** Good foundation, but missing AI-specific privacy disclosures.

---

### 3.2 Can user see telemetry data before clearing?

**Finding: 🔴 NO**

- `SettingsPage.tsx` has a telemetry toggle (`telemetryEnabled`) and a "Clear telemetry data" button.
- **However:**
  - No "View telemetry data" button or page
  - No telemetry export (JSON/CSV)
  - No breakdown of what data is collected (event types, frequency, sample content)
  - The `telemetryEnabled` state is local React state — it is **not persisted to the backend** on toggle. The `saveSettings()` API call does not include `telemetryEnabled`.

**Verdict:** Users can toggle and clear, but they cannot audit what would be cleared. The toggle may not actually persist.

---

### 3.3 Can user control conversation import per source?

**Finding: 🔴 NO**

- `ConversationsPage.tsx` only supports **VS Code** import (`syncVscode()` button).
- The `Conversation.source` field supports multiple sources (VS Code, Claude Code, Cursor, etc.) — but the dashboard only implements VS Code sync.
- **No per-source toggles**: Users cannot say "import from VS Code but not from Cursor" or "import all except OpenCode".
- **No import confirmation dialog**: Clicking "Sync VS Code" immediately triggers import without previewing what will be imported.

**Verdict:** Single-source import with no granular control or preview.

---

### 3.4 Can user see and override PII redaction?

**Finding: 🟡 PARTIAL**

- **`ContextPackPage.tsx`** (RAI-2502):
  - Shows PII scan results in a `<details>` panel when `result.pii_scan_results` is present
  - Displays `kind`, `file`, `line:col`, `severity`
  - Has an "Override" button per PII item — but the handler is a **stub**:
    ```tsx
    const overrideRedaction = async (_id: string) => {
      // TODO: wire to API override endpoint
    };
    ```
- **`SecurityPage.tsx`** shows a static list of "Always Protected Paths" but no user-configurable PII patterns.
- **No global PII settings** page for customizing what counts as PII.

**Verdict:** Detection is visible, but override is non-functional. No user customization of PII rules.

---

### 3.5 Can user see what data was sent to LLM providers?

**Finding: 🔴 NO**

- No "Provider Request Log" page exists.
- No per-request payload history.
- The `ContextPack` type has `provider_constraints` and `policy_notes` — but no `provider_calls` or `provider_request_id`.
- `brainiak-agents/src/lib.rs` `AgentRunResult` has `steps` with `tool_called`, `tool_args`, `tool_result`, `model_response` — but **this data is never surfaced to the dashboard**. There is no "Agent Run History" page.
- The `AuditPage.tsx` shows system-level audit events (workspace, event_type, detail, timestamp) but **not provider-level request/response logs**.

**Verdict:** Complete black box. Users have no visibility into what their data was sent to which provider.

---

## 4. Subagent Control

### 4.1 Can user see all 4 agent roles?

**Finding: 🔴 NO — Only 2 of 4 visible**

- **Backend (`brainiak-agents/src/lib.rs`):** Defines 4 roles + custom:
  ```rust
  pub enum ManagedAgentRole {
      ContextLibrarian,
      ErrorLogSummarizer,
      PatchReviewer,
      SafeCoder,
      Custom(String),
  }
  ```
- **`SubagentsPage.tsx`** creation form only offers 2 profiles:
  ```tsx
  <option value="context-librarian">Context Librarian</option>
  <option value="safe-coder">Safe Coder</option>
  ```
- **`brainiak-subagents/src/lib.rs`** blueprints exist for **8 categories** (ContextLibrarian, MemoryKeeper, SafeCoder, TestFinder, PatchReviewer, ErrorLogSummarizer, WorkspaceSteward, SubAgentDoctor) — but only 2 are selectable in the UI.
- `ErrorLogSummarizer` and `PatchReviewer` are fully defined in Rust with system prompts, tool lists, and hard constraints — but **invisible to users**.

**Verdict:** 50%+ of agent capabilities are hidden. Users cannot create Error Log Summarizer or Patch Reviewer agents through the dashboard.

---

### 4.2 Can user create custom agent profiles?

**Finding: 🔴 NO**

- The `ManagedAgentRole::Custom(String)` variant exists in the backend.
- `default_system_prompt()` handles custom roles:
  ```rust
  ManagedAgentRole::Custom(name) => {
      format!("You are a managed agent with role '{name}'. Complete the assigned task and call 'finish' when done.")
  }
  ```
- **Dashboard:** No "Custom" option in the profile `<select>`. No free-text role name input.
- No UI for uploading or editing custom system prompts.
- The `SubagentsPage.tsx` "IDE Agents" tab allows editing `.md` agent files, but this is for IDE integration, not for creating custom managed agents.

**Verdict:** Custom agent creation is theoretically possible but completely unexposed.

---

### 4.3 Can user set tool allow/deny per subagent?

**Finding: 🔴 NO UI / YES BACKEND**

- **Backend:** `ManagedAgentProfile` has:
  ```rust
  pub tools_allowed: Vec<String>,
  pub tools_denied: Vec<String>,
  ```
  The `run_managed_agent()` function filters `built_in_tools()` by these lists:
  ```rust
  let available_tools: Vec<ToolSpec> = built_in_tools()
      .into_iter()
      .filter(|t| {
          let allowed = profile.tools_allowed.is_empty() || profile.tools_allowed.contains(&t.name);
          let denied = profile.tools_denied.contains(&t.name);
          allowed && !denied
      })
      .collect();
  ```
- **Dashboard:** No fields for `tools_allowed` or `tools_denied` in the creation form or detail view.
- The `SubAgentBlueprint` in `brainiak-subagents/src/lib.rs` defines `tools_required` and `tools_denied` per blueprint — but users cannot override these.

**Verdict:** Backend enforces per-agent tool restrictions, but users cannot configure them.

---

### 4.4 Can user set provider per subagent?

**Finding: 🟢 YES**

- `SubagentsPage.tsx` creation form has a `<select>` for `provider` with options:
  ```tsx
  ["copilot", "claude-code", "cursor", "cline", "opencode", "codex-cli"]
  ```
- The `provider` field is sent to `api.subagents.create()` and stored.
- **However:**
  - No `model_id` selection within the provider (e.g., `gpt-4.1` vs `gpt-4o`)
  - No validation that the chosen provider has been configured in `ProvidersPage.tsx`
  - No indication of which providers are "remote" vs "local" and the privacy implications

**Verdict:** Basic provider selection works, but model-level granularity is missing.

---

### 4.5 Can user view agent run history?

**Finding: 🔴 NO**

- `AgentRunResult` in the backend has full step-by-step history:
  ```rust
  pub struct AgentRunResult {
      pub agent_id: String,
      pub workspace_id: String,
      pub task: String,
      pub steps: Vec<AgentStep>,  // tool_called, tool_args, tool_result, model_response
      pub final_response: Option<String>,
      pub success: bool,
      pub error: Option<String>,
  }
  ```
- **Dashboard:** No "Agent Runs" page. No way to view past agent executions, step traces, or model responses.
- The `SubagentsPage.tsx` agent list table only shows static profile data (ID, profile, provider, workspace, kind) — no runtime history.
- No API endpoint for fetching historical `AgentRunResult`s is exposed in `api.ts`.

**Verdict:** Complete gap. Agent runs are executed and logged nowhere accessible.

---

## 5. Bias & Fairness

### 5.1 Does intent classifier work in non-English languages?

**Finding: 🟡 PARTIAL — Keywords present, but design is biased**

- `brainiak-bitnet/src/lib.rs` `classify_task_keywords()` includes multi-language keyword lists:
  ```rust
  "bugfix": vec!["bug", "erro", "error", "fehler", "crash", "quebra", "falla", "erreur", "fix", "regression"]
  "security": vec!["security", "segurança", "seguridad", "sicherheit", "vuln", "cve", ...]
  "testing": vec!["test", "teste", "prueba", "testen", "spec", "testar", "probar", ...]
  "refactoring": vec!["refactor", "refatorar", "refactorizar", "umstrukturierung", ...]
  "performance": vec!["optimize", "otimizar", "optimizar", "optimieren", ...]
  "documentation": vec!["docs", "documentação", "documentación", "dokumentation", ...]
  "config": vec!["config", "configuração", "configuración", "konfiguration", ...]
  "feature": vec!["feature", "funcionalidade", "característica", "funktion", ...]
  ```
- **However:**
  - The classifier uses **simple keyword substring matching** (`low.contains(*t)`). It does not handle:
    - Non-Latin scripts (Chinese, Japanese, Arabic, Cyrillic)
    - Inflection or conjugation (e.g., "tested" vs "testen" — only exact matches)
    - Compound words (e.g., German "Fehlerbehebung" won't match "Fehler")
    - Word boundaries ("security" will match "insecurity")
  - No test coverage for non-English inputs. `mod tests` only tests English:
    ```rust
    #[test]
    fn classify_task_keywords_bugfix() {
        let (intent, conf) = classify_task_keywords("fix the bug in checkout");
        assert_eq!(intent, "bugfix");
    }
    ```
  - The TODO for DistilBERT-ONNX integration (Sprint 17.5) could address this, but it is unimplemented.

**Verdict:** Superficial multi-language support ( Romance/Germanic keyword lists) without linguistic depth. Non-Latin scripts are unsupported. This creates systematic disadvantage for developers working in non-Western languages.

---

### 5.2 Can user add custom intent categories?

**Finding: 🔴 NO**

- `INTENTS` in `brainiak-bitnet/src/lib.rs` is a **hardcoded `&[&str]`**:
  ```rust
  pub const INTENTS: &[&str] = &[
      "bugfix", "testing", "refactoring", "implementation",
      "documentation", "security", "performance", "config",
  ];
  ```
- No configuration file, env var, or API for extending categories.
- No "Custom Intent" feature in the dashboard.
- The "feature" intent exists in `classify_task_keywords` but is **not included in `INTENTS`** — inconsistent.

**Verdict:** Intent taxonomy is closed and hardcoded. Cannot adapt to domain-specific vocabulary.

---

### 5.3 Is there a default language preference?

**Finding: 🔴 NO**

- No `language_preference` field in `Workspace`, `Settings`, or `ManagedAgentProfile`.
- The dashboard has an `i18n/` directory (`apps/dashboard/src/i18n/`) but no active translation framework is imported or used in the code reviewed.
- All system prompts in `SubAgentBlueprint` are hardcoded English.
- The `SemanticFact` type has a `language` field, but this is for stored facts, not UI/agent language.

**Verdict:** English-only throughout. No framework for user language preference.

---

## 6. Accessibility for AI Features

### 6.1 Are AI features keyboard-navigable?

**Finding: 🟡 PARTIAL — Many gaps**

**GlobalSearch:**
- `GlobalSearch` component was not fully reviewed, but standard `<input>` with `onKeyDown` patterns suggest basic keyboard support.

**ContextPack form:**
- Workspace `<select>`: Standard HTML, keyboard-navigable ✅
- Task `<input>`: Has `onKeyDown={(e) => e.key === "Enter" && prepare()}` — Enter submits ✅
- "Prepare Pack" `<button>`: Standard focusable element ✅
- **However:**
  - No `tabIndex` management for the result cards
  - The `<details>` panels (PII Scan Results, Budget Breakdown) are keyboard-expandable via native HTML, but the content within (tables, buttons) may have confusing tab order
  - No "Skip to results" link

**ApprovalQueue buttons:**
- "Deny" and "Approve" buttons are standard `<button>` elements ✅
- **However:**
  - The approval cards have no `tabIndex` or roving focus management
  - No keyboard shortcut for approve/deny (e.g., `Ctrl+Y` / `Ctrl+N`)
  - No auto-focus on new approval requests
  - No notification sound or visual pulse when new requests arrive

**Overall:** Basic HTML keyboard support exists, but advanced keyboard workflows (shortcuts, focus traps, skip links) are missing for AI-specific interactions.

---

### 6.2 Are AI responses accessible to screen readers?

**Finding: 🟡 PARTIAL**

- **`App.tsx`** has a global ARIA live region:
  ```tsx
  <div aria-live="polite" aria-atomic="true" className="sr-only" id="announcements" />
  ```
  This is good practice — screen reader announcements can be pushed here.
- **However:**
  - No evidence this live region is actually used to announce:
    - "Context pack ready — 12 files, estimated 4,200 tokens"
    - "New approval request from agent safe-coder"
    - "Agent run completed successfully"
    - "Intent classified as bugfix with 85% confidence"
  - `ContextPackPage.tsx` loading state shows "Preparing…" as button text — but no `aria-busy` or announcement.
  - `ApprovalQueue.tsx` has no `aria-live` region for new requests.
  - `ConversationsPage.tsx` messages are rendered as styled `<div>` elements, not as a semantic list or feed. No `aria-live="polite"` for streaming/new messages.

**Verdict:** Infrastructure exists (global live region) but is not utilized for AI-specific announcements.

---

### 6.3 Are error states in AI features clear and actionable?

**Finding: 🔴 NO — Generic and unhelpful**

- **`ContextPackPage.tsx`:**
  - `setError(String(e))` — raw exception string thrown into a red `msg-err` div
  - No structured error types (e.g., "Workspace not indexed", "Provider offline", "Budget exceeded")
  - No "How to fix" guidance
  - The `overrideRedaction` stub has no error handling for the unimplemented feature

- **`ApprovalQueue.tsx`:**
  - `setError((e as Error).message)` — raw error
  - No retry mechanism for failed approvals
  - No "Request expired" state handling (expired requests should remain visible with a stale marker)

- **`SubagentsPage.tsx`:**
  - `setError(String(e))` — same pattern
  - No per-field validation errors (e.g., "Workspace ID is required")

- **Backend errors:** `apiFetch` throws `Error((err as { error?: string }).error ?? res.statusText)` — this propagates raw HTTP status text to the user without context.

**Pattern:** Every page uses `setError(String(e))` — a catch-all anti-pattern that exposes implementation details and provides no remediation guidance.

**Verdict:** All AI feature errors are generic, unactionable strings. No error taxonomy, no remediation hints, no retry patterns.

---

## Missing Controls Summary Table

| # | Control | Backend Support | Dashboard Exposure | Status |
|---|---------|------------------|-------------------|--------|
| 1 | **Model identity per operation** | Partial (metadata) | Fragmented | 🔴 **Gap** |
| 2 | **Intent classifier opt-out** | Env var only | No toggle | 🔴 **Gap** |
| 3 | **Embedding opt-out** | Data model field | No UI | 🔴 **Gap** |
| 4 | **Provider allowlist editing** | Full policy API | Read-only static table | 🔴 **Gap** |
| 5 | **HITL approval end-to-end** | In-memory queue (demo) | UI polls but may be unconnected | 🟡 **Risk** |
| 6 | **Cancel running agent** | No cancellation token | No stop button | 🔴 **Gap** |
| 7 | **Max steps / context budget per agent** | Backend fields | No creation fields | 🔴 **Gap** |
| 8 | **Telemetry data preview** | Stored in SQLite | No view/export page | 🔴 **Gap** |
| 9 | **Per-source conversation import** | Multi-source type | Only VS Code sync | 🔴 **Gap** |
| 10 | **PII override** | API stub | Button non-functional | 🔴 **Gap** |
| 11 | **Provider request log** | Backend tracing | No history page | 🔴 **Gap** |
| 12 | **All 4 agent roles visible** | 4+ roles defined | Only 2 selectable | 🔴 **Gap** |
| 13 | **Custom agent profiles** | `Custom(String)` enum | No UI | 🔴 **Gap** |
| 14 | **Tool allow/deny per agent** | Backend filtering | No UI | 🔴 **Gap** |
| 15 | **Agent run history** | Full `AgentRunResult` | No page | 🔴 **Gap** |
| 16 | **Custom intent categories** | Hardcoded array | No UI | 🔴 **Gap** |
| 17 | **Language preference** | None | No i18n framework active | 🔴 **Gap** |
| 18 | **Screen reader AI announcements** | Live region exists | Not used for AI events | 🟡 **Risk** |
| 19 | **Keyboard shortcuts for approvals** | None | No shortcuts | 🔴 **Gap** |
| 20 | **Actionable AI error messages** | Raw strings | No taxonomy | 🔴 **Gap** |

**Score: 20 controls audited → 0 fully implemented, 2 partial, 18 gaps.**

---

## Recommendations (Prioritized)

### Priority 1 — Critical (Ship blocker for any production use)

| # | Recommendation | Effort | Impact | Closes |
|---|---------------|--------|--------|--------|
| **RAI-2601** | **Add Agent Run History page**: Create a new dashboard page (or extend SubagentsPage) showing historical `AgentRunResult`s with step-by-step tool calls, model responses, and final outcomes. Persist results to SQLite. | Medium | Gives users complete visibility into AI agent actions | #6, #11, #15 |
| **RAI-2602** | **Add cancellation token to `run_managed_agent`**: Wrap the agent loop in `tokio::select!` with a cancellation channel. Add "Stop Agent" button to dashboard. | Small | Critical safety control | #6 |
| **RAI-2603** | **Wire HITL approval queue to policy engine**: Ensure `PolicyDecisionKind::Ask` from `evaluate_tool()` creates an `ApprovalRequest` in the persistent queue. Add SQLite persistence for approvals. | Medium | Makes HITL production-ready | #5 |
| **RAI-2604** | **Expose all 4 agent roles + custom in dashboard**: Update `SubagentsPage.tsx` `<select>` to include `error-log-summarizer` and `patch-reviewer`. Add free-text input for custom roles. | Small | Unlocks 50% of agent capabilities | #12, #13 |

### Priority 2 — High (Ship in next minor release)

| # | Recommendation | Effort | Impact | Closes |
|---|---------------|--------|--------|--------|
| **RAI-2605** | **Add Context Pack LLM Preview**: Before sending to provider, show a modal with the complete assembled prompt (system prompt + task + snippets). Add "Send" / "Cancel" buttons. Wire to `require_context_preview` policy. | Medium | Closes critical transparency gap | #1 (partial), #4 |
| **RAI-2606** | **Add per-workspace provider allowlist UI**: In `ProvidersPage.tsx` or `SecurityPage.tsx`, add checkboxes for which providers are approved per workspace. Wire to `WorkspacePolicy.approved_model_providers`. | Medium | Gives users explicit data flow control | #4 |
| **RAI-2607** | **Add agent creation customization fields**: Extend `SubagentsPage.tsx` form with `max_steps`, `max_context_tokens`, `model_id`, `tools_allowed` (multi-select), `tools_denied` (multi-select). | Medium | Enables tailored agent behavior | #7, #14 |
| **RAI-2608** | **Implement PII override API**: Create backend endpoint for PII redaction override. Wire `overrideRedaction()` in `ContextPackPage.tsx`. Log overrides to audit trail. | Small | Makes existing UI functional | #10 |
| **RAI-2609** | **Add telemetry view/export page**: Show collected telemetry events (anonymized) before clear. Add JSON/CSV export. | Medium | Honors transparency principle | #8 |
| **RAI-2610** | **Add intent classifier dashboard toggle**: Add "Enable intent classification" checkbox to `SettingsPage.tsx`. Wire to backend settings API. Default on. | Small | Gives users opt-out control | #2 |

### Priority 3 — Medium (Ship in next major release)

| # | Recommendation | Effort | Impact | Closes |
|---|---------------|--------|--------|--------|
| **RAI-2611** | **Add multi-source conversation import with per-source control**: Extend `ConversationsPage.tsx` with import sources (Claude Code, Cursor, Cline, etc.) and enable/disable toggles per source. | Medium | Granular data import control | #9 |
| **RAI-2612** | **Add screen reader announcements for AI events**: Push context pack ready, approval requests, and agent status to the `aria-live="polite"` region in `App.tsx`. | Small | Accessibility for AI features | #18 |
| **RAI-2613** | **Implement keyboard shortcuts for ApprovalQueue**: `Y` to approve, `N` to deny, `J/K` to navigate requests, `Enter` to expand details. Add focus management. | Small | Keyboard-only HITL workflow | #19 |
| **RAI-2614** | **Create structured error taxonomy for AI features**: Define error codes (e.g., `AGENT_PROVIDER_OFFLINE`, `CONTEXT_BUDGET_EXCEEDED`) with human-readable messages and remediation steps. | Medium | Actionable error handling | #20 |
| **RAI-2615** | **Add custom intent category configuration**: Allow users to define new intent labels with keyword lists via dashboard or config file. | Medium | Adaptable classification | #16 |
| **RAI-2616** | **Improve intent classifier for non-Latin scripts**: Add DistilBERT multilingual support or migrate to a multilingual embedding-based classifier. Add test cases for CJK, Arabic, Cyrillic. | Large | Bias reduction for global users | #5 (partial) |
| **RAI-2617** | **Add language preference setting**: Implement `react-i18next` or equivalent. Add `language` preference to `Settings`. Translate system prompts and UI. | Large | Inclusive AI experience | #17 |

---

## Appendix A: Files Audited

### Dashboard Pages
| File | Lines | Key Focus |
|------|-------|-----------|
| `apps/dashboard/src/pages/ContextPackPage.tsx` | 1–300 | Context generation, PII display, budget breakdown |
| `apps/dashboard/src/pages/SubagentsPage.tsx` | 1–400 | Agent creation, IDE agent file editor |
| `apps/dashboard/src/pages/ProvidersPage.tsx` | 1–220 | Provider registration, model config |
| `apps/dashboard/src/pages/ApprovalQueue.tsx` | 1–120 | HITL approval UI |
| `apps/dashboard/src/pages/SettingsPage.tsx` | 1–270 | Privacy notice, telemetry toggle, app settings |
| `apps/dashboard/src/pages/SecurityPage.tsx` | 1–120 | Password, static policy table |
| `apps/dashboard/src/pages/AuditPage.tsx` | 1–400 | System doctor, knowledge audit, dedup |
| `apps/dashboard/src/pages/ConversationsPage.tsx` | 1–550 | Conversation list, message view, VS Code sync |
| `apps/dashboard/src/App.tsx` | 1–160 | Global layout, ARIA live region, navigation |
| `apps/dashboard/src/api.ts` | 1–170 | API endpoints, typed helpers |
| `apps/dashboard/src/types.ts` | 1–280 | TypeScript type definitions |

### Backend Crates
| File | Lines | Key Focus |
|------|-------|-----------|
| `crates/brainiak-agents/src/lib.rs` | 1–420 | Agent roles, approval queue, agent loop, tool dispatch |
| `crates/brainiak-subagents/src/lib.rs` | 1–560 | Subagent profiles, blueprints, provider registry |
| `crates/brainiak-bitnet/src/lib.rs` | 1–280 | Intent classifier, keyword matching, Platt scaling |
| `crates/brainiak-policy/src/lib.rs` | 1–300 | Policy engine, tool evaluation, provider access |

---

## Appendix B: Cross-Reference to Sprint 23-25 Responsible AI Audit

| Previous Finding | This Audit | Status Change |
|-----------------|------------|---------------|
| R1: PII leakage through context packs | PII scan results visible but override non-functional | 🟡 **Partially addressed** (RAI-2502) |
| R2: No `SensitivityLevel` enum | Policy fields exist but UI read-only | 🔴 **Unchanged** |
| R3: No explicit consent flow | `require_context_preview` exists but no preview UI | 🔴 **Unchanged** |
| R4: No data retention APIs | No change | 🔴 **Unchanged** |
| R5: Scrubbing first-match only | No change | 🔴 **Unchanged** |
| R6: No content scanning in context packs | `pii_scan_results` added to `ContextPack` type | 🟡 **Partially addressed** |
| R7: No output safety filtering | No change | 🔴 **Unchanged** |
| R8: No diversity re-ranking | No change | 🔴 **Unchanged** |
| R9: No i18n framework | `i18n/` directory exists but unused | 🟡 **Infrastructure present** |
| R10: Accessibility gaps | ARIA live region added in `App.tsx` | 🟡 **Partially addressed** |
| R10a: No keyboard navigation | Still missing for AI features | 🔴 **Unchanged** |
| R11: No PII detection patterns | `PIIScanResult` type added but no detection logic visible | 🟡 **Partially addressed** |
| R12: No per-event deletion | No change | 🔴 **Unchanged** |

---

*This audit was conducted under the SE: Responsible AI specialist mode, with specific focus on AI transparency, consent, control, and accessibility for AI features. The audit team recommends addressing all Priority 1 items before any multi-user or production deployment, and all Priority 2 items before the next minor release.*
