# Sprint 55: Documentation Completeness

> **Date:** 2026-07-03
> **Sprint:** 55
> **Theme:** Fill all documentation gaps and fix inconsistencies for beta readiness
> **Duration:** 1 week
> **Dependencies:** Sprint 54 (DevOps & Distribution)
> **Status:** ✅ Complete — commit `f4d4e9b`
> **Audit Reference:** Pre-Beta Audit 2026-07-03 — Documentation Findings

---

## 1. Executive Summary

The documentation audit found **7 critical missing docs** (REST API reference, dashboard guide, desktop guide, sync guide, CONTRIBUTING.md, troubleshooting consolidation, configuration reference) and **4 accuracy issues** (tool count mismatch, crate name mismatches, outdated limitations, Portuguese docs). This sprint fills all gaps and fixes all inconsistencies, bringing documentation from 60% to 95%+ beta-ready.

---

## 2. Goals & Objectives

| #   | Goal                       | KPI                            | Audit Gap Addressed |
| --- | -------------------------- | ------------------------------ | ------------------- |
| G1  | REST API reference         | All 35+ endpoints documented   | Missing API docs    |
| G2  | Dashboard & desktop guides | Complete user guides           | Missing user docs   |
| G3  | Contributing guide         | CONTRIBUTING.md with dev setup | Missing dev docs    |
| G4  | Fix all inconsistencies    | 0 doc-code mismatches          | Accuracy issues     |

---

## 3. Tickets

### UX-5501: Create REST API Reference

**Priority:** P0
**Type:** Documentation
**Files:**

- `docs/rest-api-reference.md` (new)

**Description:**

Document all REST API endpoints with methods, paths, request/response examples, and auth requirements.

Structure:

1. **Authentication** — How to get and use API tokens
2. **Workspaces** — CRUD operations
3. **Projects** — CRUD operations
4. **Indexing** — Start/stop/status
5. **Memory** — Episodes, facts, raw events
6. **Context Packs** — Generate, retrieve
7. **Providers** — List, configure, test
8. **Models** — List, aliases
9. **Health** — Health check, telemetry
10. **Gateway** — Chat completions, tool calls
11. **Backup** — Create, restore, list
12. **Audit** — Search events

Each endpoint:

````markdown
### POST /api/v1/workspaces

Create a new workspace.

**Auth:** Bearer token required

**Request:**

```json
{
  "name": "my-project",
  "root_path": "/path/to/project"
}
```
````

**Response (201):**

```json
{
  "id": "ws-abc123",
  "name": "my-project",
  "root_path": "/path/to/project",
  "created_at": "2026-07-03T..."
}
```

**Errors:**

- 400 — Invalid input
- 401 — Unauthorized
- 409 — Workspace already exists

