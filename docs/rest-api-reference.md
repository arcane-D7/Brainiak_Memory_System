# REST API Reference

> **Brainiak Memory System** — Complete REST API reference for all endpoints served by `brainiak-api`.

**Base URL:** `http://localhost:7747`

**Auth:** All endpoints except `/api/v1/health`, `/api/v1/local-key`, `/api/v1/auth-status`, `/api/v1/version`, and non-API paths require a Bearer token:

```
Authorization: Bearer <api_key>
```

Retrieve the API key via `GET /api/v1/local-key` (only accessible from localhost) or read `auth.db`.

**Rate Limiting:** 100 requests/minute per IP. The `/api/v1/health` and `/api/v1/local-key` endpoints are exempt.

---

## Table of Contents

- [1. Authentication & Public](#1-authentication--public)
- [2. Workspaces](#2-workspaces)
- [3. Workspace API Keys](#3-workspace-api-keys)
- [4. Per-Record Deletion](#4-per-record-deletion)
- [5. Model Providers](#5-model-providers)
- [6. Subagents](#6-subagents)
- [7. Context & Orientation](#7-context--orientation)
- [8. Graph](#8-graph)
- [9. Backup](#9-backup)
- [10. Audit](#10-audit)
- [11. Memory](#11-memory)
- [12. Embedding Configuration](#12-embedding-configuration)
- [13. Event Memory](#13-event-memory)
- [14. Ops (Operations)](#14-ops-operations)
- [15. Knowledge](#15-knowledge)
- [16. TechStack](#16-techstack)
- [17. Projects](#17-projects)
- [18. Conversations](#18-conversations)
- [19. Skills](#19-skills)
- [20. Approvals](#20-approvals)
- [21. Policies](#21-policies)
- [22. Telemetry](#22-telemetry)
- [23. Settings](#23-settings)

---

## 1. Authentication & Public

### GET /api/v1/health

Health check. No auth required.

**Auth:** Not required

**Response (200 OK):**
```json
{
  "status": "ok",
  "version": "0.15.0"
}
```

---

### GET /api/v1/auth-status

Returns current auth mode and security warnings. No auth required.

**Auth:** Not required

**Response (200 OK):**
```json
{
  "mode": "local",
  "auth_enabled": true,
  "warnings": []
}
```

**Errors:**
- `429 Too Many Requests` — Rate limit exceeded

---

### GET /api/v1/version

Returns release, build number, and build timestamp. No auth required.

**Auth:** Not required

**Response (200 OK):**
```json
{
  "release": "0.15.0",
  "build": 1234,
  "build_string": "0.15.0+dev.1234",
  "built_at": "2026-07-03T12:00:00Z"
}
```

---

### GET /api/v1/local-key

Retrieves the auto-generated API key. Only accessible from localhost; no auth required since the server binds to `127.0.0.1`.

**Auth:** Not required

**Response (200 OK):**
```json
{
  "key": "aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789abCDefGHIJklMNOPqrSTU"
}
```

---

## 2. Workspaces

### GET /api/v1/workspaces

List all workspaces.

**Auth:** Bearer token required

**Response (200 OK):**
```json
[
  {
    "id": "ws-abc123",
    "name": "my-project",
    "roots": ["C:\\Users\\me\\projects\\my-project"],
    "storage_mode": "local_only",
    "runtime_mode": "hybrid",
    "created_at": "2026-07-03T12:00:00Z"
  }
]
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/workspaces

Create a new workspace.

**Auth:** Bearer token required

**Request:**
```json
{
  "id": "ws-abc123",
  "name": "my-project",
  "roots": ["C:\\Users\\me\\projects\\my-project"],
  "storage_mode": "local_only",
  "runtime_mode": "hybrid",
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Response (200 OK):**
```json
{
  "id": "ws-abc123",
  "name": "my-project",
  "roots": ["C:\\Users\\me\\projects\\my-project"],
  "storage_mode": "local_only",
  "runtime_mode": "hybrid",
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `409 Conflict` — Workspace already exists
- `500 Internal Server Error` — Storage error

---

### GET /api/v1/workspaces/{id}

Get a single workspace by ID.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "id": "ws-abc123",
  "name": "my-project",
  "roots": ["C:\\Users\\me\\projects\\my-project"],
  "storage_mode": "local_only",
  "runtime_mode": "hybrid",
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

### DELETE /api/v1/workspaces/{id}

Delete a workspace.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "deleted": "ws-abc123"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

## 3. Workspace API Keys

### POST /api/v1/workspaces/{id}/api-key

Generate a new workspace-specific API key. The raw key is returned once and cannot be retrieved again.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "api_key": "bws_a1b2c3d4e5f6a7b8c9d0e1f2",
  "note": "store this key — it cannot be retrieved again"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

### DELETE /api/v1/workspaces/{id}/api-key

Revoke a workspace-specific API key.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "revoked": true,
  "workspace_id": "ws-abc123"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

## 4. Per-Record Deletion

### DELETE /api/v1/workspaces/{id}/memory/episodes/{episode_id}

Delete a specific memory episode.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "deleted": true
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Episode not found
- `500 Internal Server Error` — Storage error

---

### DELETE /api/v1/workspaces/{id}/memory/facts/{fact_id}

Delete a specific fact.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "deleted": true
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Fact not found
- `500 Internal Server Error` — Storage error

---

### DELETE /api/v1/workspaces/{id}/conversations/{conv_id}

Delete a specific conversation.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "deleted": true
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Conversation not found
- `500 Internal Server Error` — Storage error

---

## 5. Model Providers

### GET /api/v1/providers

List all configured model providers.

**Auth:** Bearer token required

**Response (200 OK):**
```json
[
  {
    "id": "openai",
    "kind": "open_ai_compatible",
    "base_url": "https://api.openai.com/v1",
    "chat_path": "/chat/completions",
    "embed_path": "/embeddings",
    "models_path": "/models",
    "api_key_secret_ref": "env:OPENAI_API_KEY",
    "default_model": "gpt-4o",
    "supports_tool_calls": true,
    "supports_streaming": true,
    "supports_json_mode": true,
    "extra_headers": [],
    "certificate_pins": [],
    "verify_tls": true,
    "created_at": "2026-07-03T12:00:00Z"
  }
]
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/providers

Add a new model provider.

**Auth:** Bearer token required

**Request:**
```json
{
  "id": "ollama-local",
  "kind": "ollama_http",
  "base_url": "http://localhost:11434",
  "chat_path": "/api/chat",
  "embed_path": "/api/embed",
  "models_path": "/api/tags",
  "api_key_secret_ref": null,
  "default_model": "llama3.2",
  "supports_tool_calls": true,
  "supports_streaming": true,
  "supports_json_mode": false,
  "extra_headers": [],
  "certificate_pins": [],
  "verify_tls": true,
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Response (200 OK):**
```json
{
  "id": "ollama-local",
  "kind": "ollama_http",
  "base_url": "http://localhost:11434",
  "chat_path": "/api/chat",
  "embed_path": "/api/embed",
  "models_path": "/api/tags",
  "api_key_secret_ref": null,
  "default_model": "llama3.2",
  "supports_tool_calls": true,
  "supports_streaming": true,
  "supports_json_mode": false,
  "extra_headers": [],
  "certificate_pins": [],
  "verify_tls": true,
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `400 Bad Request` — Invalid provider configuration
- `401 Unauthorized` — Missing or invalid API key
- `409 Conflict` — Provider already exists
- `500 Internal Server Error` — Storage error

---

### GET /api/v1/providers/{id}

Get a specific provider configuration.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "id": "openai",
  "kind": "open_ai_compatible",
  "base_url": "https://api.openai.com/v1",
  "chat_path": "/chat/completions",
  "embed_path": "/embeddings",
  "models_path": "/models",
  "api_key_secret_ref": "env:OPENAI_API_KEY",
  "default_model": "gpt-4o",
  "supports_tool_calls": true,
  "supports_streaming": true,
  "supports_json_mode": true,
  "extra_headers": [],
  "certificate_pins": [],
  "verify_tls": true,
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Provider not found
- `500 Internal Server Error` — Storage error

---

### DELETE /api/v1/providers/{id}

Delete a provider configuration.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "deleted": "openai"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Provider not found
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/providers/{id}/test

Test a provider's connectivity by performing a health check against its API.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "ok": true,
  "message": "API is reachable"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Provider not found
- `500 Internal Server Error` — Provider unreachable or connection error

---

### GET /api/v1/providers/{id}/models

List models available from a provider.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "models": ["gpt-4o", "gpt-4o-mini", "gpt-4-turbo"]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Provider not found
- `500 Internal Server Error` — Provider unreachable

---

## 6. Subagents

### GET /api/v1/subagents

List all configured subagent profiles.

**Auth:** Bearer token required

**Response (200 OK):**
```json
[
  {
    "id": "sa-abc123",
    "name": "Code Reviewer",
    "provider": "openai",
    "workspace": "ws-abc123",
    "model": "gpt-4o",
    "instructions": "You are a code review assistant...",
    "created_at": "2026-07-03T12:00:00Z"
  }
]
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/subagents

Create a new subagent profile. Optionally install it to the workspace's `.claude` directory.

**Auth:** Bearer token required

**Request:**
```json
{
  "profile": "code-reviewer",
  "provider": "openai",
  "workspace": "ws-abc123",
  "install": true
}
```

**Response (200 OK):**
```json
{
  "id": "sa-abc123",
  "name": "Code Reviewer",
  "provider": "openai",
  "workspace": "ws-abc123",
  "instructions": "You are a code review assistant...",
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Profile generation failed

---

### GET /api/v1/subagents/ide-files

List all agent customization files from safe IDE directories (VS Code, VS Code Insiders, Cursor).

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "files": [
    {
      "path": "C:\\Users\\me\\.agents\\skills\\reviewer\\SKILL.md",
      "name": "SKILL.md",
      "dir": "C:\\Users\\me\\.agents\\skills\\reviewer",
      "size": 4096,
      "ide": "vscode"
    }
  ],
  "count": 12
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Filesystem error

---

### GET /api/v1/subagents/ide-file?path={path}

Read the contents of an agent customization file from a safe IDE directory.

**Auth:** Bearer token required

**Query Parameters:**
- `path` (required) — Absolute path to the file

**Response (200 OK):**
```json
{
  "path": "C:\\Users\\me\\.agents\\skills\\reviewer\\SKILL.md",
  "content": "# Review Skill\n\nAnalyze pull requests..."
}
```

**Errors:**
- `400 Bad Request` — Path not in allowed directories
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — File not found

---

### PUT /api/v1/subagents/ide-file

Write or overwrite an agent customization file in a safe IDE directory.

**Auth:** Bearer token required

**Request:**
```json
{
  "path": "C:\\Users\\me\\.agents\\skills\\reviewer\\SKILL.md",
  "content": "# Review Skill\n\nAnalyze pull requests..."
}
```

**Response (200 OK):**
```json
{
  "ok": true,
  "path": "C:\\Users\\me\\.agents\\skills\\reviewer\\SKILL.md",
  "bytes": 52
}
```

**Errors:**
- `400 Bad Request` — Path not in allowed directories
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Filesystem error

---

## 7. Context & Orientation

### POST /api/v1/context/prepare

Prepare a context pack for a given task in a workspace. Aggregates memory, index, and tool data.

**Auth:** Bearer token required

**Request:**
```json
{
  "workspace_id": "ws-abc123",
  "task": "Explain the authentication flow"
}
```

**Response (200 OK):**
```json
{
  "context": "...",
  "sources": ["memory.json", "index.json"]
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Context generation failed

---

### GET /api/v1/context/orientation/{id}

Get workspace orientation data (summary of workspace structure and memory).

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "projects": 3,
  "files": 1450,
  "symbols": 8400
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Orientation generation failed

---

## 8. Graph

### GET /api/v1/graph/{id}

Get the knowledge graph for a workspace (nodes and edges).

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "nodes": [
    {
      "id": "node-1",
      "label": "main.rs",
      "kind": "file",
      "path": "src/main.rs",
      "edge_count": 5
    }
  ],
  "edges": [
    {
      "from": "node-1",
      "to": "node-2",
      "kind": "contains",
      "weight": 1.0
    }
  ]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

## 9. Backup

### POST /api/v1/backup/run

Create an encrypted backup of a workspace's memory.

**Auth:** Bearer token required

**Request:**
```json
{
  "workspace_id": "ws-abc123"
}
```

**Response (200 OK):**
```json
{
  "backup_id": "bck-a1b2c3d4",
  "workspace": "ws-abc123"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Backup failed

---

### GET /api/v1/backup/{id}/list

List all backups for a workspace.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "backups": [
    {
      "id": "bck-a1b2c3d4",
      "workspace_id": "ws-abc123",
      "created_at": "2026-07-03T12:00:00Z",
      "algorithm": "aes-256-gcm"
    }
  ],
  "count": 3,
  "workspace_id": "ws-abc123"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/backup/{id}/restore

Restore workspace memory from a backup. If `backup_id` is omitted, restores from the latest backup.

**Auth:** Bearer token required

**Request:**
```json
{
  "backup_id": "bck-a1b2c3d4"
}
```

**Response (200 OK):**
```json
{
  "restored": true,
  "workspace_id": "ws-abc123",
  "backup_id": "bck-a1b2c3d4",
  "bytes": 102400
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Backup file not found
- `500 Internal Server Error` — Restore failed (corrupt or key mismatch)

---

## 10. Audit

### GET /api/v1/audit

Search audit events with optional filters.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace_id` (optional) — Filter by workspace
- `event_type` (optional) — Filter by event type (e.g. `tool_call`, `file_read`)
- `date_from` (optional) — ISO 8601 start date
- `date_to` (optional) — ISO 8601 end date

**Response (200 OK):**
```json
{
  "events": [
    {
      "id": "evt-1",
      "workspace_id": "ws-abc123",
      "event_type": "tool_call",
      "event_data": {"tool": "read_file", "path": "src/main.rs"},
      "event_metadata": "{}",
      "sensitivity": "internal",
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### GET /api/v1/audit/export

Export audit events as CSV.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace_id` (optional) — Filter by workspace
- `event_type` (optional) — Filter by event type
- `date_from` (optional) — ISO 8601 start date
- `date_to` (optional) — ISO 8601 end date
- `format` (required) — Must be `csv`

**Response (200 OK):**
```
id,workspace_id,event_type,event_data,created_at
evt-1,ws-abc123,tool_call,"{""tool"":""read_file""}",2026-07-03T12:00:00Z
```

**Content-Type:** `text/csv; charset=utf-8`

**Content-Disposition:** `attachment; filename="audit-2026-07-01-2026-07-03.csv"`

**Errors:**
- `400 Bad Request` — Unsupported format
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

## 11. Memory

### GET /api/v1/memory/{workspace_id}/episodes

Search workspace memory episodes.

**Auth:** Bearer token required

**Query Parameters:**
- `q` (optional) — Search query
- `limit` (optional, default: `50`) — Max results

**Response (200 OK):**
```json
{
  "episodes": [
    {
      "id": "ep-1",
      "workspace_id": "ws-abc123",
      "title": "Authentication investigation",
      "summary": "Explored auth middleware flow...",
      "themes": ["auth", "security"],
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Database error

---

### POST /api/v1/memory/{workspace_id}/record

Record a new memory event.

**Auth:** Bearer token required

**Request:**
```json
{
  "content": "Discovered the authentication module uses JWT tokens",
  "event_type": "agent.event",
  "sensitivity": "internal"
}
```

**Response (200 OK):**
```json
{
  "event_id": "evt-uuid-1234",
  "workspace_id": "ws-abc123"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Database error

---

### POST /api/v1/memory/{workspace_id}/embed

Compute and store embeddings for all episodes in a workspace that don't yet have one.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "embedded": 42,
  "workspace_id": "ws-abc123"
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace or embedding provider not configured
- `500 Internal Server Error` — Embedding failed

---

## 12. Embedding Configuration

### POST /api/v1/embedding/configure

Set the embedding provider and model used by the embed endpoint.

**Auth:** Bearer token required

**Request:**
```json
{
  "provider_id": "ollama-local",
  "model": "nomic-embed-text"
}
```

**Response (200 OK):**
```json
{
  "ok": true,
  "provider_id": "ollama-local",
  "model": "nomic-embed-text"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

## 13. Event Memory

### GET /api/v1/event-memory/{workspace_id}

List event memory entries with filtering.

**Auth:** Bearer token required

**Query Parameters:**
- `event_type` (optional) — Filter by event type
- `project_id` (optional) — Filter by project
- `query` (optional) — Text search
- `limit` (optional, default: `200`) — Max results

**Response (200 OK):**
```json
{
  "events": [
    {
      "id": "evt-1",
      "workspace_id": "ws-abc123",
      "event_type": "agent.event",
      "event_data": {"content": "Explored auth module..."},
      "sensitivity": "internal",
      "project_id": "proj-1",
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

## 14. Ops (Operations)

### POST /api/v1/ops/index/{id}

Rebuild the file index for a workspace (scan files, extract symbols).

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "ok": true,
  "workspace_id": "ws-abc123",
  "files": 1450,
  "symbols": 8400
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Index build failed

---

### POST /api/v1/ops/graph/{id}

Rebuild the knowledge graph for a workspace from index + memory data.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "ok": true,
  "workspace_id": "ws-abc123",
  "nodes": 523,
  "edges": 1892
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Graph build failed

---

### GET /api/v1/ops/doctor

Run system health diagnostics across all workspaces, providers, and storage.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "status": "healthy",
  "checks": [
    {"check": "api_key", "ok": true, "detail": "API key present"},
    {"check": "workspace.ws-abc123.index", "ok": true, "detail": "index.json present"},
    {"check": "backup_dir", "ok": true, "detail": "backup dir exists"},
    {"check": "model_providers", "ok": true, "detail": "2 provider(s) registered"}
  ],
  "workspace_count": 3
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Diagnostics error

---

### GET /api/v1/ops/knowledge/audit

Audit the knowledge (facts) database — totals, missing themes, duplicates, categories.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "total_facts": 2450,
  "facts_without_themes": 12,
  "facts_without_workspace": 0,
  "duplicate_facts": 3,
  "categories": [
    {"category": "documentation", "count": 1200},
    {"category": "architecture", "count": 450}
  ]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/ops/knowledge/populate/{id}

Analyze all projects in a workspace and populate global knowledge facts from READMEs, changelogs, architecture docs, and dependency enrichment.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "ok": true,
  "workspace_id": "ws-abc123",
  "projects_analyzed": 3,
  "languages_detected": ["Rust", "TypeScript", "Python"],
  "unique_deps_enriched": 25,
  "facts_inserted": 340
}
```

**Errors:**
- `400 Bad Request` — No projects found (run discovery first)
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Analysis failed

---

## 15. Knowledge

### GET /api/v1/knowledge

List/search knowledge facts with pagination and filters.

**Auth:** Bearer token required

**Query Parameters:**
- `query` (optional) — Text search across fact content
- `theme` (optional) — Filter by theme
- `workspace_id` (optional, default: `global`) — Filter by workspace
- `project_id` (optional) — Filter by project
- `category` (optional) — Filter by category
- `limit` (optional, default: `50`) — Max results
- `offset` (optional, default: `0`) — Pagination offset

**Response (200 OK):**
```json
{
  "facts": [
    {
      "id": "fact-1",
      "workspace_id": "global",
      "project_id": null,
      "fact": "The authentication module uses JWT tokens with RSA256 signing",
      "themes": ["auth", "security"],
      "category": "documentation",
      "confidence": 0.85,
      "sensitivity": "public"
    }
  ],
  "total": 2450,
  "limit": 50,
  "offset": 0
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/knowledge

Manually add a fact to the knowledge base.

**Auth:** Bearer token required

**Request:**
```json
{
  "workspace_id": "global",
  "project_id": "proj-1",
  "fact": "The API uses Bearer token authentication via api_key stored in auth.db",
  "themes": ["auth", "api"],
  "category": "documentation",
  "language": "Rust",
  "tags": ["auth", "jwt", "security"],
  "confidence": 0.9,
  "sensitivity": "public",
  "session_id": "session-123",
  "source_url": "https://github.com/org/repo/blob/main/docs/auth.md"
}
```

**Response (201 Created):**
```json
{
  "ok": true,
  "id": "fact-uuid-1234"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/knowledge/import/docs

Import documentation from a URL or raw content into the knowledge base.

**Auth:** Bearer token required

**Request:**
```json
{
  "url": "https://example.com/docs",
  "content": null,
  "workspace_id": "global",
  "project_id": "proj-1",
  "category": "documentation",
  "themes": ["docs", "api"],
  "title": "External API Docs",
  "source": "example.com"
}
```

**Response (200 OK):**
```json
{
  "ok": true,
  "id": "fact-uuid-5678"
}
```

**Errors:**
- `400 Bad Request` — Neither `url` nor `content` provided
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Import failed

---

### GET /api/v1/knowledge/sessions

List knowledge sessions for a workspace.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (optional, default: `global`) — Workspace ID

**Response (200 OK):**
```json
{
  "workspace_id": "global",
  "sessions": [
    {
      "session_id": "session-123",
      "updated_at": "2026-07-03T12:00:00Z",
      "fact_count": 15
    }
  ]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Database error

---

### GET /api/v1/knowledge/sessions/{session_id}

Get facts for a specific knowledge session.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (optional, default: `global`) — Workspace ID

**Response (200 OK):**
```json
{
  "session_id": "session-123",
  "workspace_id": "global",
  "facts": [
    {
      "id": "fact-1",
      "fact": "The authentication module uses JWT tokens",
      "themes": ["auth", "security"],
      "category": "documentation",
      "confidence": 0.85,
      "session_id": "session-123"
    }
  ]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Session not found
- `500 Internal Server Error` — Database error

---

### GET /api/v1/knowledge/dedup/find

Find duplicate facts in the knowledge base.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (optional, default: `global`) — Workspace ID

**Response (200 OK):**
```json
{
  "workspace_id": "global",
  "duplicate_groups": [
    {
      "fact_text": "The auth module uses JWT tokens",
      "ids": ["fact-1", "fact-2"],
      "items": [
        {"id": "fact-1", "fact": "The auth module uses JWT tokens", "themes": ["auth"], "category": "documentation", "confidence": 0.85},
        {"id": "fact-2", "fact": "The auth module uses JWT tokens", "themes": ["auth"], "category": "documentation", "confidence": 0.8}
      ]
    }
  ],
  "group_count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Database error

---

### POST /api/v1/knowledge/dedup/merge

Merge duplicate facts, keeping one and removing the others.

**Auth:** Bearer token required

**Request:**
```json
{
  "workspace": "global",
  "keep_id": "fact-1",
  "merge_ids": ["fact-2", "fact-3"]
}
```

**Response (200 OK):**
```json
{
  "ok": true,
  "merged": 2
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

## 16. TechStack

### GET /api/v1/techstack

List all stored tech stacks (global view across all workspaces).

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "detected_languages": ["Rust", "TypeScript", "Python"],
  "projects": [
    {
      "project_name": "brainiak-core",
      "root_path": "crates/brainiak-core",
      "language": "Rust",
      "dependencies": [
        {"name": "serde", "version": "1.0", "source": "cargo"}
      ]
    }
  ]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### GET /api/v1/techstack/{workspace_id}

Get the tech stack for a specific workspace.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "detected_languages": ["Rust", "TypeScript"],
  "projects": [...]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace or stack not found
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/techstack/{workspace_id}

Analyze workspace projects and persist the tech stack.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "detected_languages": ["Rust", "TypeScript"],
  "projects": [...]
}
```

**Errors:**
- `400 Bad Request` — No projects found (run discovery first)
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Analysis failed

---

### POST /api/v1/techstack/{workspace_id}/detect

Analyze workspace projects but do NOT persist the results (dry-run).

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "workspace_id": "ws-abc123",
  "detected_languages": ["Rust", "TypeScript"],
  "projects": [...]
}
```

**Errors:**
- `400 Bad Request` — No projects found (run discovery first)
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Analysis failed

---

## 17. Projects

### GET /api/v1/projects

List registered projects, optionally filtered by workspace.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (optional) — Workspace ID to filter by

**Response (200 OK):**
```json
{
  "projects": [
    {
      "id": "proj-1",
      "workspace_id": "ws-abc123",
      "name": "brainiak-core",
      "root_path": "crates/brainiak-core",
      "relative_label": "Brainiak Core",
      "repo_url": "https://github.com/org/repo",
      "role": "backend",
      "created_at": "2026-07-03T12:00:00Z",
      "updated_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### GET /api/v1/projects/discover

Discover candidate projects (subdirectories with project markers) without registering them. Only shows candidates not already registered.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (required) — Workspace ID to discover projects in

**Response (200 OK):**
```json
{
  "candidates": [
    {
      "id": "brainiak-core",
      "workspace_id": "ws-abc123",
      "name": "brainiak-core",
      "root_path": "crates/brainiak-core",
      "relative_label": "Brainiak Core",
      "role": "unknown",
      "created_at": "2026-07-03T12:00:00Z",
      "updated_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Discovery failed

---

### POST /api/v1/projects/confirm

Register one or more discovered candidate projects.

**Auth:** Bearer token required

**Request:**
```json
{
  "workspace": "ws-abc123",
  "project_ids": ["brainiak-core", "brainiak-api"]
}
```

**Response (200 OK):**
```json
{
  "registered": 2
}
```

**Errors:**
- `400 Bad Request` — Workspace is required
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

## 18. Conversations

### GET /api/v1/conversations

List conversations, optionally filtered by workspace.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (optional) — Workspace ID

**Response (200 OK):**
```json
{
  "conversations": [
    {
      "id": "conv-1",
      "workspace_id": "ws-abc123",
      "title": "Auth investigation",
      "message_count": 15,
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### GET /api/v1/conversations/search

Search conversation messages by text query.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (required) — Workspace ID
- `query` (required) — Search text
- `limit` (optional, default: `10`) — Max results

**Response (200 OK):**
```json
{
  "results": [
    {
      "conversation_id": "conv-1",
      "message_id": "msg-1",
      "role": "user",
      "content": "How does authentication work?",
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `400 Bad Request` — Missing required query parameters
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/conversations/import

Detect and import all chat history sources for a workspace.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (required) — Workspace ID
- `project_id` (optional) — Project ID

**Response (200 OK):**
```json
{
  "imported": true,
  "sources": 2,
  "total_messages": 150,
  "results": [
    {
      "source": "vscode-copilot",
      "messages_imported": 100
    },
    {
      "source": "claude-code",
      "messages_imported": 50
    }
  ]
}
```

**Errors:**
- `400 Bad Request` — Missing workspace
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Import failed

---

### GET /api/v1/conversations/sources

List detected chat sources without importing.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "sources": [
    {
      "name": "vscode-copilot",
      "label": "VS Code Copilot Chat",
      "available": true
    },
    {
      "name": "claude-code",
      "label": "Claude Code",
      "available": true
    }
  ],
  "count": 2
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Detection error

---

### POST /api/v1/conversations/sync-vscode

Import VS Code Copilot chat sessions JSONL files into storage.

**Auth:** Bearer token required

**Query Parameters:**
- `workspace` (required) — Workspace ID
- `project_id` (optional) — Project ID

**Response (200 OK):**
```json
{
  "synced": true,
  "sessions": 3,
  "total_messages": 75,
  "results": [
    {
      "source": "vscode-copilot",
      "messages_imported": 75
    }
  ]
}
```

**Errors:**
- `400 Bad Request` — Missing workspace
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Sync failed

---

### GET /api/v1/conversations/{conversation_id}/messages

List messages for a specific conversation.

**Auth:** Bearer token required

**Query Parameters:**
- `limit` (optional, default: `500`) — Max messages

**Response (200 OK):**
```json
{
  "messages": [
    {
      "id": "msg-1",
      "conversation_id": "conv-1",
      "role": "user",
      "content": "How does authentication work?",
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 15
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Conversation not found
- `500 Internal Server Error` — Storage error

---

## 19. Skills

### GET /api/v1/skills/{workspace_id}

List workflow skills for a workspace with optional status filter.

**Auth:** Bearer token required

**Query Parameters:**
- `status` (optional) — Filter by status (e.g. `active`, `archived`)

**Response (200 OK):**
```json
{
  "skills": [
    {
      "id": "skill-1",
      "workspace_id": "ws-abc123",
      "name": "Code Review",
      "status": "active",
      "created_at": "2026-07-03T12:00:00Z"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Workspace not found
- `500 Internal Server Error` — Storage error

---

## 20. Approvals

### GET /api/v1/approvals/pending

List all pending approval requests from agents.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "requests": [
    {
      "id": "apr-1",
      "agent_id": "agent-1",
      "tool_name": "execute_command",
      "arguments": {"command": "npm install"},
      "reason": "Installing new dependencies requires approval",
      "workspace_id": "ws-abc123",
      "created_at": "2026-07-03T12:00:00Z",
      "status": "Pending"
    }
  ],
  "count": 1
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/approvals/{id}

Approve or deny a pending approval request.

**Auth:** Bearer token required

**Request:**
```json
{
  "approved": true
}
```

**Response (200 OK):**
```json
{
  "status": "resolved"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Approval request not found
- `500 Internal Server Error` — Resolution failed

---

## 21. Policies

### GET /api/v1/policies

List all policies.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "policies": [
    {
      "id": "pol-1",
      "name": "deny-rm-rf",
      "rules": [
        {
          "tool_pattern": "execute_command",
          "command_pattern": "rm -rf",
          "decision": "deny",
          "reason": "Prevents destructive file deletion"
        }
      ],
      "created_at": "2026-07-03T12:00:00Z"
    }
  ]
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/policies

Create a new policy.

**Auth:** Bearer token required

**Request:**
```json
{
  "name": "deny-rm-rf",
  "rules": [
    {
      "tool_pattern": "execute_command",
      "command_pattern": "rm -rf",
      "decision": "deny",
      "reason": "Prevents destructive file deletion"
    }
  ]
}
```

**Response (200 OK):**
```json
{
  "id": "pol-1",
  "name": "deny-rm-rf",
  "rules": [...],
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `409 Conflict` — Policy already exists
- `500 Internal Server Error` — Storage error

---

### PUT /api/v1/policies/{id}

Update an existing policy.

**Auth:** Bearer token required

**Request:**
```json
{
  "name": "deny-rm-rf",
  "rules": [...]
}
```

**Response (200 OK):**
```json
{
  "id": "pol-1",
  "name": "deny-rm-rf",
  "rules": [...],
  "created_at": "2026-07-03T12:00:00Z"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Policy not found
- `500 Internal Server Error` — Storage error

---

### DELETE /api/v1/policies/{id}

Delete a policy.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "deleted": true
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `404 Not Found` — Policy not found
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/policies/test

Test a tool call against a workspace's policy (evaluates default policy).

**Auth:** Bearer token required

**Request:**
```json
{
  "tool_name": "execute_command",
  "workspace_id": "ws-abc123"
}
```

**Response (200 OK):**
```json
{
  "tool_name": "execute_command",
  "workspace_id": "ws-abc123",
  "matched_rule": "Allow"
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Evaluation error

---

## 22. Telemetry

### GET /api/v1/telemetry/status

Get telemetry status (enabled/disabled) and events collected count.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "enabled": true,
  "events_collected": 1250
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### POST /api/v1/telemetry/config

Enable or disable telemetry collection.

**Auth:** Bearer token required

**Request:**
```json
{
  "enabled": false
}
```

**Response (200 OK):**
```json
{
  "enabled": false
}
```

**Errors:**
- `400 Bad Request` — Invalid input
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

## 23. Settings

### GET /api/v1/settings

Get all dashboard settings. Never exposes the password hash — only returns whether a password is set.

**Auth:** Bearer token required

**Response (200 OK):**
```json
{
  "startup_mode": "minimized",
  "terminal_app": "powershell",
  "backup_schedule": "daily",
  "tray_enabled": true,
  "password_set": true
}
```

**Errors:**
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

### PUT /api/v1/settings

Save dashboard settings. Only the provided fields are updated. Requires `current_password` when changing an existing password.

**Auth:** Bearer token required

**Request:**
```json
{
  "startup_mode": "normal",
  "terminal_app": "cmd",
  "backup_schedule": "weekly",
  "tray_enabled": false,
  "new_password": "new-secret",
  "current_password": "old-secret"
}
```

**Response (200 OK):**
```json
{
  "ok": true
}
```

**Errors:**
- `400 Bad Request` — Incorrect current password
- `401 Unauthorized` — Missing or invalid API key
- `500 Internal Server Error` — Storage error

---

## Common Error Codes

| Status Code | Meaning |
|-------------|---------|
| `200 OK` | Success |
| `201 Created` | Resource created |
| `400 Bad Request` | Invalid input (missing fields, validation error) |
| `401 Unauthorized` | Missing or invalid `Authorization: Bearer <key>` header |
| `404 Not Found` | Resource not found |
| `409 Conflict` | Resource already exists |
| `429 Too Many Requests` | Rate limit exceeded (100 req/min/IP) |
| `500 Internal Server Error` | Unexpected server error |