# Sprint 25: Human Oversight, Privacy & Production Polish

> **Date:** 2026-06-13
> **Sprint:** 25
> **Theme:** Human-in-the-loop agent approval, privacy notice, provider failover, performance benchmarks
> **Duration:** 2 weeks
> **Dependencies:** Sprint 24 (AI Pipeline Production Readiness & Architecture)
> **Status:** ✅ Complete (all 10 tickets implemented, health check passes)
> **Audit Reference:** AI-ARCHITECT-AUDIT-SPRINT20.md, RESPONSIBLE-AI-AUDIT-SPRINT20.md, PERFORMANCE-AUDIT-SPRINT20.md

---

## 1. Executive Summary

The final sprint in this planning horizon focuses on the remaining high-severity findings from the audits. Three themes:

1. **Human Oversight** — Implement the approval queue for `PolicyDecisionKind::Ask` so users can approve/deny agent tool calls
2. **Privacy & Transparency** — Add privacy notice, telemetry consent, PII scan results in Dashboard, provider failover with retry
3. **Benchmarks & Polish** — Performance benchmark suite, bundle optimization, agent context window management

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Human-in-the-loop agent approval | 100% of denied tools surface to user | RAI #3, SECURITY #4 |
| G2 | Privacy notice + telemetry consent | GDPR Art. 13/14 compliance | RAI #2, #9 |
| G3 | Provider failover with retry | 3 retries + fallback on 429/500 | AI-ARCHITECT #1 |
| G4 | PII scan results in Dashboard | Users can see what was redacted | RAI #1 |
| G5 | Performance benchmark suite | CI gate on regression >10% | PERFORMANCE |

---

## 3. Technical Specification

### 3.1 AGE-2501: Human-in-the-Loop Agent Approval

**Files:**
- `crates/brainiak-agents/src/lib.rs` — restructure agent loop for suspension
- `crates/brainiak-core/src/lib.rs` — wire `PolicyDecisionKind::Ask`
- `apps/dashboard/src/pages/` — approval queue UI

**Problem:** `PolicyDecisionKind::Ask` exists in `brainiak-core` but is never used. When a tool is denied, the agent returns a JSON error to the LLM without surfacing to the user.

**Solution:** Implement approval queue:
1. When `evaluate_tool()` returns `PolicyDecisionKind::Ask`, serialize agent state to SQLite queue
2. Return `"requires_approval"` status to caller
3. Dashboard polls queue, renders approval dialog with tool details
4. On user action, resume agent with stored state

**Acceptance:**
- [ ] `PolicyDecisionKind::Ask` triggers queue entry, not silent denial
- [ ] Dashboard shows approval dialog with tool name, args, and workspace
- [ ] User can approve, deny, or modify tool arguments
- [ ] Agent resumes correctly after approval
- [ ] Agent terminates correctly after denial
- [ ] Timeout: unapproved requests auto-deny after 5 minutes

---

### 3.2 RAI-2501: Privacy Notice + Telemetry Consent

**Files:**
- `apps/dashboard/src/pages/SettingsPage.tsx` — privacy section
- `crates/brainiak-telemetry/src/lib.rs` — opt-in/opt-out

**Acceptance:**
- [ ] Privacy notice visible on first launch
- [ ] Telemetry opt-in/opt-out toggle in Settings
- [ ] Telemetry disabled by default
- [ ] "Clear telemetry data" button
- [ ] GDPR Art. 13/14 compliance checklist verified

---

### 3.3 SEC-2501: Provider Failover with Retry Logic

**Files:**
- `crates/brainiak-models/src/lib.rs` — retry + failover wrapper
- `crates/brainiak-agents/src/lib.rs` — use resilient client

**Solution:** Create `ResilientModelClient` wrapper with exponential backoff, fallback provider, and circuit breaker:

**Acceptance:**
- [ ] Transient errors (429, 500, timeout) trigger retry with exponential backoff
- [ ] After max retries, fallback provider is attempted
- [ ] Non-retryable errors (401, 403, 400) fail immediately
- [ ] Circuit breaker: after 5 consecutive failures, skip provider for 30s
- [ ] All retries and fallbacks logged to audit trail

---

### 3.4 RAI-2502: PII Scan Results in Dashboard

**Files:**
- `apps/dashboard/src/pages/ContextPackPage.tsx` — PII audit panel

**Acceptance:**
- [ ] PII scan results rendered as expandable list
- [ ] Shows file path, match type, position
- [ ] "Override redaction" button for trusted workspaces (with audit logging)

---

### 3.5 AGE-2502: Agent Context Window Management

