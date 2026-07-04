# Tool Architecture

## Overview

The Brainiak Memory System has **two tool registries** that serve different purposes:

1. **Gateway Registry** — Tools exposed to LLM callers via the OpenAI-compatible API gateway.
2. **MCP Registry** — Tools exposed to JSON-RPC clients (Claude, VS Code) via the MCP server.

```mermaid
flowchart LR
    subgraph Clients
        LLM["LLM Models"]
        JSONRPC["JSON-RPC Clients<br/>(Claude, VS Code)"]
    end

    subgraph Gateway["Gateway (brainiak-gateway)"]
        GR["Gateway Registry<br/>16 tools"]
        EX["Tool Executor"]
        VL["Validation Layer"]
    end

    subgraph MCP["MCP Server (brainiak-mcp)"]
        MR["MCP Registry<br/>36 tools"]
        HD["Tool Handlers"]
    end

    LLM -->|OpenAI API| GR
    GR --> EX
    EX -->|Bridged tools| MR
    JSONRPC -->|JSON-RPC| MR
    MR --> HD
```

---

## Gateway Registry

### Purpose

The Gateway Registry manages tools available to LLM models through the OpenAI-compatible API. It provides:

- **Tool definitions** with JSON schemas for parameter validation
- **Validation** — path safety, secret policy, destructive action detection
- **Execution** — with timeout, approval flow, and output redaction
- **Profile filtering** — YAML-based profiles restrict tool access per agent role

### Location

| File | Purpose |
|------|---------|
| `crates/brainiak-gateway/src/tools/registry.rs` | `ToolRegistry`, `ToolDefinition`, `ToolProfile` enum |
| `crates/brainiak-gateway/src/tools/production_registry.rs` | Tool definitions — `build_production_registry()` |
| `crates/brainiak-gateway/src/tools/executor.rs` | `ToolExecutor` — validation, approval, execution, redaction |
| `crates/brainiak-gateway/src/tools/profiles.rs` | YAML profile loading and configuration |
| `crates/brainiak-gateway/src/tools/validation.rs` | Input validation rules (path safety, secret policy) |

### Tool Count

**16 tools total** (5 native + 11 bridged from MCP):

#### Native Tools (5)

| Tool | Category | Destructive | Requires Approval |
|------|----------|-------------|-------------------|
| `read_file` | FileSystem | No | No |
| `grep_search` | Search | No | No |
| `list_dir` | FileSystem | No | No |
| `apply_patch` | CodeEdit | Yes | Yes |
| `run_command` | Command | Yes | Yes |

#### Bridged MCP Tools (11)

These tools are implemented in the MCP registry but accessible through the gateway via `exec_bridged_mcp()`.

| Tool | Category | Destructive | Requires Approval |
|------|----------|-------------|-------------------|
| `write_file` | CodeEdit | Yes | Yes |
| `search_workspace` | Search | No | No |
| `find_symbol` | Search | No | No |
| `outline_module` | FileSystem | No | No |
| `run_health_checks` | Command | No | No |
| `preview_patch` | CodeEdit | No | No |
| `git_status` | Command | No | No |
| `git_commit` | CodeEdit | Yes | Yes |
| `git_diff` | FileSystem | No | No |
| `run_tests` | Command | No | No |
| `list_files` | FileSystem | No | No |

### Tool Profiles

Tools are grouped into profiles that restrict which tools an agent role can invoke:

```mermaid
flowchart TB
    subgraph Profiles
        RO["Readonly<br/>7 tools"]
        CO["Coder<br/>9 tools"]
        TS["Troubleshooter<br/>6 tools"]
        WD["Web Debug<br/>3 tools"]
    end

    RO -->|read_file, grep_search, list_dir,<br/>search_workspace, find_symbol,<br/>outline_module, git_status| RO_T
    CO -->|read_file, grep_search, apply_patch,<br/>write_file, preview_patch,<br/>run_health_checks, outline_module,<br/>find_symbol, search_workspace| CO_T
    TS -->|read_file, run_command, git_status,<br/>run_health_checks,<br/>search_workspace, find_symbol| TS_T
    WD -->|read_file, grep_search, list_dir| WD_T
```

