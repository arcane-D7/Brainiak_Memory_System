# Brainiak MCP Tool Output Schemas

*Last updated: 2026-06-13*

This document defines the 31+ public MCP tools exposed by the Brainiak Memory System, including input parameters and output schemas.

## Error Response Format

Every tool may return an error. The error response structure is:

```json
{
  "error": "error_code",
  "message": "Human readable description of what went wrong.",
  "hint": "Actionable suggestion to resolve the error."
}
```

Example:
```json
{
  "error": "workspace_not_found",
  "message": "No workspace configuration found in /path/to/project",
  "hint": "Run 'brainiak workspace init' to create a new workspace."
}
```

> **Note:** `hint` may be omitted for generic or security-sensitive errors.

---

## 1. prepare_context_pack

Retrieve relevant code context as a packed snippet for LLM consumption.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | string | Yes | Natural language description of what context is needed |
| `file_path` | string | No | Optional file to focus the search around |
| `max_tokens` | integer | No | Maximum tokens to return (default: 4000) |

**Output Schema**
```json
{
  "pack_id": "uuid-string",
  "files": [
    {
      "path": "relative/path/to/file.ts",
      "content": "<file content or excerpt>",
      "relevance_score": 0.92
    }
  ],
  "summary": "One sentence describing what is included.",
  "token_count": 1234
}
```

---

## 2. get_workspace_orientation

Return workspace metadata, routing rules, and current session context.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `workspace_name` | string | No | Specific workspace to query (default: current) |

**Output Schema**
```json
{
  "workspace": "brainiak",
  "root_path": "/absolute/path/to/workspace",
  "subagents": ["context-librarian", "safe-coder", "..."],
  "active_session": "session-id",
  "last_backup": "2026-06-11T22:00:00Z",
  "policies": {
    "require_preview_patch": true,
    "max_patch_size_kb": 500
  }
}
```

---

## 3. find_symbol

Locate a symbol (function, class, variable, type) by name across the workspace.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `symbol_name` | string | Yes | Name of the symbol to find |
| `language` | string | No | Filter by programming language |
| `exact` | boolean | No | Exact match only (default: false) |

**Output Schema**
```json
{
  "results": [
    {
      "file": "src/utils.ts",
      "line": 42,
      "column": 10,
      "symbol": "calculateTotal",
      "type": "function",
      "snippet": "function calculateTotal(...) { ... }"
    }
  ],
  "total": 1
}
```

---

## 4. find_file_by_intent

Find files matching a natural language intent rather than literal name.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `intent` | string | Yes | Natural language description of the file purpose |
| `max_results` | integer | No | Limit results (default: 5) |

**Output Schema**
```json
{
  "results": [
    {
      "path": "src/auth/login.ts",
      "description": "Handles user login flow",
      "confidence": 0.88
    }
  ]
}
```

---

## 5. search_workspace

Full-text search across workspace files using the indexed search engine.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | string | Yes | Search query |
| `file_pattern` | string | No | Glob pattern to restrict files (e.g. `**/*.ts`) |
| `max_results` | integer | No | Maximum results (default: 20) |

**Output Schema**
```json
{
  "results": [
    {
      "file": "src/main.ts",
      "line": 15,
      "column": 5,
      "text": "const API_KEY = process.env.API_KEY;",
      "score": 1.05
    }
  ],
  "total": 42,
  "duration_ms": 12
}
```

---

## 6. get_related_tests

Find tests related to a given file or symbol for test-driven workflows.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `target_path` | string | Yes | File or symbol for which to find tests |
| `test_framework` | string | No | Preferred framework (e.g. `pytest`, `jest`) |

**Output Schema**
```json
{
  "tests": [
    {
      "file": "tests/utils.spec.ts",
      "line": 30,
      "name": "should calculate total correctly",
      "relation": "direct"
    }
  ],
  "coverage_estimate": "high"
}
```

---

## 7. record_memory_event

Persist a decision, learning, or event into workspace or user memory.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `event_type` | string | Yes | `decision`, `learning`, `incident`, `note` |
| `content` | string | Yes | Markdown text to store |
| `scope` | string | No | `repo` (default), `user`, or `session` |
| `tags` | string[] | No | Optional tags for filtering |

**Output Schema**
```json
{
  "event_id": "uuid-string",
  "stored_at": "2026-06-12T10:00:00Z",
  "scope": "repo",
  "char_count": 512
}
```

---

## 8. search_workspace_memory

Semantic or keyword search across recorded memory events.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | string | Yes | Search query |
| `scope` | string | No | `repo`, `user`, `session`, or `all` |
| `max_results` | integer | No | Default: 10 |

**Output Schema**
```json
{
  "results": [
    {
      "event_id": "uuid-string",
      "event_type": "decision",
      "content": "...",
      "stored_at": "2026-06-10T14:30:00Z",
      "similarity": 0.91
    }
  ],
  "total": 3
}
```

---

## 9. search_global_knowledge

