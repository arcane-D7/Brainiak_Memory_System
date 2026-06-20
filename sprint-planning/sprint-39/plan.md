# Sprint 39: Context Compilation & Conversation Graph Runtime

> **Date:** 2026-06-20
> **Sprint:** 39
> **Theme:** Wire context compiler and conversation graph into the pipeline
> **Duration:** 2 weeks
> **Dependencies:** Sprint 38 (GatewayPipeline)
> **Status:** ✅ Complete
> **Audit Reference:** Context/Graph Engine 2.0/10

---

## 1. Executive Summary

The audit found that the context compiler and conversation graph modules are well-designed but completely disconnected from the runtime. `CompiledContext` struct doesn't exist, `GatewayState` has no `Storage` field, and the chat handler makes zero context/graph calls.

This sprint wires:
- Workspace resolution (step 6)
- Task classification (step 7)
- Context compilation (step 10)
- Safe rehydration (step 18)
- Conversation graph persistence (step 19)

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Create `CompiledContext` struct | Unified return type with all 9 fields | Context #1 |
| G2 | Create `ContextCompiler` orchestrator | Orchestrates workspace → skills → rules → budget | Context #2 |
| G3 | Wire context compilation into pipeline | Context compiled before provider call | Context #3 |
| G4 | Wire `Storage` into `GatewayState` | Enables graph persistence | Storage #2 |
| G5 | Wire conversation graph node creation | Nodes persisted on every request | Graph #1 |
| G6 | Wire conversation graph edge creation | Edges persisted on every request | Graph #2 |
| G7 | Wire graph retrieval into context compilation | Relevant nodes retrieved from previous conversations | Graph #3 |
| G8 | Wire safe rehydration after response | Placeholders restored in final response | Security C2 |

---

## 3. Tickets

### UX-3901: Create `CompiledContext` Struct

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/context/mod.rs`

**Description:**

Create the unified context output type:

```rust
pub struct CompiledContext {
    pub system_additions: Vec<String>,
    pub project_rules: Vec<String>,
    pub selected_skills: Vec<SelectedSkill>,
    pub selected_tools: Vec<ToolSpec>,
    pub memory_nodes: Vec<GraphNode>,
    pub file_snippets: Vec<FileSnippet>,
    pub prior_decisions: Vec<DecisionNode>,
    pub total_token_estimate: usize,
    pub discarded_items: Vec<DiscardedContextItem>,
}
```

**Acceptance Criteria:**
- `CompiledContext` struct exists with all 9 fields
- `SelectedSkill`, `FileSnippet`, `DecisionNode`, `DiscardedContextItem` types defined
- Unit tests for construction and serialization

---

### UX-3902: Create `ContextCompiler` Orchestrator

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/context/compiler.rs` (new)

**Description:**

Create the orchestrator that ties together workspace resolution, skill loading, rule compilation, budget management, and graph retrieval:

```rust
pub struct ContextCompiler {
    workspace_resolver: WorkspaceResolver,
    skill_library: SkillLibrary,
    rule_compiler: RuleCompiler,
    budget_manager: BudgetManager,
    graph_retriever: Retriever,
}

impl ContextCompiler {
    pub fn compile(&self, request: &BrainiakCanonicalRequest, workspace: &str, task_type: &TaskType) -> Result<CompiledContext>;
}
```

**Acceptance Criteria:**
- `ContextCompiler` orchestrates all sub-modules
- `compile()` returns a `CompiledContext` with all fields populated
- Token budget is enforced — context never exceeds configured limit
- Discarded items are explainable

---

### UX-3903: Wire Context Compilation into Pipeline

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

Add context compilation as step 10 in the pipeline:

```rust
// Step 6: Resolve workspace
let workspace = self.workspace_resolver.resolve_from_alias(&canonical)?;
// Step 7: Classify task type
let task_type = self.classify_task(&canonical);
// Step 10: Compile context
let context = self.context_compiler.compile(&canonical, &workspace, &task_type)?;
// Inject context into canonical request
self.inject_context(&mut canonical, &context);
```

**Acceptance Criteria:**
- Context is compiled before provider call
- Compiled context is injected into the request
- `context_tokens_injected` and `skills_injected` telemetry fields are populated

---