| Profile | Description | Allowed Tools |
|---------|-------------|--------------|
| **Readonly** | Read-only operations | `read_file`, `grep_search`, `list_dir`, `search_workspace`, `find_symbol`, `outline_module`, `git_status` |
| **Coder** | Code editing | `read_file`, `grep_search`, `apply_patch`, `write_file`, `preview_patch`, `run_health_checks`, `outline_module`, `find_symbol`, `search_workspace` |
| **Troubleshooter** | Debugging | `read_file`, `run_command`, `git_status`, `run_health_checks`, `search_workspace`, `find_symbol` |
| **WebDebug** | Web debugging | `read_file`, `grep_search`, `list_dir` |

### Execution Pipeline

```mermaid
flowchart LR
    A["Tool Call"] --> B["1. Validate<br/>schema, path safety,<br/>secret policy, destructive"]
    B --> C{"Requires<br/>Approval?"}
    C -->|Yes| D["2. Return<br/>ApprovalRequest"]
    C -->|No| E["3. Execute<br/>with timeout"]
    E --> F["4. Redact<br/>secrets from output"]
    F --> G["5. Return<br/>ToolResult"]
```

1. **Validate** — Schema compliance, path safety (prevents directory traversal), secret policy checks, destructive action detection
2. **Check approval** — If the tool or its arguments require user approval, return an `ApprovalRequest`
3. **Execute** — Run the tool with a configurable timeout (default 30s)
4. **Redact** — Scan output for secrets, tokens, and sensitive patterns; replace with placeholders
5. **Return** — Return the redacted `ToolResult` with success/error status and execution time

---

## MCP Registry

### Purpose

The MCP Registry manages tools available to JSON-RPC clients (Claude Desktop, VS Code, custom MCP clients). It provides:

- **Tool handler registration** with async (`register`) and sync (`register_sync`) support
- **Visibility separation** — public vs internal tools
- **Manifest generation** — tool discovery via `tools/list` endpoint
- **Project-scoped dispatch** — resolves `project_id` and `db_path` per call

### Location

| File | Purpose |
|------|---------|
| `crates/brainiak-mcp/src/registry.rs` | `ToolRegistry`, `ToolHandler`, `ToolMeta` |
| `crates/brainiak-mcp/src/lib.rs` | `build_registry()` — tool registration, `handle_tool()` — dispatch |
| `crates/brainiak-mcp/src/tools/` | Tool implementation modules |

### Tool Count

**32 tools total** (23 public + 9 internal):

#### Public Tools (23)

| Tool | Handler Type | Module |
|------|-------------|--------|
| `get_workspace_orientation` | Sync | lib.rs |
| `find_symbol` | Sync | tools/search |
| `find_symbol_references` | Sync | tools/search |
| `find_file_by_intent` | Sync | tools/search |
| `search_workspace` | Async | tools/search |
| `get_related_tests` | Sync | tools/search |
| `prepare_context_pack` | Async | tools/context |
| `search_workspace_memory` | Async | tools/memory |
| `search_global_knowledge` | Sync | tools/memory |
| `record_memory_event` | Sync | tools/memory |
| `consolidate_memory` | Sync | tools/memory |
| `outline_module` | Sync | tools/skeletonize |
| `replace_ast_node` | Sync | tools/files |
| `insert_class_method` | Sync | tools/files |
| `preview_patch` | Sync | tools/files |
| `read_file` | Sync | tools/files |
| `write_file` | Sync | tools/files |
| `apply_patch` | Sync | tools/files |
| `run_health_checks` | Sync | tools/files |
| `list_allowed_tasks` | Sync | tools/tasks |
| `run_task` | Sync | tools/tasks |
| `parse_compiler_output` | Sync | tools/tasks |
| `list_subagents` | Sync | tools/audit |

#### Internal Tools (9)

Internal tools are **hidden from the manifest** (not advertised via `tools/list`) but remain callable directly via JSON-RPC. They are used by internal systems and background processes.

