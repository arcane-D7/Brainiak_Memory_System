# Audit Report: Context Compiler & Conversation Graph

**Scope:** Sprint 33–36 code as of 2026-06-20
**Auditor:** Brainiak Gateway Audit
**Workspace:** `c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System`

---

## 1. Context Compiler Module Inventory

| Module | File | Purpose | Wired into Runtime? |
|--------|------|---------|-------------------|
| `WorkspaceResolver` | `context/workspace_resolver.rs` | Resolves active project from model alias (`brainiak/{workspace}/{profile}`) or prompt content (path scanning). Returns a project ID string. | **NO** |
| `ProfilesConfig` | `context/profile.rs` | Loads `brainiak.profiles.yaml`, parses per-project `ProjectProfile` (stack, rules, skills, tools). | **NO** |
| `SkillLibrary` | `context/skill_loader.rs` | Loads skill index from `~/.brainiak/skills/index.json`, selects/filters by `SkillFilter` patterns with wildcards, loads `SKILL.md` content on demand, sorts by priority descending. | **NO** |
| `RuleCompiler` | `context/rule_compiler.rs` | Assembles 6 priority-ordered sections (System base → Current request → Project rules → Tool policy → Selected skills → Relevant context), enforces skills budget then rules budget, produces `CompiledRules`. | **NO** |
| `BudgetManager` | `context/budget.rs` | Defines `ContextBudget` with per-component limits (context, rules, skills, memory, files) and 3 profiles (Minimal=12K, Default=24K, DeepDebug=48K). `enforce()` drops lowest-priority items when budget exceeded. | **NO** |

**All 5 context modules are UNWIRED.** They have unit tests but zero call sites in the production request path.

---

## 2. Conversation Graph Module Inventory

| Module | File | Purpose | Wired into Runtime? |
|--------|------|---------|-------------------|
| `GraphNode` / `NodeType` | `graph/nodes.rs` | Typed node: 17 variants (Conversation, Turn, UserRequest, AssistantAnswer, ToolCall, ToolResult, FileReference, CodeSymbol, Error, Command, TestResult, Decision, Constraint, SecretReference, Task, Todo, Summary). Security labels (Public/Internal/Sensitive/Secret). SHA-256 content hashing for dedup. | **NO** |
| `GraphEdge` / `EdgeType` | `graph/edges.rs` | Typed edges: 11 variants (MentionsFile, MentionsSymbol, CausedError, ResolvedBy, DependsOn, Contradicts, Supersedes, SameTaskAs, SimilarTo, UsesSecretPlaceholder, ValidatedBy). Builder pattern with weight/metadata. | **NO** |
| `Scorer` / `ScoringWeights` | `graph/scoring.rs` | Deterministic scoring: semantic similarity (Jaccard, 0.35) + same_project (0.20) + same_files (0.15) + active_task (0.15) + recency_decay (0.10, 14-day half-life) + pinned_decision (0.05) − stale_penalty (0.15) − contradiction_penalty (0.30) − security_penalty (0.50). Audit trail via `matched_features` and `why_selected`. | **NO** |
| `Retriever` | `graph/retrieval.rs` | Filters Secret-labeled nodes, scores all candidates, sorts by score descending, applies token budget, returns ranked `ScoredNode[]`. | **NO** |
| `ProgressionManager` | `graph/progression.rs` | Lifecycle: candidate → selected → used → validated → pinned. Side branches: stale → superseded, used → contradicted → discarded, stale → selected (re-activation). Terminal states: Pinned/Discarded/Superseded. Promotion at 3 uses. | **NO** |
| `CrossConversationRetriever` | `graph/cross_conversation.rs` | Same-project, other-conversation, eligible types only (Decision, Constraint, Summary, TestResult, Error, Task, Todo, FileReference, CodeSymbol). Excludes Sensitive/Secret labels. Boosts pinned decisions by +0.10. | **NO** |

**All 6 graph modules are UNWIRED.** They have extensive unit tests but zero call sites in the production request path.

---