### UX-3904: Wire `Storage` into `GatewayState`

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/lib.rs`
- `crates/brainiak-gateway/src/config.rs`

**Description:**

Add `Storage` to `GatewayState` and configure the storage path:

```rust
pub struct GatewayState {
    // ... existing fields ...
    pub storage: Option<Arc<Storage>>,
}
```

Storage path configured via:
- `BRAINIAK_STORAGE_PATH` env var
- `storage.path` in `brainiak.providers.yaml`
- Default: `~/.brainiak/gateway.db`

**Acceptance Criteria:**
- `Storage` is opened at startup and stored in `GatewayState`
- Storage path is configurable
- Telemetry persists across restarts
- Graph nodes persist across restarts

---

### UX-3905: Wire Conversation Graph Node Creation

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/graph/mod.rs`

**Description:**

On every request, create graph nodes:

```rust
// After request received:
graph_store.append_node(UserRequest { content, request_id, ... });
// After redaction:
graph_store.append_node(SanitizedPrompt { content, request_id, ... });
// After context compilation:
graph_store.append_node(ContextCompilation { context_summary, ... });
// After provider call:
graph_store.append_node(ProviderCall { provider, model, ... });
// After response:
graph_store.append_node(AssistantResponse { content, ... });
```

**Acceptance Criteria:**
- At least 5 node types are created per request
- Nodes are persisted to SQLite
- Nodes survive restart
- `conversation_id` links nodes in the same conversation

---

### UX-3906: Wire Conversation Graph Edge Creation

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

Create edges between nodes:

```rust
graph_store.append_edge(part_of_conversation { source, target });
graph_store.append_edge(belongs_to_project { source, target });
graph_store.append_edge(mentions_file { source, target });
graph_store.append_edge(uses_skill { source, target });
```

**Acceptance Criteria:**
- At least 3 edge types are created per request
- Edges are persisted to SQLite
- Edges survive restart

---

### UX-3907: Wire Graph Retrieval into Context Compilation

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/context/compiler.rs`

**Description:**

Before compiling context, retrieve relevant nodes from previous conversations:

```rust
let candidates = self.graph_retriever.retrieve(&RetrievalContext {
    workspace_id: &workspace,
    current_request: &canonical,
    security_label: SecurityLabel::Public,
    max_tokens: budget,
});
// Add relevant candidates to CompiledContext.memory_nodes
```

**Acceptance Criteria:**
- Relevant nodes from previous conversations are retrieved
- Security filtering works (Secret nodes not retrieved for remote providers)
- Scored ranking works (higher relevance = higher priority)
- Retrieved nodes are added to `CompiledContext.memory_nodes`

---

### UX-3908: Wire Safe Rehydration After Response

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/security/rehydrator.rs`

**Description:**

After sanitization, safely rehydrate placeholders:

```rust
// Step 18: Rehydrate
let rehydrated = self.rehydrator.rehydrate(&sanitized, &vault)?;
// Only rehydrate placeholders from the authorized set
// Reject model-invented placeholders
```

**Acceptance Criteria:**
- `Rehydrator::rehydrate()` is called after sanitization
- Only authorized placeholders are rehydrated
- Model-invented placeholders are rejected
- `placeholders_rehydrated` telemetry field is populated
- Integration test proves rehydration works end-to-end

---

## 4. Pipeline Step Mapping

| Step | Sprint 39 Status |
|------|:---:|
| 6. Resolve workspace | ✅ **NEW** |
| 7. Classify task type | ✅ **NEW** |
| 10. Compile context | ✅ **NEW** |
| 18. Rehydrate placeholders | ✅ **NEW** |
| 19. Persist graph | ✅ **NEW** |

**Sprint 39 wires 5 more steps — bringing total from 11 to 16 of 20.**

---

## 5. Acceptance Criteria

```
✅ CompiledContext struct exists with all 9 fields.
✅ ContextCompiler orchestrates workspace, skills, rules, budget, and graph retrieval.
✅ Context is compiled before every provider call.
✅ Storage is wired into GatewayState and persists across restarts.
✅ Conversation graph nodes are created on every request.
✅ Conversation graph edges are created on every request.
✅ Graph retrieval works and feeds into context compilation.
✅ Safe rehydration works after response.
✅ All existing tests still pass.
✅ Health check: 7/7 gates pass.
```

> **Completion Note:** All 8 tickets (UX-3901 through UX-3908) were implemented and verified. The pipeline now wires 16 of 20 steps. Health check passes all 7 gates.