| Tool | Module |
|------|--------|
| `search_event_memory` | tools/memory |
| `upsert_memory_event` | tools/memory |
| `run_doctor` | tools/audit |
| `search_audit_log` | tools/audit |
| `configure_subagent` | tools/audit |
| `run_backup` | tools/backup |
| `list_backups` | tools/backup |
| `git_status` | tools/git |
| `search_conversations` | tools/conversations |

### Handler Types

- **`register()`** — Registers an async handler that returns a `Future`. Used for I/O-bound operations (network calls, database queries with async drivers).
- **`register_sync()`** — Registers a synchronous handler wrapped in `tokio::task::spawn_blocking()`. Used for CPU-bound or blocking I/O operations (file reads, synchronous database access). Prevents starvation of the async runtime.

### Visibility

- **`meta()`** — Registers a tool as **public**. The tool appears in the `tools/list` manifest and is discoverable by clients.
- **`meta_internal()`** — Registers a tool as **internal**. The tool is hidden from the manifest but still callable via `tools/call`. Used for administrative, backup, and audit functions.

---

## Interaction Model

```mermaid
flowchart TB
    subgraph External["External Callers"]
        LLM["LLM Models"]
        CLI["Claude Desktop"]
        VSC["VS Code"]
    end

    subgraph GatewayS["Gateway Layer"]
        API["OpenAI-Compatible API"]
        PROF["Profile Filter"]
        REG_G["Gateway Registry"]
        EXEC["Tool Executor"]
    end

    subgraph Bridge["Gateway → MCP Bridge"]
        BRIDGE["exec_bridged_mcp()"]
    end

    subgraph MCPS["MCP Layer"]
        REG_M["MCP Registry"]
        DISPATCH["handle_tool()"]
        HANDLERS["Tool Handlers"]
    end

    LLM --> API
    API --> PROF
    PROF --> REG_G
    REG_G --> EXEC
    EXEC -->|Native tools| BRIDGE
    EXEC -->|Direct| HANDLERS
    BRIDGE --> REG_M
    CLI -->|JSON-RPC| DISPATCH
    VSC -->|JSON-RPC| DISPATCH
    DISPATCH --> REG_M
    REG_M --> HANDLERS
```

### Gateway → MCP Bridge

The Gateway can bridge to MCP tools via `exec_bridged_mcp()`. This allows the LLM to access MCP tools through the gateway API. The bridge function:

1. Receives the tool call and workspace path
2. Reconstructs the request for the MCP handler
3. Delegates execution to the corresponding MCP tool handler
4. Returns the result to the Gateway executor

**Bridged tools:** `write_file`, `search_workspace`, `find_symbol`, `outline_module`, `run_health_checks`, `preview_patch`, `git_status`

### MCP Direct

JSON-RPC clients call MCP tools directly via `handle_tool()`. The MCP registry:

1. Resolves `workspace_id` from the request
2. Resolves `project_id` from the workspace (auto-detected from CWD or user-provided)
3. Opens the correct database path
4. Dispatches to the registered handler

---

## Adding a New Tool

### To the Gateway Registry

1. Add tool definition to `production_registry.rs` (`build_production_registry()`)
2. Add dispatch case in `executor.rs` (`run_tool()`)
3. Add implementation function or bridge call (`exec_*()`)
4. Add to the appropriate profile in `registry.rs` (`allowed_tools()`)
5. Add tests

### To the MCP Registry

1. Implement the handler function in `tools/<category>.rs`
2. Register in `lib.rs` (`build_registry()`) using `register()` (async) or `register_sync()` (sync)
3. Add metadata with `meta()` (public) or `meta_internal()` (internal)
4. Add tests

### To Both (Bridged)

1. Implement the tool function in MCP handler code
2. Register in MCP with `meta()` (public visibility)
3. Add tool definition to Gateway `production_registry.rs`
4. Add dispatch case in Gateway `executor.rs` → `exec_bridged_mcp()` match arm
5. Add to appropriate Gateway profiles in `registry.rs`
