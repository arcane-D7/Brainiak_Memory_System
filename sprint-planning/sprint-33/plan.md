# Sprint 33: Local AI Gateway — Conversation Graph

> **Date:** 2026-06-19
> **Sprint:** 33
> **Theme:** Replace linear conversation history with a graph-based retrieval system
> **Duration:** 2 weeks
> **Dependencies:** Sprint 32 (Context Compiler)
> **Status:** ✅ Complete (2026-06-19, 108 new tests)
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P4 (§3.18, §3.19, §3.20, §3.21)

---

## 1. Executive Summary

Sprint 33 creates the **conversation graph** — instead of re-sending linear history, Brainiak saves conversation turns as nodes with typed edges, enabling deterministic retrieval of relevant context from current and past conversations.

**Goal:** History stops growing linearly. Context becomes a retrievable graph.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Graph nodes for conversation turns | Turns saved as typed nodes |
| G2 | Typed edges between nodes | Relationships tracked (mentions_file, caused_error, etc.) |
| G3 | Deterministic retrieval with scoring | Relevant nodes retrieved by score |
| G4 | Relevance progression states | Nodes transition through lifecycle states |
| G5 | Cross-conversation retrieval | Nodes from other conversations of same project |

---

## 3. Technical Specification

### GW-3301: Graph Nodes & Edges

**Priority:** P4 — MEDIUM
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/graph/nodes.rs` — NEW
- `crates/brainiak-gateway/src/graph/edges.rs` — NEW
- `crates/brainiak-storage/src/lib.rs` — add graph tables

**Solution:** Node types:
```txt
Conversation, Turn, UserRequest, AssistantAnswer, ToolCall, ToolResult,
FileReference, CodeSymbol, Error, Command, TestResult, Decision, Constraint,
SecretReference, Task, Todo, Summary
```

Each node:
```rust
GraphNode {
    id,
    project_id,
    conversation_id,
    node_type,
    timestamp,
    content_redacted,
    content_hash,
    embedding_id,
    source,
    security_label,
    confidence,
    metadata,
}
```

Edge types:
```txt
mentions_file, mentions_symbol, caused_error, resolved_by, depends_on,
contradicts, supersedes, same_task_as, similar_to, uses_secret_placeholder,
validated_by
```

**Acceptance:**
- [ ] Graph node types defined and stored in SQLite
- [ ] Edge types defined and stored
- [ ] Nodes created for each conversation turn
- [ ] Edges created based on content analysis
- [ ] Content stored redacted (secrets replaced)
- [ ] Unit tests for node/edge creation

---

### GW-3302: Deterministic Retrieval & Scoring

**Priority:** P4 — MEDIUM
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/graph/retrieval.rs` — NEW
- `crates/brainiak-gateway/src/graph/scoring.rs` — NEW

**Solution:** Score base:
```txt
score =
  semantic_similarity * 0.35
+ same_project * 0.20
+ same_files * 0.15
+ active_task * 0.15
+ recency_decay * 0.10
+ pinned_decision * 0.05
- stale_penalty
- contradiction_penalty
- security_penalty
```

Ranking is auditable:
```txt
node_id, score, matched_features, why_selected, token_cost
```

**Acceptance:**
- [ ] Retrieval returns ranked nodes by score
- [ ] Score formula implemented with all factors
- [ ] Ranking is auditable (why each node was selected)
- [ ] Token cost tracked per node
- [ ] Unit tests for scoring with various inputs

---

### GW-3303: Relevance Progression

**Priority:** P4 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/graph/progression.rs` — NEW

**Solution:** Implement node lifecycle states:
```txt
candidate → selected → used → validated → pinned
                ↓           ↓
             stale    contradicted → discarded
             ↓
         superseded
```

Examples:
- A resolved error from 2 weeks ago loses priority (stale)
- A validated architectural decision stays pinned
- A solution contradicted by a failing test receives penalty

**Acceptance:**
- [ ] Node states implemented (candidate, selected, used, validated, pinned, stale, superseded, contradicted, discarded)
- [ ] State transitions based on usage and validation
- [ ] Stale penalty applied based on age
- [ ] Contradiction penalty applied when contradicted
- [ ] Pinned nodes maintain priority
- [ ] Unit tests for state transitions

---

### GW-3304: Cross-Conversation Retrieval

**Priority:** P4 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/graph/cross_conversation.rs` — NEW

**Solution:** Allow retrieving nodes from other conversations of the same project.

Rules:
- `same_project` has high priority
- `same_files/symbols` increases score
- Pinned decisions can cross conversations
- Raw old chat does not enter wholesale — only selected nodes
- Security labels respected (no secret-bearing nodes cross conversations)

**Acceptance:**
- [ ] Cross-conversation retrieval works for same project
- [ ] Same files/symbols boost score
- [ ] Pinned decisions cross conversations
- [ ] Only selected nodes enter (not raw history)
- [ ] Security-labeled nodes excluded
- [ ] Unit tests for cross-conversation retrieval

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/graph/mod.rs` | NEW — graph module |
| `crates/brainiak-gateway/src/graph/nodes.rs` | NEW — node types and storage |
| `crates/brainiak-gateway/src/graph/edges.rs` | NEW — edge types and storage |
| `crates/brainiak-gateway/src/graph/retrieval.rs` | NEW — retrieval logic |
| `crates/brainiak-gateway/src/graph/scoring.rs` | NEW — scoring formula |
| `crates/brainiak-gateway/src/graph/progression.rs` | NEW — lifecycle states |
| `crates/brainiak-gateway/src/graph/cross_conversation.rs` | NEW — cross-conversation retrieval |
| `crates/brainiak-storage/src/lib.rs` | Add graph tables (nodes, edges) |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3301: Graph nodes & edges | 8 | Backend |
| GW-3302: Retrieval & scoring | 8 | Backend |
| GW-3303: Relevance progression | 5 | Backend |
| GW-3304: Cross-conversation retrieval | 5 | Backend |
| **Total** | **26** | — |

## 6. Expected Outcome

```txt
History stops growing linearly.
Context becomes a retrievable graph.
Relevant nodes from past conversations enter when useful.
```