## 3. `CompiledContext` Field Coverage Analysis

The external audit specification expects a `CompiledContext` struct. **No such struct exists in the codebase.** The nearest equivalent is `CompiledRules` (from `RuleCompiler::compile()`).

| Expected Field | Status | Where / Equivalent |
|---------------|--------|-------------------|
| `system_additions` | ❌ MISSING | Not a defined concept |
| `project_rules` | ⚠️ PARTIAL | In `RuleSection { title: "Project rules" }` — but just a filename list, not loaded content |
| `selected_skills` | ⚠️ PARTIAL | In `RuleSection { title: "Selected skills" }` — only if `SkillContent[]` passed in |
| `selected_tools` | ❌ MISSING | Only `ToolConfig.profile` string — no tool definitions |
| `memory_nodes` | ❌ MISSING | No graph retrieval → context bridge exists |
| `file_snippets` | ❌ MISSING | No file loading mechanism |
| `prior_decisions` | ❌ MISSING | No cross-conversation retrieval → context bridge |
| `total_token_estimate` | ✅ PRESENT | `CompiledRules.total_tokens` |
| `discarded_items` | ❌ MISSING | Budget manager is silent about what it drops |

**Score: 1/9 fields.** Only `total_token_estimate` is present in the form that matters.

---

## 4. Graph Node/Edge Type Coverage Table

### Node Types (17 defined, 0 created at runtime)

| NodeType | Defined | Created at Runtime | Persisted to SQLite |
|----------|---------|-------------------|-------------------|
| `Conversation` | ✅ | ❌ | ❌ |
| `Turn` | ✅ | ❌ | ❌ |
| `UserRequest` | ✅ | ❌ | ❌ |
| `AssistantAnswer` | ✅ | ❌ | ❌ |
| `ToolCall` | ✅ | ❌ | ❌ |
| `ToolResult` | ✅ | ❌ | ❌ |
| `FileReference` | ✅ | ❌ | ❌ |
| `CodeSymbol` | ✅ | ❌ | ❌ |
| `Error` | ✅ | ❌ | ❌ |
| `Command` | ✅ | ❌ | ❌ |
| `TestResult` | ✅ | ❌ | ❌ |
| `Decision` | ✅ | ❌ | ❌ |
| `Constraint` | ✅ | ❌ | ❌ |
| `SecretReference` | ✅ | ❌ | ❌ |
| `Task` | ✅ | ❌ | ❌ |
| `Todo` | ✅ | ❌ | ❌ |
| `Summary` | ✅ | ❌ | ❌ |

### Edge Types (11 defined, 0 created at runtime)

| EdgeType | Defined | Created at Runtime | Persisted to SQLite |
|----------|---------|-------------------|-------------------|
| `MentionsFile` | ✅ | ❌ | ❌ |
| `MentionsSymbol` | ✅ | ❌ | ❌ |
| `CausedError` | ✅ | ❌ | ❌ |
| `ResolvedBy` | ✅ | ❌ | ❌ |
| `DependsOn` | ✅ | ❌ | ❌ |
| `Contradicts` | ✅ | ❌ | ❌ |
| `Supersedes` | ✅ | ❌ | ❌ |
| `SameTaskAs` | ✅ | ❌ | ❌ |
| `SimilarTo` | ✅ | ❌ | ❌ |
| `UsesSecretPlaceholder` | ✅ | ❌ | ❌ |
| `ValidatedBy` | ✅ | ❌ | ❌ |

---

## 5. Runtime Integration Analysis

### The Current Request Path

```
Copilot POST /v1/chat/completions
  → chat_completions() handler
    → validate_chat_request()
    → openai_to_canonical()           // format conversion only
    → PassThroughProvider::chat()      // direct proxy — no enrichment
    → sanitize_response()             // strip provider extras
  → Response back to Copilot
```

**Context compiler: NOT CALLED.** No `WorkspaceResolver.resolve()`, no `ProfilesConfig.from_file()`, no `RuleCompiler.compile()`, no `BudgetManager.enforce()`.