Query the Brainiak global knowledge base for cross-workspace patterns and best practices.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | string | Yes | Search query |
| `category` | string | No | Filter by category (e.g. `security`, `performance`) |
| `max_results` | integer | No | Default: 5 |

**Output Schema**
```json
{
  "results": [
    {
      "title": "Secure credential handling",
      "source": "brainiak://knowledge/security/credentials",
      "excerpt": "Never commit secrets...",
      "relevance": 0.95
    }
  ],
  "total": 1
}
```

---

## 10. preview_patch

Validate a code patch before applying it to ensure safety and correctness.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `patch` | string | Yes | Unified diff or structured patch text |
| `file_path` | string | Yes | Target file path |
| `rules` | string[] | No | Extra validation rules to enforce |

**Output Schema**
```json
{
  "valid": true,
  "warnings": [
    "Patch deletes 3 lines without test coverage."
  ],
  "diff_stats": {
    "additions": 12,
    "deletions": 3,
    "files_changed": 1
  }
}
```

---

## 11. read_file

Read contents of a file within the workspace.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `file_path` | string | Yes | Absolute or relative path to the file |
| `offset` | integer | No | Byte offset to start reading |
| `limit` | integer | No | Maximum bytes to read |

**Output Schema**
```json
{
  "content": "file contents as string",
  "size": 1024,
  "encoding": "utf-8",
  "truncated": false
}
```

---

## 12. write_file

Write contents to a file, creating parent directories if needed.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `file_path` | string | Yes | Target file path |
| `content` | string | Yes | Content to write |
| `overwrite` | boolean | No | Allow overwriting existing file (default: false) |

**Output Schema**
```json
{
  "written": true,
  "bytes": 2048,
  "path": "/absolute/path/to/file"
}
```

---

## 13. apply_patch

Apply a previously previewed patch to the workspace.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `patch_id` | string | Yes | ID returned by `preview_patch` |
| `confirm` | boolean | Yes | Must be `true` to proceed |

**Output Schema**
```json
{
  "applied": true,
  "files": ["src/main.ts"],
  "backup_path": ".brainiak/patches/backup-<id>.patch"
}
```

---

## 14. run_health_checks

Run diagnostic checks on the workspace, MCP server, and subagent configs.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `scope` | string | No | `workspace`, `mcp`, `subagents`, or `all` (default) |
| `fix` | boolean | No | Attempt automatic repairs (default: false) |

**Output Schema**
```json
{
  "checks": [
    {
      "name": "mcp_server_reachable",
      "status": "pass",
      "message": "MCP server responded in 12ms"
    },
    {
      "name": "subagent_config_syntax",
      "status": "warn",
      "message": "Missing `alwaysApply` in .cursor/rules/general.mdc"
    }
  ],
  "summary": {
    "pass": 7,
    "warn": 1,
    "fail": 0
  }
}
```

---

## 15. run_task

Execute a named Brainiak task or script in the workspace.

**Input**
| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `task_name` | string | Yes | Name of the task to run |
| `args` | string[] | No | Positional arguments for the task |
| `env` | object | No | Extra environment variables |

**Output Schema**
```json
{
  "task_id": "uuid-string",
  "status": "completed",
  "exit_code": 0,
  "stdout": "...",
  "stderr": "...",
  "duration_ms": 450
}
```

---

## Summary Table

| # | Tool | Category | Key Input | Key Output |
|---|------|----------|-----------|------------|
| 1 | `prepare_context_pack` | Context | `query` | `files[]` + `summary` |
| 2 | `get_workspace_orientation` | Meta | `workspace_name` | Workspace metadata |
| 3 | `find_symbol` | Search | `symbol_name` | `results[]` with locations |
| 4 | `find_file_by_intent` | Search | `intent` | File paths + confidence |
| 5 | `search_workspace` | Search | `query` | Full-text results |
| 6 | `get_related_tests` | Testing | `target_path` | `tests[]` + coverage |
| 7 | `record_memory_event` | Memory | `content` + `event_type` | `event_id` |
| 8 | `search_workspace_memory` | Memory | `query` | Memory events + similarity |
| 9 | `search_global_knowledge` | Knowledge | `query` | Knowledge excerpts |
| 10 | `preview_patch` | Safety | `patch` | Validity + warnings |
| 11 | `read_file` | Filesystem | `file_path` | `content` + metadata |
| 12 | `write_file` | Filesystem | `file_path` + `content` | Write confirmation |
| 13 | `apply_patch` | Filesystem | `patch_id` + `confirm` | Applied files list |
| 14 | `run_health_checks` | Diagnostics | `scope` | Check results + summary |
| 15 | `run_task` | Execution | `task_name` | Task output + exit code |
| 16 | `configure_subagent` | Config | `ide` + `profile` | Installed paths |
| 17 | `consolidate_memory` | Memory | `source` | Merged count |
| 18 | `run_health_checks` | Diagnostics | `scope` | Check results + summary |
