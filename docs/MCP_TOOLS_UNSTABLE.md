# MCP Tools — Internal / Unstable

> ⚠️ **These tools are exposed in `tools/list` but marked `(internal)`.**
> They may change without deprecation notices. Use at your own risk.

Brainiak exposes an MCP (Model Context Protocol) server via JSON-RPC 2.0 over stdio.
Start it with `brainiak mcp start`.

## Internal Tools

### `search_conversations`
Search conversation messages for a workspace. Content is truncated to 500 characters per message.

**Input schema:**
```json
{
  "workspace_id": "string",
  "query": "string",
  "limit": "integer (optional)"
}
```

---

### `search_event_memory`
Search the structured `event_memory` table (Phase 6) with optional event type and project filters.

**Input schema:**
```json
{
  "workspace_id": "string",
  "query": "string (optional)",
  "event_type": "string (optional)",
  "project_id": "string (optional)",
  "limit": "integer (optional)"
}
```

---

### `configure_subagent`
Save or update a subagent profile for the workspace. Optionally generates and installs IDE config files.

**Input schema:**
```json
{
  "workspace_id": "string",
  "profile_id": "string",
  "provider_kind": "string (optional, default: copilot)",
  "profile": "string (JSON string)",
  "install": "boolean (optional, default: false)"
}
```

**Notes:**
- `profile_json` is validated as valid JSON before saving.
- `install=true` generates IDE config files (`.github/copilot-instructions.md`, `.cursor/rules/*.mdc`, etc.) and places them in the workspace root.

---

### `run_doctor`
Run health checks on the Brainiak MCP server and its dependencies.

**Checks performed:**
- SQLite database path and connectivity
- Workspace count
- Model provider registration
- Memory search probe
- Backup key existence
- Git availability

**Input schema:**
```json
{
  "workspace_id": "string (optional)"
}
```

---

### `search_audit_log`
Search the workspace audit log with optional text filter. Searches both SQLite audit table and flat-file audit log.

**Input schema:**
```json
{
  "workspace_id": "string",
  "query": "string (optional)",
  "limit": "integer (optional)"
}
```

---

### `run_backup`
Create an encrypted workspace backup. Generates a backup key if one doesn't exist.

**Input schema:**
```json
{
  "workspace_id": "string"
}
```

---

### `list_backups`
List available workspace backups. Returns empty manifest if no backups exist.

**Input schema:**
```json
{
  "workspace_id": "string"
}
```

---

### `git_status`
Get the current git state (branch, ahead/behind, changed files, merge status) and record it to event memory.

**Input schema:**
```json
{
  "workspace_id": "string (optional)",
  "repo_path": "string (optional)"
}
```

---

### `upsert_memory_event`
Upsert a memory event using semantic similarity deduplication. If a similar event already exists (by semantic similarity), it updates the existing event instead of creating a duplicate.

**Input schema:**
```json
{
  "workspace_id": "string",
  "content": "string",
  "event_type": "string (optional, default: agent.event)",
  "sensitivity": "string (optional, default: internal)"
}
```

---

## Notes

- These tools are callable via `tools/call` but may not be documented in all client integrations.
- Error codes follow the same MCP JSON-RPC 2.0 conventions as public tools.