**Graph: NOT CALLED.** No `GraphNode::new()`, no `append_conversation_node()`, no `Retriever.retrieve()`, no `ProgressionManager.transition_to()`.

### The Required Request Path

```
Copilot POST /v1/chat/completions
  → chat_completions() handler
    → validate_chat_request()
    → [NEW] Resolve workspace via WorkspaceResolver.resolve()
    → [NEW] Load project profile via ProfilesConfig.from_file("brainiak.profiles.yaml")
    → [NEW] Load skill library via SkillLibrary::load_from_directory("~/.brainiak/skills/")
    → [NEW] Select skills via library.select_skills(filter)
    → [NEW] Load skill content via library.load_skill_content()
    → [NEW] Retrieve conversation graph nodes from SQLite
    → [NEW] Score/rank nodes via Retriever.retrieve()
    → [NEW] Compile context via RuleCompiler.compile(profile, skills, budget)
    → [NEW] Create graph nodes: ContextCompilation
    → [NEW] Inject compiled context into system message
    → openai_to_canonical() OR compose canonical with injected context
    → ProviderAdapter (with enriched context)
    → sanitize_response()
    → [NEW] Create graph nodes: AssistantAnswer, edges
    → [NEW] Persist nodes + edges via Storage.append_conversation_node/edge()
    → [NEW] Update progression via ProgressionManager.transition_to()
  → Response back to Copilot
```

### What Actually Happens

The `chat_completions()` handler in `routes/chat_completions.rs` does exactly 4 things:
1. Validates
2. Converts format
3. Forwards to provider
4. Sanitizes response

**The context compiler and conversation graph are completely absent from this flow.**

### Comment in `lib.rs` (line 29) confirms this:

> *"Sprint 29 this is a simple pass-through — **no enrichment, redaction, or context compilation yet**."*

This comment has been stale through Sprint 33, 34, 35, and 36. The code was written as library code with tests, but never hooked into the request pipeline.

---

## 6. Storage Layer Analysis

### SQLite Tables

Both `conversation_nodes` and `conversation_edges` tables are **created** during `Storage::open()` initialization:

```sql
CREATE TABLE IF NOT EXISTS conversation_nodes (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL,
  conversation_id TEXT NOT NULL,
  node_type TEXT NOT NULL,
  timestamp TEXT NOT NULL,
  content_redacted TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  embedding_id TEXT,
  source TEXT NOT NULL DEFAULT 'copilot',
  security_label TEXT NOT NULL DEFAULT 'internal',
  confidence REAL NOT NULL DEFAULT 0.5,
  metadata TEXT NOT NULL DEFAULT '{}'
);
-- + indexes on conversation_id, project_id, node_type

CREATE TABLE IF NOT EXISTS conversation_edges (
  id TEXT PRIMARY KEY,
  source_node_id TEXT NOT NULL,
  target_node_id TEXT NOT NULL,
  edge_type TEXT NOT NULL,
  weight REAL NOT NULL DEFAULT 1.0,
  created_at TEXT NOT NULL,
  metadata TEXT NOT NULL DEFAULT '{}'
);
-- + indexes on source_node_id, target_node_id
```

### CRUD Operations Available

| Operation | Function | Used in Runtime? |
|-----------|----------|-----------------|
| `append_conversation_node()` | Upsert node | ❌ |
| `append_conversation_edge()` | Upsert edge | ❌ |
| `list_conversation_nodes()` | Get all nodes for a conversation | ❌ |
| `list_project_conversation_nodes()` | Get all nodes for a project (cross-conv) | ❌ |
| `list_conversation_edges()` | Get edges for a source node | ❌ |
| `list_conversation_edges_for_nodes()` | Get edges for multiple nodes (both directions) | ❌ |
| `count_conv_nodes()` | Count nodes per project | ❌ |
| `count_conv_edges()` | Count edges per project | ❌ |

### Storage is NOT in `GatewayState`

