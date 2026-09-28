# MCP Tools Reference

The MCP server is implemented in `crates/brainiak-mcp`. `build_registry()` is the source of truth for handlers and metadata.

## Transports

Default stdio:

```bash
brainiak mcp start
```

The stdio process reads newline-delimited JSON-RPC 2.0 messages and writes newline-delimited JSON-RPC responses. It also owns a shared local HTTP backend on port `7748` for proxy instances.

Optional HTTP transport:

```bash
brainiak mcp start --transport http --port 7007 --api-key env:BRAINIAK_MCP_TOKEN
```

HTTP endpoints are `GET /health`, `GET /tools`, and `POST /mcp/rpc`. The HTTP listener binds to `0.0.0.0:<port>`; do not expose it without a Bearer token. `BRAINIAK_MCP_TOKEN` is also supported by the HTTP RPC handler.

JSON-RPC methods include `initialize`, `ping`, `tools/list`, and `tools/call`. Tool arguments can include `workspace_id`, `project_id`, and `_proxy_cwd`; the server can resolve workspace and project context from registered roots.

## Visibility and counts

The current registry contains 34 handlers:

- 25 public tools appear in the `tools/list` manifest.
- 9 internal tools are callable by internal flows but are hidden from the manifest.

The manifest entries contain `name`, `description`, `inputSchema`, and `streaming`. Internal metadata is registered with `meta_internal()` and is deliberately excluded from `tools/list`.

## Provider compositions (S101-001)

The MCP server can run as a reduced, independently releasable composition. Set
`BRAINIAK_MCP_PROFILE` to `core`, `memory`, or `full`; `full` is the default and
preserves every public and internal tool.

| Composition | Domains | Notes |
| ----------- | ------- | ----- |
| `full` | All 12 domains | Default; byte-for-byte tool compatibility |
| `memory` | `memory`, `search` | Standalone memory product; no backup/git/conversation tools |
| `core` | orientation, search, context, files, terminal, audit | Excludes memory, backup, git, and conversation domains |

Reduced compositions register only their declared domains, so dispatch of an
out-of-profile tool is a negotiated miss rather than a silent no-op.
`GET /health` and `GET /tools` report the active `composition` with its
`capabilities`, letting clients detect unavailable domains explicitly. An
invalid `BRAINIAK_MCP_PROFILE` value fails at startup instead of silently
expanding to `full`. Provider compositions are covered by
`registry::profile_tests` and the `full_composition_preserves_every_tool_and_reduced_ones_are_subsets`
contract test.

## Public tools

| Tool                        | Required input                                                       | Purpose                                                                         |
| --------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `get_workspace_orientation` | `workspace_id`                                                       | Summarize workspace files, entry points, symbols, projects, and current context |
| `find_symbol`               | `workspace_id`, `symbol`                                             | Find a symbol definition                                                        |
| `find_symbol_references`    | `workspace_id`, `symbol`                                             | Find definitions, imports, and references                                       |
| `find_file_by_intent`       | `workspace_id`, `intent`                                             | Find files by natural-language purpose                                          |
| `search_workspace`          | `workspace_id`, `query`                                              | BM25 search over indexed files                                                  |
| `get_related_tests`         | `workspace_id`, `target`                                             | Find tests related to a file/module                                             |
| `prepare_context_pack`      | `workspace_id`, `task`                                               | Build a ranked, policy-aware context pack                                       |
| `search_workspace_memory`   | `workspace_id`, `query`                                              | Search workspace episodes and decisions                                         |
| `search_global_knowledge`   | `query`                                                              | Search cross-workspace knowledge                                                |
| `record_memory_event`       | `content`                                                            | Record an observation, decision, error, or fix                                  |
| `consolidate_memory`        | none                                                                 | Consolidate raw events into episodes and facts                                  |
| `outline_module`            | `workspace_id`, `file_path`                                          | Extract a structural source-file outline                                        |
| `replace_ast_node`          | `workspace_id`, `file_path`, `node_kind`, `node_name`, `replacement` | Replace one AST node                                                            |
| `insert_class_method`       | `workspace_id`, `file_path`, `class_name`, `method_code`, `position` | Insert code into a class or impl block                                          |
| `preview_patch`             | `workspace_id`, `patch`                                              | Stage and inspect a unified diff                                                |
| `read_file`                 | `workspace_id`, `file_path`                                          | Read a workspace file with optional offset/limit                                |
| `write_file`                | `workspace_id`, `file_path`, `content`                               | Write a workspace file                                                          |
| `apply_patch`               | `workspace_id`, `file_path`, `patch`                                 | Apply a staged or direct unified diff according to policy                       |
| `run_health_checks`         | `workspace_id`, `task_id`                                            | Run checks, optionally against a `staging_id`                                   |
| `parse_compiler_output`     | `workspace_id`, `output`                                             | Parse cargo, tsc, eslint, and related diagnostics                               |
| `terminal_run`              | `command`                                                            | Run a native-shell command with timeout/background options                      |
| `terminal_output`           | `session_id`                                                         | Read terminal output                                                            |
| `terminal_list`             | none                                                                 | List terminal sessions                                                          |
| `terminal_stop`             | `session_id`                                                         | Stop a terminal session                                                         |
| `list_subagents`            | `workspace_id`                                                       | List configured subagent profiles                                               |

The exact field descriptions and required arrays are emitted by the Rust registry. Use `tools/list` rather than copying a schema from an older release.

## Internal handlers

These are registered but hidden from the public manifest:

`configure_subagent`, `git_status`, `list_backups`, `run_backup`, `run_doctor`, `search_audit_log`, `search_conversations`, `search_event_memory`, and `upsert_memory_event`.

## Safe patch flow

For a normal code patch, use this sequence:

1. Call `preview_patch` with the workspace and unified diff.
2. Use the returned `staging_id` with `run_health_checks`.
3. Call `apply_patch` with `file_path`, `patch`, and the `staging_id`; pass a returned `health_token` when available.

File tools reject absolute paths, `..` traversal, and paths that resolve outside the workspace root. Protected paths and destructive changes can require approval. The runtime policy remains the final authority.

## Response and errors

`tools/call` returns MCP content with a JSON text payload and `isError`. Tool responses are represented internally by Brainiak response types and may include `ok`, `tool`, `data`, and metadata. JSON-RPC errors use standard codes such as `-32601` for an unknown method.
