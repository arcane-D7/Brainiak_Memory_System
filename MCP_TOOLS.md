# MCP Tools

Brainiak exposes an MCP (Model Context Protocol) server via JSON-RPC 2.0 over stdio.
Start it with `brainiak mcp start`.

## Tools (12 total)

### Knowledge & Context (6)
- `prepare_context_pack` — Find relevant files, symbols, memory, and policy notes for a coding task.
- `get_workspace_orientation` — Return workspace overview (top files, symbols, import hubs, detected technology).
- `find_symbol` — Locate a function, class, or type by name across the index.
- `find_file_by_intent` — Natural-language file search (e.g., "the auth middleware").
- `search_workspace` — Full-text search across all indexed files and symbols.
- `get_related_tests` — Find tests related to a source file or module.

### Memory & Events (3)
- `record_memory_event` — Record an observation, decision, error, or warning to workspace memory.
- `search_workspace_memory` — Hybrid BM25 + embedding search across recorded events and episodes.
- `search_global_knowledge` — Search the cross-workspace global knowledge base.

### Operations & Safety (2)
- `preview_patch` — Show a diff/patch preview before applying so an agent can review changed lines.
- `run_task` — Execute an allowed sandboxed task (subject to policy evaluation).

### Audit & Backup (1)
- `list_subagents` — List configured subagent profiles for the workspace.

---

## Notes

- All tools return JSON. Errors use MCP error codes (`-32600` to `-32603`, `0` for policy deny).
- `prepare_context_pack` is the primary entry point — it orchestrates indexing, memory search, graph themes, snippet extraction, policy filtering, token budgeting, and optional embedding reranking in a single call.
- `search_workspace_memory` requires a configured embedding provider for semantic similarity; falls back to BM25 lexical search if embeddings are unavailable.