```

**Acceptance Criteria:**
- All 35+ endpoints documented
- Each endpoint has: method, path, auth, request body, response, error codes
- Examples are valid JSON
- Cross-referenced from README.md

---

### UX-5502: Create Dashboard User Guide

**Priority:** P0
**Type:** Documentation
**Files:**
- `docs/dashboard-guide.md` (new)

**Description:**

Write a comprehensive guide for the React dashboard covering:

1. **Getting Started** — How to start the dashboard (`brainiak dashboard`)
2. **Navigation** — Sidebar structure, page descriptions
3. **Dashboard Page** — Overview, health status, quick actions
4. **Workspaces Page** — Create, manage, switch workspaces
5. **Providers Page** — Configure AI providers, test connections
6. **Memory Page** — View episodes, facts, search memories
7. **Conversations Page** — Import and browse chat history
8. **Health Page** — System health, telemetry, metrics
9. **Settings Page** — Configuration, themes, language
10. **Terminal Panel** — Built-in terminal, session management

Include screenshots or ASCII diagrams of the layout.

**Acceptance Criteria:**
- All 15+ pages documented
- Each page has: purpose, key features, common workflows
- Navigation flow explained
- Terminal panel usage explained
- Cross-referenced from README.md

---

### UX-5503: Create Desktop (Tauri) Guide

**Priority:** P1
**Type:** Documentation
**Files:**
- `docs/desktop-guide.md` (new)

**Description:**

Write a guide for the Tauri v2 desktop application:

1. **Installation** — Download MSI/AppImage/DMG, system requirements
2. **First Run** — Setup wizard, workspace configuration
3. **System Tray** — Tray icon, quick actions, quit
4. **Embedded API** — How the desktop runs the API in background
5. **Window Management** — Single instance, focus existing window
6. **Updates** — How to check for updates (manual for now)
7. **Troubleshooting** — Common issues (port conflicts, missing WebView2)

**Acceptance Criteria:**
- Installation instructions for Windows, Linux, macOS
- System requirements documented
- System tray usage explained
- Troubleshooting section covers common issues
- Cross-referenced from README.md

---

### UX-5504: Create Sync Providers Guide

**Priority:** P1
**Type:** Documentation
**Files:**
- `docs/sync-guide.md` (new)

**Description:**

Document all 5 sync providers:

1. **WebDAV** — Nextcloud, ownCloud, generic WebDAV
2. **S3** — AWS S3, MinIO, Backblaze B2
3. **Google Drive** — OAuth setup, folder mapping
4. **Dropbox** — OAuth setup, selective sync
5. **Local** — LAN sync, shared folder

Each provider:
- Setup instructions
- Configuration YAML example
- Authentication flow
- Limitations and rate limits
- Troubleshooting

**Acceptance Criteria:**
- All 5 providers documented
- Each has setup instructions and YAML example
- OAuth flows explained for Google Drive and Dropbox
- Cross-referenced from README.md

---

### UX-5505: Create CONTRIBUTING.md

**Priority:** P0
**Type:** Documentation
**Files:**
- `CONTRIBUTING.md` (new)

**Description:**

Write a contributing guide for new developers:

1. **Getting Started** — Clone, prerequisites (Rust, Node, pnpm)
2. **Development Environment** — Setup, env vars, IDE recommendations
3. **Workspace Structure** — Crate layout, how to navigate
4. **Running Tests** — Per-crate, full workspace, dashboard tests
5. **Health Check** — `pwsh -File scripts/health-check.ps1`
6. **Code Style** — Rust formatting, clippy, Biome for frontend
7. **Commit Convention** — Conventional Commits format, allowed types
8. **Pull Request Process** — Branch naming, PR template, review criteria
9. **Debugging Tips** — Logging, breakpoints, MCP inspector
10. **Adding New Tools** — How to register a tool in MCP and/or Gateway

**Acceptance Criteria:**
- Complete dev environment setup documented
- All test running commands documented
- Commit convention with examples
- PR process clear
- Cross-referenced from README.md

---

### UX-5506: Consolidate Troubleshooting Guide

**Priority:** P1
**Type:** Documentation
**Files:**
- `docs/troubleshooting.md` (new)
- `docs/getting-started.md` (update — remove troubleshooting section)
- `docs/subagent-setup.md` (update — remove troubleshooting section)
- `docs/backup-and-restore.md` (update — remove troubleshooting section)

**Description:**

Consolidate all troubleshooting content from scattered docs into a single canonical guide:

Sections:
1. **Installation Issues** — Rust toolchain, pnpm, Tauri prerequisites
2. **API Server Issues** — Port conflicts, SQLite errors, auth failures
3. **MCP Server Issues** — stdio transport, HTTP backend, tool errors
4. **Gateway Issues** — Provider errors, timeout, rate limits
5. **Indexing Issues** — Slow indexing, missing files, out of memory
6. **Dashboard Issues** — Blank page, API connection, build errors
7. **Desktop Issues** — WebView2 missing, port conflict, won't start
8. **Memory Issues** — Vector search, HNSW, embeddings
9. **Backup Issues** — Encryption errors, restore failures
10. **Sync Issues** — Provider auth, conflicts, rate limits

Each entry: symptom, cause, solution.

**Acceptance Criteria:**
- Single `docs/troubleshooting.md` with all content
- Other docs updated to link to the canonical guide
- ≥30 troubleshooting entries
- Table of contents with anchors
- Cross-referenced from README.md

---

### UX-5507: Fix Documentation Inconsistencies

**Priority:** P0
**Type:** Documentation
**Files:**
- `README.md` (update)
- `docs/architecture.md` (update)
- `docs/security-model.md` (update)
- `sprint-planning/README.md` (update)

**Description:**

Fix all accuracy issues found in the audit:

1. **README.md** — Update "12 tools" to actual count (27 MCP + 16 Gateway). Link to `docs/mcp-tools.md` and `docs/architecture/tool-architecture.md`
2. **docs/architecture.md** — Fix crate names to match actual `Cargo.toml` workspace members. Fix storage table names to match actual migrations
3. **docs/security-model.md** — Remove "Cloud backup not implemented" (it IS implemented). Update alpha limitations section
4. **sprint-planning/README.md** — Update "Current Date" to 2026-07-03. Clarify status of sprints 14-18
5. **docs/mcp-action-plan-2026-06-08.md** — Translate to English or move to `docs/deprecated/internal/`
6. **docs/online-only-warning.md** — Translate to English and expand

**Acceptance Criteria:**
- README tool count matches actual registry
- Architecture doc crate names match Cargo.toml
- Security model doc reflects current state
- Sprint README date is current
- No Portuguese docs in public `docs/` (moved to `docs/deprecated/internal/` or translated)
- All internal links verified

---

### UX-5508: Create Configuration Reference

**Priority:** P2
**Type:** Documentation
**Files:**
- `docs/configuration-reference.md` (new)

**Description:**

Document all configuration files and options:

1. **brainiak.providers.yaml** — Provider configuration format
2. **brainiak.profiles.yaml** — Tool profile configuration
3. **brainiak.policies.yaml** — Policy configuration
4. **.brainiakignore** — Ignore file format (gitignore syntax)
5. **Environment Variables** — All env vars with defaults and descriptions
6. **Data Directory** — Where data is stored, how to change location
7. **Model Aliases** — How to configure model name mapping

**Acceptance Criteria:**
- All config files documented with examples
- All environment variables listed with defaults
- Data directory structure explained
- Cross-referenced from README.md and CONTRIBUTING.md

---

## 4. Documentation Scorecard

| Area | Before | Target |
|------|--------|--------|
| REST API docs | 30% | 95% |
| Dashboard guide | 0% | 90% |
| Desktop guide | 0% | 90% |
| Sync guide | 15% | 90% |
| Contributing guide | 0% | 100% |
| Troubleshooting | 40% | 85% |
| Config reference | 0% | 90% |
| Doc-code consistency | 60% | 100% |

---

## 5. Acceptance Criteria

- [ ] UX-5501: REST API reference with all endpoints
- [ ] UX-5502: Dashboard user guide
- [ ] UX-5503: Desktop (Tauri) guide
- [ ] UX-5504: Sync providers guide
- [ ] UX-5505: CONTRIBUTING.md
- [ ] UX-5506: Consolidated troubleshooting guide
- [ ] UX-5507: All inconsistencies fixed
- [ ] UX-5508: Configuration reference
- [ ] All existing tests pass
- [ ] `pwsh -File scripts/health-check.ps1` exits 0

---

## 6. Definition of Done

- [ ] UX-5501: REST API reference
- [ ] UX-5502: Dashboard guide
- [ ] UX-5503: Desktop guide
- [ ] UX-5504: Sync guide
- [ ] UX-5505: CONTRIBUTING.md
- [ ] UX-5506: Troubleshooting guide
- [ ] UX-5507: Fix inconsistencies
- [ ] UX-5508: Configuration reference
```