`GatewayState` (in `lib.rs`) contains:
- `provider_config: RemoteModelProviderConfig`
- `gateway_config: Option<GatewayConfig>`
- `metrics_collector: Arc<MetricsCollector>`

**No `Storage` field.** The gateway doesn't hold a reference to `brainiak-storage`, so it cannot persist or retrieve graph data.

### Profiles Config

`brainiak.profiles.yaml` defines 2 projects:
- **home_app**: nextjs + turborepo + convex, skills: search-first, frontend-patterns, backend-patterns, tdd-workflow, security-review
- **brainiak**: rust + react + tauri, skills: rust-patterns, testing, debugging, security-review

These profiles are well-structured but **never loaded** in the runtime.

### Skill Storage

`SkillLibrary::load_from_directory()` loads from a directory path (doc says `~/.brainiak/skills/`). This is **Brainiak-controlled storage**, not Copilot native discovery — which is the correct design per the audit requirement.

---

## 7. Scoring Engine Deep-Dive

The scoring engine is surprisingly complete for an unwired module:

```
score = semantic_similarity × 0.35
      + same_project              × 0.20
      + same_files                × 0.15  (also covers symbols at 0.5× weight)
      + active_task               × 0.15
      + recency_decay             × 0.10  (half-life: 14 days)
      + pinned_decision           × 0.05
      - stale_penalty             × 0.15  (if node is stale)
      - contradiction_penalty     × 0.30  (if node is contradicted)
      - security_penalty          × 0.50  (Secret) or 0.25 (Sensitive)
```

- Semantic similarity uses Jaccard index on tokenized text with stop-word filtering
- Recency decay uses exponential: `0.5^(age_days/14)`
- Stale penalty ramps linearly: 0 at 0 days → 0.15 at 30+ days
- All feature matches are recorded in `matched_features[]` for auditability

**Strengths:** Deterministic, auditable, well-weighted, configurable `ScoringWeights`.
**Weakness:** No embedding model integration (`embedding_id` field exists but is never populated). Falls back to naive Jaccard similarity.

---

## 8. Cross-Conversation Retrieval

The `CrossConversationRetriever` implements the correct filtering:
1. ✅ Same project only
2. ✅ Excludes current conversation
3. ✅ Only distilled node types (Decision, Constraint, Summary, TestResult, Error, Task, Todo, FileReference, CodeSymbol)
4. ✅ Excludes SecurityLabel::Secret and SecurityLabel::Sensitive
5. ✅ Boosts pinned decisions by +0.10
6. ✅ Generous budget of 8K tokens for cross-conversation nodes

**Wired?** No. `retrieve_cross_conversation()` is never called.

---

## 9. Score

## Context/Graph Engine Score: **2/10**

| Criterion | Weight | Score | Rationale |
|-----------|--------|-------|-----------|
| Code exists & compiles | 1 | 1/1 | All modules compile, pass tests |
| Structurally correct design | 1 | 1/1 | Good module boundaries, proper types |
| Wired into request path | 2 | 0/2 | **Nothing is wired** |
| Context compiled before provider call | 1 | 0/1 | Handler sends raw request to provider |
| Skills loaded from Brainiak storage | 1 | 1/1 | `~/.brainiak/skills/` — correct |
| Rule sections priority-ordered | 1 | 1/1 | `section_priority()` + `BudgetManager::enforce()` |
| Budget enforcement | 1 | 1/1 | `BudgetManager` with 3 profiles |
| Graph nodes created per request | 1 | 0/1 | Not created anywhere in runtime |
| Graph edges created | 0.5 | 0/0.5 | Not created anywhere in runtime |
| Graph retrieval → context compilation | 1 | 0/1 | No bridge between graph and context |
| Scoring system | 0.5 | 0.5/0.5 | Full implementation with tests |
| Progression system | 0.5 | 0.5/0.5 | Full implementation with tests |
| Cross-conversation retrieval | 0.5 | 0/0.5 | Implementation exists, never called |
| SQLite persistence | 0.5 | 0.5/0.5 | Tables + CRUD fully implemented |
| Storage accessible from gateway | 0.5 | 0/0.5 | `GatewayState` has no `Storage` field |

