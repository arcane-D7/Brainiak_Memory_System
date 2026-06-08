# MCP Tools

Brainiak exposes an MCP (Model Context Protocol) server via JSON-RPC 2.0 over stdio.
Start it with `brainiak mcp start`.

## Tools

### Knowledge & Context (6)
- `prepare_context_pack` — Find relevant files, symbols, memory, and policy notes for a coding task.
- `get_workspace_orientation` — Return workspace overview (top files, symbols, import hubs, detected technology, index freshness).
- `find_symbol` — Locate a function, class, or type by name across the index.
- `find_file_by_intent` — Natural-language file search (e.g., "the auth middleware").
- `search_workspace` — Full-text search across all indexed files and symbols. Supports `kinds` filter and `limit`.
- `get_related_tests` — Find tests related to a source file or module. Returns `heuristic` and `matched_by` metadata.

### Memory & Events (3)
- `record_memory_event` — Record an observation, decision, error, or warning to workspace memory. Validates `event_type` against canonical enum, scrubs secrets server-side, supports `dedupe_key`.
- `search_workspace_memory` — Hybrid BM25 + embedding search across recorded events and episodes.
- `search_global_knowledge` — Search the cross-workspace global knowledge base.

### File Operations (3)
- `read_file` — Read a workspace file with optional `offset`/`limit`. Blocks absolute paths, `..` traversal, and protected paths (`.env`, `.ssh/`, keys, etc.).
- `write_file` — Write content to a workspace file. Supports `create_if_missing`, blocks protected paths.
- `apply_patch` — Apply a unified diff patch to a specific file. Blocks protected paths.

### Operations & Safety (4)
- `preview_patch` — Show a diff/patch preview before applying so an agent can review changed lines. Detects destructive changes, renames, and protected path modifications.
- `run_health_checks` — Run language-specific health checks (`cargo check`, `npm/pnpm typecheck`, `cargo test --no-run`) in the workspace. Returns `health_token` if all pass.
- `run_task` — Execute an allowed sandboxed task (subject to policy evaluation).
- `list_allowed_tasks` — List built-in and custom sandboxed tasks available for the workspace.

### Audit & Configuration (2)
- `consolidate_memory` — Consolidate raw memory events into searchable episodes and facts. Supports `dry_run`.
- `list_subagents` — List configured subagent profiles for the workspace.

---

## Notes

- All tools return JSON. Errors use MCP error codes (`-32600` to `-32603`, `0` for policy deny).
- `prepare_context_pack` is the primary entry point — it orchestrates indexing, memory search, graph themes, snippet extraction, policy filtering, token budgeting, and optional embedding reranking in a single call.
- `search_workspace_memory` requires a configured embedding provider for semantic similarity; falls back to BM25 lexical search if embeddings are unavailable.
- `record_memory_event` performs server-side deduplication when `dedupe_key` is provided. It scrubs secrets (tokens, keys, passwords) before persisting.
- `preview_patch`, `apply_patch`, and `write_file` block protected paths (`.env`, `.ssh/`, `*.key`, `Cargo.lock`, etc.) — attempts return `error: protected_path`.
- `read_file` blocks absolute paths, `..` traversal, and protected paths for security.