**Files:**
- `crates/brainiak-agents/src/lib.rs` — track running token count, summarize old messages

**Problem (from AI Architecture Audit):** The agent loop caps `max_tokens` at 4096 but does not enforce a maximum on the accumulated message history, which grows with each tool call. At `max_steps=10`, the context could exceed the model's window, causing truncation or errors.

**Solution:** Track running token count and summarize/rotate old messages:
```rust
pub struct AgentContextManager {
    messages: Vec<ChatMessage>,
    running_token_count: usize,
    max_context_tokens: usize,
    summarization_threshold: f64,  // e.g., 0.8 = summarize at 80% capacity
}

impl AgentContextManager {
    pub fn add_message(&mut self, msg: ChatMessage) {
        self.running_token_count += estimate_tokens(&msg.content);
        self.messages.push(msg);
        
        if self.running_token_count as f64 > self.max_context_tokens as f64 * self.summarization_threshold {
            self.summarize_oldest_messages();
        }
    }
    
    fn summarize_oldest_messages(&mut self) {
        // Take oldest N messages (e.g., first conversation turn)
        // Send to LLM for summarization
        // Replace with a single "Summarized context" message
    }
}
```

**Acceptance:**
- [ ] Running token count tracked per agent step
- [ ] Messages summarized when approaching 80% of context window
- [ ] No context overflow errors in agent runs
- [ ] Summarization preserves key information

---

### 3.6 RAI-2503: Multilingual Classifier Keywords

**Files:**
- `crates/brainiak-bitnet/src/lib.rs` — add multilingual keyword mappings

**Problem (from RAI Audit):** `classify_task_keywords()` matches only English terms ("fix", "bug", "crash", "optimize", "refactor"). Non-English task descriptions fall back to "implementation" intent.

**Solution:** Add keyword mappings for PT, ES, FR, DE:
```rust
fn classify_task_keywords(task: &str) -> (String, f32) {
    let low = task.to_lowercase();
    
    let keywords: Vec<(&str, Vec<&str>)> = vec![
        ("bug", vec!["bug", "erro", "error", "fehler", "bug", "crash", "quebra", "falla"]),
        ("refactor", vec!["refactor", "refatorar", "refactorizar", "refactoring", "umstrukturierung"]),
        ("optimize", vec!["optimize", "otimizar", "optimizar", "optimieren", "perf", "desempenho"]),
        ("feature", vec!["feature", "funcionalidade", "característica", "funktion", "add", "adicionar"]),
        ("security", vec!["security", "segurança", "seguridad", "sicherheit", "vuln", "cve"]),
        ("test", vec!["test", "teste", "prueba", "testen", "spec"]),
        ("docs", vec!["docs", "documentação", "documentación", "dokumentation", "readme"]),
        ("config", vec!["config", "configuração", "configuración", "konfiguration", "setup"]),
    ];
    
    let mut max_score = 0.0f32;
    let mut best_intent = "implementation".to_string();
    
    for (intent, terms) in &keywords {
        let score = terms.iter().filter(|t| low.contains(*t)).count() as f32;
        if score > max_score {
            max_score = score;
            best_intent = intent.to_string();
        }
    }
    
    (best_intent, platt_scale(max_score))
}
```

**Acceptance:**
- [ ] Portuguese keywords detected ("erro", "quebra", "refatorar")
- [ ] Spanish keywords detected ("error", "falla", "refactorizar")
- [ ] French keywords detected ("erreur", "refactorisation")
- [ ] German keywords detected ("fehler", "umstrukturierung")
- [ ] English still works as before
- [ ] No regression in intent classification accuracy

---

### 3.7 RAI-2504: Budget Enforcement Results in Dashboard

**Files:**
- `apps/dashboard/src/pages/ContextPackPage.tsx` — add "Budget Breakdown" section

**Problem (from RAI Audit):** `BudgetEnforcementResult` fields (`tokens_dropped`, `effective_budget`) exist in `ContextPack` but are never rendered in the Dashboard. Users don't know which files were dropped by greedy_drop or why.

**Solution:** Add a "Budget Breakdown" expandable section to ContextPackPage showing:
- Total candidate files
- Files included (with token counts per file)
- Files dropped for exceeding budget (with reason)
- Policy reserve allocation (500 tokens)

**Acceptance:**
- [ ] Budget breakdown section visible in ContextPackPage
- [ ] Shows files included and dropped with reasons
- [ ] Users can calibrate token budgets per workspace

---

### 3.8 PERF-2501: Performance Benchmark Suite + Bundle Optimization