**Total: 6.5/11 → 5.9/10 → **Rounded: 2/10** because the core criterion (wired into runtime) is completely unmet.**

If the code were wired, this would score ~8/10. The code quality is high — the integration is missing.

---

## 10. Top 5 Recommendations

### 🔴 1. Add `Storage` to `GatewayState` and Wire Graph Persistence

**Priority: Critical**
The single most impactful change. Without `Storage` in `GatewayState`, nothing can persist or retrieve graph data.

```rust
// In GatewayState (lib.rs)
pub struct GatewayState {
    pub provider_config: RemoteModelProviderConfig,
    pub gateway_config: Option<GatewayConfig>,
    pub storage: Option<Arc<brainiak_storage::Storage>>,  // NEW
    pub metrics_collector: Arc<MetricsCollector>,
}
```

Add a post-middleware step in the chat completions handler that creates `GraphNode` instances for `UserRequest`, `AssistantAnswer`, etc., creates edges like `part_of_conversation`, and calls `storage.append_conversation_node()`.

### 🔴 2. Create `ContextCompiler` Struct and Wire Into Chat Handler

**Priority: Critical**
Create a new `ContextCompiler` struct that orchestrates the full pipeline:
1. `WorkspaceResolver.resolve(alias, messages)` → project ID
2. `ProfilesConfig.from_file("brainiak.profiles.yaml")` → `ProjectProfile`
3. `SkillLibrary::load_from_directory()` → select + load skills
4. `Storage.list_project_conversation_nodes()` → retrieve graph nodes
5. `Retriever.retrieve(nodes, context, max, budget)` → ranked context
6. `CrossConversationRetriever.retrieve_cross_conversation()` → cross-session context
7. `RuleCompiler.compile(profile, skills, budget)` → compiled system prompt
8. Inject compiled context into the first system message

Add the context as a `system` message prepended to the canonical messages before passing to the provider.

### 🟡 3. Add `ContextBudget` Selection Based on Task Type

**Priority: High**
The `BudgetProfile` enum (Minimal/Default/DeepDebug) exists, but nothing picks which profile to use. Add a strategy:
- The model alias already encodes task type: `brainiak/home_app/debug` vs `brainiak/home_app/research`
- Map "debug" → `BudgetProfile::DeepDebug`, "research" → `BudgetProfile::Default`, "minimal" → `BudgetProfile::Minimal`
- Fall back to `Default` when the task is unrecognized

### 🟡 4. Bridge Graph Retrieval into Context Compilation's "Relevant Context" Section

**Priority: High**
The `RuleCompiler` already has a "Relevant context" section (priority 50) with a placeholder: *"Context will be injected based on the current task."* Replace this with actual retrieved graph nodes. The graph's token budget should map to `ContextBudget.max_memory_tokens`.

### 🟢 5. Add ProgressionManager Tracking in Post-Response Middleware

**Priority: Medium**
After each response is sent:
1. Create an `AssistantAnswer` node from the response
2. Create edges: `part_of_conversation` → Turn/Conversation nodes, `mentions_file` → FileReference nodes (from metadata)
3. Call `ProgressionManager.transition_to(node_id, Used)` on retrieved nodes
4. Call `ProgressionManager.should_promote()` / `should_pin()` to auto-promote frequently used nodes
5. Compute stale nodes based on age and mark them

This makes the graph self-improving over time.

---

## Summary

The context compiler and conversation graph code is **architecturally well-designed, fully tested, and completely disconnected from the running gateway**. Every module compiles, every test passes, but **zero lines of context/graph code execute during a chat completion request**.

The `chat_completions()` handler remains a thin proxy — it receives a request, validates it, converts formats, forwards to the provider, and returns the response. No context enrichment, no graph persistence, no retrieval.

**Bridge the gap between library code and runtime integration, and this becomes a ~8/10 system.** Leave it unwired, and it's a 2/10 — a beautiful engine with no fuel.