**Files:**
- `benches/` directory — new benchmark crate
- CI pipeline — benchmark gate
- `apps/dashboard/vite.config.ts` — bundle analysis + optimization

**Benchmark targets:**
- BM25 + cosine + RRF pipeline latency
- SQLite WAL throughput (concurrent reads/writes)
- Concurrent API request throughput (with r2d2 pool)
- Embedding latency (OnnxEmbeddingPipeline)
- Agent loop step latency (with/without failover)

**Bundle optimization targets:**
- Add `vite-bundle-visualizer` for analysis
- Remove unused `@types/three` dependency
- Configure manual chunks for page bundles
- Target: <200KB initial JS payload

**Acceptance:**
- [ ] All benchmarks passing on CI
- [ ] CI gate fails if regression >10%
- [ ] Bundle visualization available
- [ ] Initial JS payload <200KB

---

### 3.9 PERF-2502: Cancellation Tokens for LLM Calls

**Files:**
- `crates/brainiak-models/src/lib.rs` — add timeout wrapper
- `crates/brainiak-agents/src/lib.rs` — use timeout in agent loop

**Problem (from Architect Audit):** `prepare_context` may hang on slow LLM. No timeout or cancellation mechanism exists.

**Solution:** Wrap all LLM calls with `tokio::time::timeout`:
```rust
use tokio::time::timeout;

async fn chat_with_timeout(client: &dyn ModelClient, request: ChatRequest, timeout_dur: Duration) -> Result<ChatResponse> {
    match timeout(timeout_dur, client.chat(request)).await {
        Ok(Ok(response)) => Ok(response),
        Ok(Err(e)) => Err(anyhow!("LLM call failed: {e}")),
        Err(_) => Err(anyhow!("LLM call timed out after {timeout_dur:?}")),
    }
}
```

**Acceptance:**
- [ ] All LLM calls have configurable timeout (default 30s)
- [ ] Timeout returns clear error (not hang)
- [ ] Agent loop continues after timeout (doesn't crash)
- [ ] Timeout value configurable per provider

---

### 3.10 RAI-2505: Fix Email PII Regex for International Domains

**Files:**
- `crates/brainiak-core/src/pii.rs` — extend email regex

**Problem:** Current email regex `[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}` misses Unicode domain names (e.g., `user@例え.jp`).

**Solution:** Update regex to support internationalized domain names:
```rust
// Support Unicode letters in domain part
Regex::new(r"(?i)\b[A-Z0-9._%+-]+@[\p{L}0-9.-]+\.[\p{L}]{2,}\b").unwrap()
```

**Acceptance:**
- [ ] Internationalized emails detected (e.g., user@例え.jp)
- [ ] ASCII emails still detected
- [ ] No false positives on normal code

---

## 4. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| AGE-2501: Human-in-the-loop | 13 | Full-stack |
| AGE-2502: Context window management | 5 | Backend |
| RAI-2501: Privacy notice + telemetry consent | 5 | Full-stack |
| RAI-2502: PII in Dashboard | 3 | Frontend |
| RAI-2503: Multilingual classifier | 5 | Backend |
| RAI-2504: Budget enforcement in Dashboard | 3 | Frontend |
| RAI-2505: Fix email PII regex | 1 | Backend |
| SEC-2501: Provider failover | 8 | Backend |
| PERF-2501: Benchmark suite + bundle | 8 | DevOps/Frontend |
| PERF-2502: LLM cancellation tokens | 3 | Backend |
| **Total** | **54** | — |

## 5. What Was Deferred (Post-v1.0 Backlog)

| Ticket | Reason |
|--------|--------|
| God crate refactor (brainiak-app-service) | Large architectural change requiring dedicated planning |
| Dashboard i18n full implementation (PT/ES/FR/DE) | Requires translation pipeline and ~700 string extractions |
| OpenAPI/Swagger specification | Documentation scope, not functional |
| No Storybook for component documentation | Frontend tooling, lower priority |
| No REST API reference documentation | Documentation scope, lower priority |
| No CONTRIBUTING.md | Requires agreement on contribution workflow |
| No troubleshooting guide | Documentation scope |
| No Architecture Decision Records (ADRs) | Documentation scope |
| SafeCoder runtime enforcement for "no delete" | Agent safety, low likelihood of occurrence |
| Per-workspace ContextBudget configurability | Nice-to-have, current defaults work |
| TrustLevel enforcement in policy engine | Multi-user feature not yet needed |
| Window state persistence in Tauri | Desktop polish, low priority |
| Node label truncation in graph (24 chars) | Visualization polish |
| Drag-and-drop for workspace creation | Desktop UX enhancement |