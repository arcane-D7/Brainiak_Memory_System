# Sprint 18 — Agentic Control Plane: AST, Skeletonization, LSIF

> **Date:** 2026-06-11  
> **Sprint:** 18  
> **Theme:** Transform Brainiak MCP into an Agentic Control Plane with AST parsing, skeletonization, and semantic navigation via SCIP/LSIF  
> **Audit Reference:** `docs/deprecated/audit/external-audit/Relatorio_Arquitetura_Agentic_Brainiak_MCP.md` §1–4, Roadmap Priorizado FASE 1 (1.1–1.6)  
> **Duration:** 1 week  
> **Dependencies:** Sprint 17  
> **Status:** Planning

> **⚠️ CONTENT SWAP NOTICE: This sprint plan's body should contain the Agentic Control Plane content (AST, tree-sitter, LSIF). The original Sprint 13 content is the source of truth — see `sprint-planning/sprint-13/plan.md` for complete task details. Task numbers should read 18.x instead of 13.x.**

---

## Audit-to-Task Traceability Matrix

| Task | Audit Source | Priority | Description |
|------|-------------|----------|-------------|
| 18.1 | Architect Audit R1 §1 | P0 | Integração tree-sitter: Crate `brainiak-ast` + Language Bindings |
| 18.2 | Roadmap FASE 1.1 | P0 | Tool `outline_module`: Skeletonization (Mapa de Repositório) — 98% token savings |
| 18.3 | Architect Audit R1 §1 | P0 | AST-Node Patching Engine: `replace_ast_node`, `insert_class_method` |
| 18.4 | Roadmap FASE 1.3 | P1 | Self-Healing JSON Parsers: Diagnóstico Estruturado de Compilador |
| 18.5 | Roadmap FASE 1.5 | P1 | File-Watcher Watchdog: Indexação Incremental em Tempo Real |
| 18.6 | Roadmap FASE 1.4 | P1 | Navegação via Compilador: SCIP / LSIF + `find_symbol_references` |
| 18.7 | Roadmap FASE 1.6 | P2 | Output 100% JSON: Universal Agent-First Responses |

> **Note:** See `sprint-planning/sprint-13/plan.md` for full technical specifications, code samples, and audit citations. Task numbers here (18.x) correspond to 13.x in the source file.

---

## Task 18.1 — Integração tree-sitter: Crate `brainiak-ast` + Language Bindings

**Priority:** P0 — blocks all agentic infrastructure  
**Effort:** Medium  
**Impact:** Enables AST-based parsing for all supported languages

### Problem

Brainiak currently interacts with code via raw text and unified diffs. LLMs fail on context mismatches, consume excessive tokens on `read_file`, and produce semantic hallucinations when searching code with vector embeddings.

> **Complete implementation details, code samples, and step-by-step tasks are in `sprint-planning/sprint-13/plan.md`.**  
> Task numbering: 13.1 → 18.1, 13.2 → 18.2, etc.

---

## Original Documentation Content (to be replaced)

The body below contains the old Sprint 18 documentation content. It should be replaced with the full Agentic Control Plane content from Sprint 13.

---

### Documentation Audit Problem

The Documentation Audit reports a systemic version mismatch:

> *"The project suffers from a **version identity crisis** — the code is at v0.3.0 but the README and CHANGELOG still reference v0.1.0-alpha.1."*  
> — Documentation Audit, Executive Summary

And specifically:

> *"`Cargo.toml` workspace: `0.3.0` — ✅ Source of truth. `README.md` header: `v0.1.0-alpha.1` — ❌ 3 minor versions behind. `CHANGELOG.md`: Only `0.1.0-alpha.1` entry — ❌ Missing v0.2.0 and v0.3.0. `SECURITY.md` footer: `v0.1.0-alpha.1` — ❌ Stale. `ROADMAP.md` header: `v0.1.0-alpha.1` — ❌ Stale."*  
> — Documentation Audit, §2 Accuracy

### Files to Change

| File | Line(s) | Current Text | Replacement |
|------|---------|-------------|-------------|
| `README.md` | 3 | `> **Public Alpha — v0.1.0-alpha.1**` | `> **Public Alpha — v0.3.0**` |
| `README.md` | 35 | `\| Release \| **Public Alpha (v0.1.0-alpha.1)** \|` | `\| Release \| **Public Alpha (v0.3.0)** \|` |
| `README.md` | 424 | `not implemented in v0.1.0-alpha.1` | `not implemented in v0.3.0` |
| `SECURITY.md` | 20 | `not implemented in v0.1.0-alpha.1` | `available since v0.2.0` |
| `SECURITY.md` | 167 | `applies to: \`v0.1.0-alpha.1\`` | `applies to: \`v0.3.0\`` |
| `ROADMAP.md` | 3 | `## Current Version: v0.1.0-alpha.1` | `## Current Version: v0.3.0` |

### Files to Create

- `crates/brainiak-ast/Cargo.toml`
- `crates/brainiak-ast/src/lib.rs`
- `crates/brainiak-ast/src/languages.rs`
- `crates/brainiak-ast/src/tree.rs`

### README.md — Line 3 (BEFORE)

```markdown
> **Public Alpha — v0.1.0-alpha.1**  
> Local-first. Experimental. Not yet stable.
```

### README.md — Line 3 (AFTER)

```markdown
> **Public Alpha — v0.3.0**  
> Local-first. Experimental. Not yet stable.
```

### README.md — Line 35 (BEFORE)

```markdown
| Release | **Public Alpha (v0.1.0-alpha.1)** |
```

### README.md — Line 35 (AFTER)

```markdown
| Release | **Public Alpha (v0.3.0)** |
```

### README.md — Line 424 (BEFORE)

```
- **Cloud/online backup** — not implemented in v0.1.0-alpha.1; only local AES-GCM backup is available
```

### README.md — Line 424 (AFTER)

```
- **Cloud/online backup** — implemented via 5 sync providers (Supabase, Turso, Neon, PlanetScale, Mongo Atlas); local AES-GCM backup also available
```

### SECURITY.md — Line 20 (BEFORE)

```
Cloud backup is not implemented in v0.1.0-alpha.1 — only local AES-GCM backup is available.
```

### SECURITY.md — Line 20 (AFTER)

```
Cloud backup is available since v0.2.0 via 5 sync providers. Local AES-GCM backup is also available.
```

### SECURITY.md — Line 167 (BEFORE)

```
This security policy applies to: `v0.1.0-alpha.1` and later versions until superseded.
```

### SECURITY.md — Line 167 (AFTER)

```
This security policy applies to: `v0.3.0` and later versions until superseded.
```

### ROADMAP.md — Line 3 (BEFORE)

```markdown
## Current Version: v0.1.0-alpha.1 (June 2026)
```

### ROADMAP.md — Line 3 (AFTER)

```markdown
## Current Version: v0.3.0 (June 2026)
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §2 Accuracy — Version Mismatch:*  
> "The project has shipped at least two additional versions but the user-facing docs still say 'Public Alpha — v0.1.0-alpha.1.' This undermines credibility and makes it impossible for users to know what features they have."

---

## Task 18.2 — CHANGELOG Reconstruction: v0.2.0 + v0.3.0 Entries

**Priority:** P0 — closes the version history gap  
**Effort:** Medium (research from ROADMAP + git log + sprint plans)  
**Impact:** Closes G5

### Problem

The Documentation Audit states:

> *"Single entry. The CHANGELOG has only one version entry: `[0.1.0-alpha.1] - 2026-05-18`. The workspace is now at v0.3.0 but there are no entries for v0.2.0 or v0.3.0."*  
> — Documentation Audit, §7 Changelog Quality

And:

> *"The `ROADMAP.md` 'Completed After Audit' section effectively serves as an ad-hoc changelog, but it's not structured by version or date."*  
> — Documentation Audit, §7

### Files & Lines

**File:** `CHANGELOG.md`, after line 7 (after `## [Unreleased]` section, before `## [0.1.0-alpha.1]`)

### BEFORE (lines 7-10)

```markdown
## [Unreleased]

---

## [0.1.0-alpha.1] - 2026-05-18
```

### AFTER

```markdown
## [Unreleased]

### Added
- Sprint 18 documentation: architecture doc, getting-started tutorial, backup guide, subagent setup guide, MCP output schemas, REST API reference
- Dashboard accessibility improvements (ARIA labels, keyboard navigation, screen-reader support)

### Changed
- Version bump: v0.1.0-alpha.1 → v0.3.0 across all user-facing docs
- MCP tool count updated from "12" to "26" across README and docs

---

## [0.3.0] - 2026-06-09

### Added
- **14 new MCP tools**: `read_file`, `write_file`, `apply_patch`, `run_health_checks`, `configure_subagent`, `consolidate_memory`, `git_status`, `list_allowed_tasks`, `list_backups`, `run_backup`, `run_doctor`, `search_audit_log`, `search_conversations`, `search_event_memory`, `upsert_memory_event`
- **ToolRegistry** — single-source-of-truth tool dispatch with manifest generation
- **Event memory table** (Phase 6) — raw events, episodes, facts, themes with SQLite schema
- **5 sync providers**: Supabase, Turso, Neon, PlanetScale, Mongo Atlas (`brainiak sync setup --provider`)
- **`SensitivityLevel` enum** in `brainiak-core` (Public, Internal, Sensitive, Secret) — typed contract for all crates
- **`DataGovernanceService` trait** — cross-cutting data governance layer
- **PII scrubbing pipeline** — regex + NLP entity detection before context pack egress
- **Consent flow** — `brainiak consent` CLI + interactive prompts before data egress
- **Data retention** — configurable per-workspace retention policies + `brainiak memory purge`
- **Diversity re-ranking** — MMR (Maximal Marginal Relevance) in `brainiak-retrieval`
- **Sensitivity enforcement at retrieval** — `search_workspace_memory` now filters by caller sensitivity level
- **Sprint 15 security hardening**: TLS 1.3, HSTS, CSP, Argon2id upgrade, audit trail completeness
- **Sprint 16 data governance**: sensitivity classification, consent, retention, PII scrubbing, retrieval fairness
- **`brainiak conversations`** — 6 subcommands for chat transcript import, search, and compaction
- **`brainiak skills`** — workflow skill creation, approval, and rejection
- **`brainiak techstack`** — technology stack detection and reporting
- **`brainiak search`** — hybrid BM25 CLI search command

### Changed
- **Dashboard componentized**: single-file `main.tsx` (~3,284 lines) → 31 modular files with Atomic Design + Zustand state management
- **MCP tool count**: 12 → 26 (15 public + 11 internal)
- **Context budget default**: 4,000 → 12,000 tokens
- **`AppState` contention fix**: `Arc<Mutex<>>` replaced with `Arc<RwLock<>>` for read-heavy workloads
- **Provider configs migrated** from file-based JSON to SQLite (auto-migration on first `model` command)
- **`prepare_context_pack`** now populates `prior_decisions`, `themes`, `policy_notes`, `provider_constraints` from SQLite

### Fixed
- `search_workspace_memory` block_on deadlock risk resolved
- `record_memory_event` event_type validation added
- `preview_patch` protected path detection hardened
- Dashboard ContextPackPage shape mismatch (old `{files, token_budget, tokens_used}` → new ContextPack shape)
- Dashboard provider kind dropdown PascalCase → snake_case
- Dashboard memory browser wrong endpoint (`/context/prepare` → `/api/v1/memory/:id/episodes`)
- Dashboard graph page wrong endpoint (`/context/prepare` → `/api/v1/graph/:id`)
- Clippy `collapsible_if` lints in `list_backups` handler
- CLI `parse_kind` now returns error on unknown kind values instead of silently defaulting

### Known Limitations (v0.3.0)
- **Alpha quality** — storage schema may change between releases without migration
- **Managed agents are experimental** — not suitable for production use
- **BitNet local model** — scaffold only, not functional (Sprint 17 targets ONNX integration)
- **No binary releases** — install from source only
- **No team/multi-user support** — single-user local only
- **Embeddings require an external provider** — no bundled embedding model (Sprint 17 targets `all-MiniLM-L6-v2`)

---

## [0.2.0] - 2026-05-28

### Added
- **REST API** (Axum 0.8, `127.0.0.1:7747`) — ~35 endpoints across workspaces, memory, context, graph, providers, subagents, backup, index, audit, auth
- **Dashboard** (React SPA) — 15 pages: workspaces, memory browser, graph view, context pack explorer, providers, subagents, backup, conversations, skills, settings
- **Desktop app** (Tauri v2) — single-instance, system tray, window management
- **Bearer token authentication** — constant-time comparison, 256-bit URL-safe base64
- **Per-IP rate limiting** — 100 req/min via `governor`
- **CORS support** — configurable origins
- **`brainiak api`** — start REST API server
- **`brainiak dashboard`** — start API + dashboard frontend
- **`brainiak api-key`** — print current Bearer token
- **Managed agents** — 6 profiles, tool-loop execution with policy evaluation
- **Subagent profiles** — IDE config installers for Copilot, Claude Code, Cursor, Cline, Codex CLI, OpenCode
- **`brainiak subagent`** — setup, create, list, models, test, install commands
- **`brainiak agent`** — create, list, run, show, run-history commands
- **Backup encryption** — AES-256-GCM + zstd compression
- **`brainiak backup`** — setup, test, run, restore, list commands
- **Knowledge graph** — nodes, edges, god-nodes, export as JSON
- **`brainiak graph`** — build, show, export, god-nodes commands
- **Project management** — `brainiak project add/list/show/remove/update/relation`
- **Conversations import** — `brainiak conversations detect/import/import-all/list/search/mark-compaction`
- **Skills workflow** — `brainiak skills create/list/approve/reject`
- **Sync providers scaffold** — `brainiak sync setup/push/pull/status/schema`

### Changed
- Crate count: 22 → 23 (`brainiak-conversations` added)
- `model_providers` and `subagent_profiles` fully migrated from file-based JSON to SQLite
- Shared conversion helpers `provider_config_to_stored` / `stored_to_provider_config` moved to `brainiak-storage`

### Known Limitations (v0.2.0)
- Dashboard was single-file React (~3,284 lines) — componentized in v0.3.0
- No event memory table — added in v0.3.0
- No sensitivity classification — added in v0.3.0
- No data governance layer — added in v0.3.0
- Sync providers were stubs — implemented in v0.3.0

---

## [0.1.0-alpha.1] - 2026-05-18
```

And the footer links must be updated — replace lines 112-113:

### BEFORE (lines 112-113)

```markdown
[Unreleased]: https://github.com/Freitas-MA/Brainiak_Memory_System/compare/v0.1.0-alpha.1...HEAD
[0.1.0-alpha.1]: https://github.com/Freitas-MA/Brainiak_Memory_System/releases/tag/v0.1.0-alpha.1
```

### AFTER

```markdown
[Unreleased]: https://github.com/Freitas-MA/Brainiak_Memory_System/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/Freitas-MA/Brainiak_Memory_System/releases/tag/v0.3.0
[0.2.0]: https://github.com/Freitas-MA/Brainiak_Memory_System/releases/tag/v0.2.0
[0.1.0-alpha.1]: https://github.com/Freitas-MA/Brainiak_Memory_System/releases/tag/v0.1.0-alpha.1
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §7 Changelog Quality:*  
> "The CHANGELOG has only one version entry … The ROADMAP doubles as changelog. The `ROADMAP.md` 'Completed After Audit' section effectively serves as an ad-hoc changelog, but it's not structured by version or date."

> *Same section:*  
> "Format is correct. The CHANGELOG follows Keep a Changelog format and SemVer versioning — the structure is right, just not maintained."

---

## Task 18.3 — Getting-Started Tutorial

**Priority:** P0 — first doc new users find  
**Effort:** Medium (~800 words)  
**Impact:** Closes G3; replaces stub with a complete onboarding walkthrough

### Problem

The Documentation Audit states:

> *"`docs/getting-started.md` is a stub. The file a new developer would naturally click says only 'Documento inicial.' The README serves as the de facto getting-started guide, but it's not linked from the stub."*  
> — Documentation Audit, §4 Onboarding

And:

> *"No tutorial or walkthrough. There's no step-by-step guide that takes a user from zero to a working MCP integration."*  
> — Documentation Audit, §4

### File & Lines

**File:** `docs/getting-started.md` — full rewrite

### BEFORE (entire file)

```markdown
# getting-started

Documento inicial.
```

### AFTER

```markdown
# Getting Started with Brainiak

This tutorial takes you from zero to a working Brainiak + IDE setup in under 10 minutes. You'll install Brainiak, initialize your environment, index a project, and connect an AI coding agent via MCP.

---

## Prerequisites

- **Rust toolchain** (1.85+) — [rustup.rs](https://rustup.rs)
- **Node.js 22+** — for dashboard (optional)
- **An IDE with MCP support** — VS Code with Copilot, Cursor, or Claude Code
- **Git** — for workspace awareness

---

## Step 1: Build from Source

```bash
git clone https://github.com/Freitas-MA/Brainiak_Memory_System.git
cd Brainiak_Memory_System
cargo build --release
```

The binary is at `target/release/brainiak.exe` (Windows) or `target/release/brainiak` (Linux/macOS).

Add it to your PATH or use the full path in commands below.

---

## Step 2: Initialize Brainiak

```bash
brainiak init --create-mcp
```

This creates:
- `~/.brainiak/auth.db` — SQLite database (WAL mode)
- `~/.brainiak/secrets/backup.key` — AES-256 device key
- `.vscode/mcp.json` in your current project — MCP configuration for VS Code

You'll be prompted to set a session password (used to encrypt secrets at rest) and an API key is auto-generated.

Verify the installation:

```bash
brainiak doctor
brainiak smoke-test
```

---

## Step 3: Create a Workspace

A workspace is a logical grouping of one or more project directories.

```bash
brainiak workspace create my-project --path /path/to/your/code
```

List your workspaces:

```bash
brainiak workspace list
brainiak workspace status my-project
```

---

## Step 4: Index Your Code

Indexing scans your project files, extracts symbols, and builds a searchable index.

```bash
brainiak index rebuild --workspace my-project
```

This respects `.gitignore` and a `.brainiakignore` file if present. Check index status:

```bash
brainiak index status --workspace my-project
```

---

## Step 5: Test Memory & Search

Record a memory event and search for it:

```bash
brainiak memory add-event --workspace my-project --type observation --content "This project uses Axum 0.8 for the REST API"
brainiak memory search --workspace my-project --query "Axum REST API"
```

Run a hybrid BM25 search across your indexed code:

```bash
brainiak search --workspace my-project --query "authentication middleware"
```

---

## Step 6: Connect an AI Coding Agent (MCP)

If you ran `brainiak init --create-mcp`, a `.vscode/mcp.json` was created. In VS Code with Copilot, the Brainiak MCP server starts automatically.

To start it manually:

```bash
brainiak mcp start
```

This launches a stdio JSON-RPC 2.0 server. Your IDE agent can now call Brainiak tools like `prepare_context_pack`, `search_workspace_memory`, `find_symbol`, and `get_workspace_orientation`.

To verify:

```bash
brainiak mcp status
brainiak mcp clients
```

---

## Step 7: Generate a Context Pack

Ask your IDE agent to use Brainiak — or test from CLI:

```bash
brainiak context prepare --workspace my-project --task "Add error handling to the authentication module"
```

This returns a `ContextPack` with:
- Relevant files and snippets (ranked by BM25 + cosine similarity)
- Prior decisions from workspace memory
- Policy notes and safety constraints

---

## Step 8: (Optional) Start the Dashboard

```bash
brainiak dashboard
```

Opens the React management UI at `http://127.0.0.1:4173`. The dashboard lets you browse memory episodes, explore the knowledge graph, manage model providers, configure subagents, and run backups — all visually.

---

## Step 9: (Optional) Add a Model Provider

Brainiak can use local or remote LLMs for semantic search and managed agents:

```bash
# Local Ollama
brainiak model add --id ollama --kind ollama --base-url http://localhost:11434/v1 --default-model llama3.2

# OpenAI-compatible (OpenRouter, Together, etc.)
brainiak model add --id openrouter --kind open_ai_compatible --base-url https://openrouter.ai/api/v1 --api-key-env OPENROUTER_API_KEY --default-model anthropic/claude-sonnet-4

# Test the connection
brainiak model test --id ollama
```

---

## Step 10: Create an Encrypted Backup

```bash
brainiak backup setup    # one-time key generation
brainiak backup test     # verify encryption roundtrip
brainiak backup run --workspace my-project
```

Backups are AES-256-GCM encrypted and stored locally. Cloud sync is available via `brainiak sync setup`.

---

## Next Steps

| You want to... | Read this |
|----------------|----------|
| Understand the architecture | [`docs/architecture.md`](./architecture.md) |
| See all CLI commands | [`docs/cli-reference.md`](./cli-reference.md) |
| Configure sync providers | `brainiak sync setup --help` |
| Set up subagents for your IDE | [`docs/subagent-setup.md`](./subagent-setup.md) |
| Understand the security model | [`SECURITY.md`](../SECURITY.md) |
| See what's planned | [`ROADMAP.md`](../ROADMAP.md) |

---

## Troubleshooting

| Problem | Solution |
|---------|----------|
| `brainiak: command not found` | Add `target/release/` to your PATH or use the full path |
| MCP server won't start | Run `brainiak doctor` to diagnose; check that no other instance is bound to the port |
| Index is empty | Ensure the workspace path exists and contains source files; run `index rebuild --full` |
| Dashboard won't load | Check that port 4173 is available; the dashboard proxies API calls to port 7747 |
| "Permission denied" on backup | Run `brainiak init` first to create `~/.brainiak/` directory structure |
| Model provider test fails | Verify the base URL is reachable; check API key environment variable is set |
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §4 Onboarding:*  
> "`docs/getting-started.md` is a stub. The file a new developer would naturally click says only 'Documento inicial.'"

> *Same section, Onboarding Score: 5/10:*  
> "A motivated developer can get the CLI running and MCP connected using the README alone. But they'll hit walls when trying to understand the codebase, contribute changes, or use the dashboard/desktop apps."

---

## Task 18.4 — Architecture Document with Mermaid Diagrams

**Priority:** P0 — critical for contributor onboarding  
**Effort:** Medium (~1,200 words + 4 Mermaid diagrams)  
**Impact:** Closes G4; provides system understanding for new contributors

### Problem

The Documentation Audit states:

> *"No architecture document — No `ARCHITECTURE.md` in root; old one in `sprint-planning/old-done/` is a 1-line stub."*  
> — Documentation Audit, §1 Coverage — Missing entirely

And:

> *"No architecture overview for developers. A contributor needs to understand 25 workspace members and their relationships. The only architecture doc is a 1-line stub in `sprint-planning/old-done/`."*  
> — Documentation Audit, §4 Onboarding

### File & Lines

**File:** `docs/architecture.md` — new file

### BEFORE

(File does not exist.)

### AFTER

```markdown
# Brainiak Architecture

This document describes the system architecture of Brainiak Memory System — a local-first MCP context gateway that indexes codebases, builds workspace-scoped memory, enforces security policies, and prepares compact context packs for AI coding agents.

---

## High-Level System Context

```mermaid
graph TB
    subgraph "IDE Agents"
        COPILOT[GitHub Copilot]
        CLAUDE[Claude Code]
        CURSOR[Cursor]
        CLINE[Cline]
    end

    subgraph "Brainiak"
        MCP[MCP Server<br/>stdio JSON-RPC 2.0<br/>26 tools]
        API[REST API<br/>Axum :7747<br/>Bearer auth]
        DASHBOARD[Dashboard<br/>React SPA :4173]
        DESKTOP[Desktop<br/>Tauri v2]
        CLI[CLI<br/>brainiak binary]
    end

    subgraph "Storage"
        SQLITE[(SQLite<br/>~/.brainiak/auth.db<br/>WAL mode)]
        INDEX[Workspace Index<br/>~/.brainiak/workspaces/]
        BACKUP[Encrypted Backups<br/>AES-256-GCM + zstd]
    end

    subgraph "External"
        LLM[Model Providers<br/>Ollama, OpenAI, NIM,<br/>OpenRouter, vLLM, TGI]
        CLOUD[Cloud Sync<br/>Supabase, Turso, Neon,<br/>PlanetScale, Mongo Atlas]
    end

    COPILOT -->|MCP| MCP
    CLAUDE -->|MCP| MCP
    CURSOR -->|MCP| MCP
    CLINE -->|MCP| MCP

    MCP --> SQLITE
    API --> SQLITE
    API --> INDEX
    CLI --> SQLITE
    CLI --> INDEX
    DASHBOARD -->|proxy| API
    DESKTOP -->|embed| API

    MCP --> LLM
    API --> LLM
    CLI --> CLOUD
```

---

## Crate Dependency Graph

Brainiak is a 23-crate Rust workspace. The dependency graph follows a layered architecture:

```mermaid
graph TD
    subgraph "Layer 0: Foundation"
        CORE[brainiak-core<br/>Domain types, enums]
    end

    subgraph "Layer 1: Infrastructure"
        STORAGE[brainiak-storage<br/>SQLite, migrations]
        AUTH[brainiak-auth<br/>Argon2, Bearer tokens]
        AUDIT[brainiak-audit<br/>Audit log]
        BACKUP[brainiak-backup<br/>AES-256-GCM]
        GIT[brainiak-git<br/>Git operations]
    end

    subgraph "Layer 2: Domain Services"
        INDEXER[brainiak-indexer<br/>File scanning]
        MEMORY[brainiak-memory<br/>Episodes, facts]
        GRAPH[brainiak-graph<br/>Knowledge graph]
        POLICY[brainiak-policy<br/>Access control]
        MODELS[brainiak-models<br/>LLM providers]
        RETRIEVAL[brainiak-retrieval<br/>BM25 + cosine + RRF]
        SEARCH[brainiak-search<br/>Hybrid search]
        SYNC[brainiak-sync<br/>Cloud sync]
    end

    subgraph "Layer 3: Application"
        AGENTS[brainiak-agents<br/>Managed agents]
        SUBAGENTS[brainiak-subagents<br/>IDE profiles]
        SANDBOX[brainiak-sandbox<br/>Task execution]
        CONV[brainiak-conversations<br/>Chat import]
        TOOLS[brainiak-tools<br/>Tool registry]
        TECHSTACK[brainiak-techstack<br/>Stack detection]
    end

    subgraph "Layer 4: Presentation"
        MCP_SRV[brainiak-mcp<br/>MCP server]
        API_SRV[brainiak-api<br/>REST API]
        CLI_APP[apps/cli<br/>brainiak binary]
        DASH[apps/dashboard<br/>React SPA]
        DESK[apps/desktop<br/>Tauri app]
    end

    CORE --> STORAGE
    CORE --> AUTH
    STORAGE --> INDEXER
    STORAGE --> MEMORY
    STORAGE --> GRAPH
    STORAGE --> POLICY
    STORAGE --> AUDIT
    STORAGE --> BACKUP
    CORE --> MODELS
    MEMORY --> RETRIEVAL
    INDEXER --> RETRIEVAL
    GRAPH --> RETRIEVAL
    MODELS --> RETRIEVAL
    RETRIEVAL --> SEARCH
    STORAGE --> SYNC
    CORE --> AGENTS
    POLICY --> AGENTS
    MODELS --> AGENTS
    AGENTS --> SUBAGENTS
    POLICY --> SANDBOX
    STORAGE --> CONV
    CORE --> TOOLS

    INDEXER --> MCP_SRV
    MEMORY --> MCP_SRV
    RETRIEVAL --> MCP_SRV
    POLICY --> MCP_SRV
    TOOLS --> MCP_SRV
    STORAGE --> API_SRV
    MEMORY --> API_SRV
    POLICY --> API_SRV
    API_SRV --> CLI_APP
    MCP_SRV --> CLI_APP
    API_SRV --> DASH
    API_SRV --> DESK
```

### Layering Rules

| Layer | Crates | Dependency Rule |
|-------|--------|----------------|
| **L0 — Foundation** | `brainiak-core` | Depends on nothing (except `serde`, `chrono`) |
| **L1 — Infrastructure** | `brainiak-storage`, `brainiak-auth`, `brainiak-audit`, `brainiak-backup`, `brainiak-git` | May depend on L0 only |
| **L2 — Domain** | `brainiak-indexer`, `brainiak-memory`, `brainiak-graph`, `brainiak-policy`, `brainiak-models`, `brainiak-retrieval`, `brainiak-search`, `brainiak-sync` | May depend on L0-L1 |
| **L3 — Application** | `brainiak-agents`, `brainiak-subagents`, `brainiak-sandbox`, `brainiak-conversations`, `brainiak-tools`, `brainiak-techstack` | May depend on L0-L2 |
| **L4 — Presentation** | `brainiak-mcp`, `brainiak-api`, `apps/cli`, `apps/dashboard`, `apps/desktop` | May depend on L0-L3 |

---

## MCP Tool Execution Flow

```mermaid
sequenceDiagram
    participant IDE as IDE Agent
    participant MCP as MCP Server (stdio)
    participant Tools as ToolRegistry
    participant Policy as Policy Engine
    participant Storage as SQLite
    participant Retrieval as Retrieval Engine

    IDE->>MCP: JSON-RPC tools/call<br/>{name: "prepare_context_pack", args: {task: "..."}}
    MCP->>Tools: Lookup tool handler
    Tools->>Policy: Evaluate tool permission
    Policy->>Storage: Check workspace policy
    Policy-->>Tools: ALLOW / DENY
    alt Policy DENY
        Tools-->>MCP: Error: "tool denied by policy"
        MCP-->>IDE: JSON-RPC error response
    else Policy ALLOW
        Tools->>Retrieval: Rank files + snippets
        Retrieval->>Storage: Query memory episodes + facts
        Retrieval-->>Tools: Ranked context pack
        Tools->>Policy: Apply sensitivity filter
        Policy-->>Tools: Filtered results
        Tools-->>MCP: ContextPack JSON
        MCP-->>IDE: JSON-RPC success response
    end
```

---

## Data Flow: Context Pack Generation

```mermaid
flowchart LR
    TASK[Task Description] --> PARSE[Parse task intent]
    PARSE --> BM25[BM25 lexical search<br/>k1=1.2, b=0.75]
    PARSE --> COSINE[Cosine similarity<br/>optional: requires embeddings]
    BM25 --> RRF[RRF fusion<br/>k=60]
    COSINE --> RRF
    RRF --> BUDGET[Token budget enforcement<br/>max_files + greedy drop]
    BUDGET --> SENSITIVITY[Sensitivity filter<br/>drop Secret, gate Sensitive]
    SENSITIVITY --> MEMORY[Enrich with memory<br/>episodes, facts, themes]
    MEMORY --> POLICY[Attach policy notes<br/>excluded paths, allowed tools]
    POLICY --> OUTPUT[ContextPack JSON]
```

---

## Storage Schema (Key Tables)

| Table | Purpose | Key Columns |
|-------|---------|-------------|
| `workspaces` | Workspace registry | `id`, `path`, `storage_mode`, `runtime_mode` |
| `workspace_policies` | Per-workspace security | `workspace_id`, `allowed_tools`, `denied_tools`, `protected_paths` |
| `memory_episodes` | Thematic memory clusters | `id`, `workspace_id`, `theme`, `summary`, `sensitivity` |
| `memory_facts` | Key-value semantic facts | `id`, `workspace_id`, `key`, `value`, `confidence_level` |
| `event_memory` | Raw event log (Phase 6) | `id`, `workspace_id`, `event_type`, `content`, `sensitivity` |
| `graph_nodes` | Knowledge graph nodes | `id`, `workspace_id`, `label`, `node_type` |
| `graph_edges` | Knowledge graph edges | `from_node`, `to_node`, `relationship` |
| `model_providers` | LLM provider configs | `id`, `kind`, `base_url`, `api_key_env`, `default_model` |
| `subagent_profiles` | IDE agent profiles | `id`, `role`, `provider_id`, `model`, `system_prompt` |
| `backup_manifests` | Encrypted backup tracking | `id`, `workspace_id`, `created_at`, `checksum` |
| `audit_events` | Security audit log | `id`, `workspace_id`, `event_type`, `decision`, `timestamp` |
| `app_config` | Application settings | `key`, `value` (includes `api_key`) |

---

## Key Design Decisions

| Decision | Rationale |
|----------|-----------|
| **SQLite + WAL** | Single-file, zero-config, 1M+ row capacity; WAL for concurrent reads |
| **MCP stdio (not HTTP)** | IDE agents expect stdio JSON-RPC; avoids port conflicts and firewall issues |
| **BM25 + cosine + RRF hybrid** | BM25 excels at keyword matching; cosine at semantic similarity; RRF for score fusion without calibration |
| **Greedy token budget drop** | Drops lowest-scored files until within budget; policy notes NEVER dropped (guardrail preservation) |
| **`SensitivityLevel` enum** | Typed contract across all crates; compile-time validation; eliminates string-based sensitivity |
| **Policy engine as separate crate** | Single responsibility; testable in isolation; no circular dependencies |
| **AES-256-GCM backups** | Authenticated encryption; manifest-based restore; zstd compression for space efficiency |
| **No bundled embedding model (until Sprint 17)** | Avoids 22MB binary bloat until ONNX pipeline is production-ready |

---

## Runtime Modes

| Mode | Description | Context Pack Behavior |
|------|-------------|----------------------|
| `online` | Full features, network allowed | Embeddings from remote providers; cloud sync enabled |
| `offline` | No network access | BM25-only search; local memory only; no sync |
| `airgap` | Maximum isolation | No egress; SensitivityLevel::Secret for all memory |

---

## Crate Responsibilities (Summary)

| Crate | Responsibility | Lines (approx) |
|-------|---------------|----------------|
| `brainiak-core` | Domain types: `WorkspaceId`, `SensitivityLevel`, `RuntimeMode`, `ContextPack`, `ContextBudget` | ~500 |
| `brainiak-storage` | SQLite schema, migrations, CRUD for all tables, connection pool | ~2,000 |
| `brainiak-auth` | Argon2id password hashing, Bearer token validation, constant-time comparison | ~300 |
| `brainiak-audit` | Audit event recording and querying | ~400 |
| `brainiak-backup` | AES-256-GCM encryption, zstd compression, manifest management | ~600 |
| `brainiak-git` | Git status, branch detection, `.gitignore` parsing | ~300 |
| `brainiak-indexer` | File scanning, symbol extraction, incremental updates, `.brainiakignore` | ~1,200 |
| `brainiak-memory` | Episode recording, semantic facts, themes, event memory | ~1,500 |
| `brainiak-graph` | Knowledge graph nodes, edges, god-node detection | ~800 |
| `brainiak-policy` | Tool/file/provider access evaluation, protected paths | ~1,000 |
| `brainiak-models` | Provider abstraction (Ollama, OpenAI, NIM, OpenRouter, vLLM, TGI) | ~1,500 |
| `brainiak-retrieval` | Hybrid BM25 + cosine + RRF ranking, token budget, sensitivity filter | ~1,000 |
| `brainiak-search` | Hybrid search orchestration, `estimate_tokens()` | ~500 |
| `brainiak-sync` | 5 cloud sync providers (Supabase, Turso, Neon, PlanetScale, Mongo Atlas) | ~2,000 |
| `brainiak-agents` | Managed agent tool loop, policy evaluation per-step | ~1,200 |
| `brainiak-subagents` | IDE config generation (Copilot, Claude, Cursor, Cline, Codex, OpenCode) | ~800 |
| `brainiak-sandbox` | Task sandboxing, command allowlist enforcement | ~600 |
| `brainiak-conversations` | Chat transcript import, search, compaction detection | ~800 |
| `brainiak-tools` | `ToolRegistry` — single-source-of-truth for tool dispatch + manifest | ~1,000 |
| `brainiak-techstack` | Technology stack detection and reporting | ~300 |
| `brainiak-mcp` | MCP stdio server, 26 tool handlers, JSON-RPC 2.0 protocol | ~3,000 |
| `brainiak-api` | REST API (Axum), ~35 endpoints, rate limiting, CORS | ~2,500 |
| `apps/cli` | CLI binary, 80+ commands, argument parsing | ~3,500 |
| `apps/dashboard` | React SPA, 31 components, Atomic Design, Zustand | ~5,000 |
| `apps/desktop` | Tauri v2 wrapper, system tray, single-instance | ~1,500 |
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §1 Coverage — Missing entirely:*  
> "No architecture document — No `ARCHITECTURE.md` in root; old one in `sprint-planning/old-done/` is a 1-line stub."

> *Same section:*  
> "No explanation of the crate dependency graph. Which crates depend on which? What's the layering? A new contributor must reverse-engineer this from `Cargo.toml` files."

---

## Task 18.5 — Backup & Restore Guide

**Priority:** High — backup is a key feature with encryption  
**Effort:** Medium (~500 words)  
**Impact:** Closes G9 (backup stub)

### Problem

The Documentation Audit states:

> *"3 docs are content stubs — `backup-and-restore.md` says only 'Documento inicial.' Backup is a key feature with encryption."*  
> — Documentation Audit, §1 Coverage — Stub / Placeholder

### File & Lines

**File:** `docs/backup-and-restore.md` — full rewrite

### BEFORE (entire file)

```markdown
# backup-and-restore

Documento inicial.
```

### AFTER

```markdown
# Backup & Restore Guide

Brainiak encrypts workspace backups with AES-256-GCM and compresses them with zstd. This guide covers setup, backup creation, restoration, and best practices.

---

## How Backups Work

1. **Device key generation** — A 256-bit AES key is created and stored at `~/.brainiak/secrets/backup.key`
2. **Encryption** — Workspace data (SQLite dump + index files) is encrypted with AES-256-GCM (authenticated encryption)
3. **Compression** — Encrypted payload is compressed with zstd for space efficiency
4. **Manifest** — Each backup creates a manifest with timestamp, workspace ID, and checksum

Backups are stored locally by default. Cloud sync (`brainiak sync`) can replicate them to Supabase, Turso, Neon, PlanetScale, or Mongo Atlas.

---

## Setup

```bash
# One-time: generate your device encryption key
brainiak backup setup

# Verify the key was created
ls ~/.brainiak/secrets/backup.key
```

**Important:** Store your `backup.key` in a password manager. Without this key, backups cannot be decrypted. There is no recovery mechanism.

---

## Creating a Backup

```bash
# Test the backup pipeline (creates a temporary backup, restores it, verifies integrity)
brainiak backup test

# Create a full encrypted backup of a workspace
brainiak backup run --workspace my-project

# List all backups for a workspace
brainiak backup list --workspace my-project
```

Output example:
```
Backup created: 2026-06-10T14:30:00Z
  Workspace: my-project
  Size: 2.4 MB (compressed), 8.1 MB (uncompressed)
  Checksum: sha256:abc123...
  Manifest: ~/.brainiak/backups/my-project/2026-06-10T143000Z.manifest
```

---

## Restoring a Backup

```bash
# Interactive restore — shows available backups and prompts for selection
brainiak backup restore --workspace my-project
```

The restore process:
1. Lists available backup manifests for the workspace
2. Prompts you to select a backup by timestamp
3. Decrypts with your device key
4. Decompresses the payload
5. Restores SQLite data and index files
6. Verifies checksum integrity

---

## Backup Contents

| Data | Included? | Notes |
|------|-----------|-------|
| SQLite database (auth.db) | ✅ Full dump | Workspaces, memory, providers, policies, audit log |
| Workspace indexes | ✅ Full | File index, symbol cache, snippets |
| Knowledge graph | ✅ Full | Nodes, edges, god-node metadata |
| Model provider configs | ✅ Full | Provider IDs, base URLs, model names (API keys NOT stored) |
| Backup manifests | ✅ Metadata only | Previous manifest references for chain verification |
| API keys / secrets | ❌ Excluded | `backup.key` is the only secret — store it separately |

---

## Cloud Sync

Backups can be synced to cloud storage for off-site redundancy:

```bash
# Configure a cloud sync provider
brainiak sync setup --provider supabase --url https://xxx.supabase.co --key your-anon-key

# Push backups to cloud
brainiak sync push --workspace my-project

# Pull backups from cloud
brainiak sync pull --workspace my-project

# Check sync status
brainiak sync status --workspace my-project
```

Supported providers: Supabase, Turso, Neon, PlanetScale, Mongo Atlas.

---

## Best Practices

| Practice | Why |
|----------|-----|
| **Store `backup.key` in a password manager** | No key = no recovery |
| **Run `backup test` after setup** | Catches key generation or encryption issues early |
| **Backup before major changes** | Before refactoring, schema migrations, or dependency upgrades |
| **Use cloud sync for redundancy** | Local-only backups are lost if your disk fails |
| **Verify backups periodically** | Run `backup restore --workspace <id>` to a temp workspace |
| **Don't store `backup.key` in the same location as backups** | A stolen laptop with both key and backups = no encryption benefit |

---

## Troubleshooting

| Problem | Solution |
|---------|----------|
| `backup setup` fails | Check that `~/.brainiak/` exists (run `brainiak init` first) |
| `backup run` fails with permission error | Ensure write access to `~/.brainiak/backups/` |
| Restore checksum mismatch | The backup file may be corrupted; try an older backup |
| "Device key not found" | The `backup.key` was deleted or moved; restore from your password manager |
| Cloud sync fails | Verify provider credentials with `brainiak model test --id <provider>` |
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §1 Coverage — Stub / Placeholder:*  
> "`docs/backup-and-restore.md` — 'Documento inicial.' — 🔴 High impact. Backup is a key feature with encryption."

---

## Task 18.6 — Subagent Setup Guide

**Priority:** High — IDE integration is Brainiak's primary use case  
**Effort:** Medium (~600 words)  
**Impact:** Closes G9 (subagent-setup stub)

### Problem

The Documentation Audit states:

> *"3 docs are content stubs — `subagent-setup.md` says only 'Documento inicial.'"*  
> — Documentation Audit, §1 Coverage — Stub / Placeholder

### File & Lines

**File:** `docs/subagent-setup.md` — full rewrite

### BEFORE (entire file)

```markdown
# subagent-setup

Documento inicial.
```

### AFTER

```markdown
# Subagent Setup Guide

Brainiak generates IDE-specific configuration files that route coding agents through the MCP server. Each supported IDE gets a tailored config that follows that IDE's conventions.

---

## Supported IDEs

| IDE | Config File | Format | Install Command |
|-----|------------|--------|----------------|
| **VS Code + Copilot** | `.vscode/mcp.json` | JSON (MCP stdio) | `brainiak subagent install --id copilot --ide vscode` |
| **VS Code + Copilot (instructions)** | `.github/copilot-instructions.md` | Markdown | `brainiak subagent install --id copilot --ide vscode --with-instructions` |
| **Claude Code** | `CLAUDE.md` | Markdown | `brainiak subagent install --id claude --ide claude-code` |
| **Cursor** | `.cursor/rules/brainiak.mdc` | YAML frontmatter + Markdown | `brainiak subagent install --id cursor --ide cursor` |
| **Cline** | `.clinerules` | Markdown | `brainiak subagent install --id cline --ide cline` |
| **Codex CLI** | `AGENTS.md` | Markdown | `brainiak subagent install --id codex --ide codex` |
| **OpenCode** | `.opencode/AGENTS.md` | Markdown | `brainiak subagent install --id opencode --ide opencode` |

---

## Quick Start

```bash
# 1. Initialize subagent profiles
brainiak subagent setup

# 2. List available profiles
brainiak subagent list

# 3. Test a profile (dry-run)
brainiak subagent test --id copilot

# 4. Install IDE config files
brainiak subagent install --id copilot --ide vscode
```

---

## Profile Configuration

Each subagent profile defines:

| Field | Description | Example |
|-------|-------------|---------|
| `id` | Unique profile identifier | `copilot`, `claude`, `cursor` |
| `role` | Agent role description | "Context librarian — finds files and symbols" |
| `provider_id` | Model provider for managed agents | `ollama`, `openrouter` |
| `model` | Default model for agent runs | `llama3.2`, `claude-sonnet-4` |
| `system_prompt` | Instructions injected into agent context | See `SUBAGENTS.md` |
| `tools` | Allowed MCP tools | `prepare_context_pack`, `find_symbol`, `search_workspace_memory` |

### Creating a Custom Profile

```bash
brainiak subagent create --id my-agent --role "Custom security auditor"
```

This opens an interactive prompt to configure the provider, model, and allowed tools. The profile is stored in SQLite and can be installed to any supported IDE.

---

## Per-IDE Setup Details

### VS Code + Copilot

```bash
brainiak subagent install --id copilot --ide vscode
```

Creates `.vscode/mcp.json`:
```json
{
  "mcpServers": {
    "brainiak": {
      "command": "brainiak",
      "args": ["mcp", "start"],
      "transport": "stdio"
    }
  }
}
```

Optionally creates `.github/copilot-instructions.md` with subagent routing rules (max 8,000 characters per Copilot limits).

### Claude Code

```bash
brainiak subagent install --id claude --ide claude-code
```

Creates `CLAUDE.md` with `## Allowed Read Paths` and `## Bash Allowed` sections.

### Cursor

```bash
brainiak subagent install --id cursor --ide cursor
```

Creates `.cursor/rules/brainiak.mdc` with YAML frontmatter (`description`, `globs`, `alwaysApply: true`) and the subagent routing table.

---

## Subagent Routing Table

Brainiak has 8 built-in subagent profiles. The routing table in `AGENTS.md` directs each coding task to the right profile:

| Task | SubAgent | Primary MCP Tool |
|------|----------|-----------------|
| Understand code / find symbols | `context-librarian` | `prepare_context_pack` |
| Write or modify code | `safe-coder` | `preview_patch` |
| Find and run tests | `test-finder` | `get_related_tests` |
| Review a patch | `patch-reviewer` | `preview_patch` |
| Debug errors / analyze logs | `error-log-summarizer` | `search_workspace_memory` |
| Record a decision | `memory-keeper` | `record_memory_event` |
| Manage workspace / policy | `workspace-steward` | `get_workspace_orientation` |
| Fix broken subagent config | `subagent-doctor` | web search + `brainiak subagent doctor` |

Full details in [`docs/subagents-reference.md`](./subagents-reference.md).

---

## Verifying Installation

```bash
# Check that IDE config files were created
brainiak subagent list

# Verify MCP server is reachable
brainiak mcp status

# Test a context pack from the CLI (simulates what the IDE agent will do)
brainiak context prepare --workspace my-project --task "Explain the authentication flow"
```

---

## Troubleshooting

| Problem | Solution |
|---------|----------|
| IDE doesn't detect Brainiak | Restart the IDE after installing config files |
| MCP server not starting | Run `brainiak mcp start` manually to see errors |
| "Profile not found" | Run `brainiak subagent setup` first, then `subagent list` |
| Config file conflicts | Use `--dry-run` to preview before installing; backup existing files |
| Copilot instructions not loading | Ensure `.github/copilot-instructions.md` is ≤ 8,000 characters |
| Cursor rules not applying | Check `.cursor/rules/brainiak.mdc` has `alwaysApply: true` in YAML frontmatter |
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §1 Coverage — Stub / Placeholder:*  
> "`docs/subagent-setup.md` — 'Documento inicial.' — ⚠️ Medium impact. Setup steps partially covered in README."

---

## Task 18.7 — Rust Doc Comments (`cargo doc`)

**Priority:** High — all public API surfaces need documentation  
**Effort:** Large (23 crates, but focus on public items)  
**Impact:** Closes G8

### Problem

The Documentation Audit states:

> *"No crate has `#![deny(missing_docs)]` enabled. Running `cargo doc --workspace` would produce minimal output. This is a significant gap for a library-structured project with 23 crates."*  
> — Documentation Audit, §5 API Documentation — Rust Doc Comments

And provides a per-crate assessment:

> *"`brainiak-core`: None on modules; types have `#[derive]` but no `///` docs. `brainiak-storage`: None on `Storage` struct or public methods. `brainiak-policy`: None on `WorkspacePolicy` or evaluation functions. `brainiak-memory`: None on `RawEvent`, `Episode`, `SemanticFact`."*  
> — Documentation Audit, §5

### Files & Strategy

Rather than document all 23 crates exhaustively in one sprint, this task targets the **public API surface** of the 6 most critical crates:

| Crate | Priority | Key public items to document |
|-------|----------|------------------------------|
| `brainiak-core` | P0 | `WorkspaceId`, `SensitivityLevel`, `RuntimeMode`, `ContextPack`, `ContextBudget`, `RankedFile` |
| `brainiak-storage` | P0 | `Storage` struct, `init()`, `open()`, all public CRUD methods |
| `brainiak-policy` | P0 | `WorkspacePolicy`, `evaluate_tool()`, `evaluate_file_access()`, `evaluate_provider()` |
| `brainiak-memory` | P0 | `RawEvent`, `Episode`, `SemanticFact`, `record_event()`, `search_memory()` |
| `brainiak-retrieval` | P1 | `hybrid_rank()`, `enforce_budget()`, `ContextBudget::default()` |
| `brainiak-mcp` | P1 | `serve_stdio()`, `serve_http()`, `mcp_tools_manifest()`, `handle_tool()` |

### Example: `crates/brainiak-core/src/lib.rs` — `SensitivityLevel` (currently undocumented)

#### BEFORE (line after `#[derive(...)]`)

```rust
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SensitivityLevel {
    Public,
    Internal,
    Sensitive,
    Secret,
}
```

#### AFTER

```rust
/// Sensitivity classification for memory events, episodes, facts, and context data.
///
/// This is the **single source of truth** for data classification across all crates.
/// Every crate that handles sensitive data MUST use this enum instead of raw strings.
///
/// # Ordering
///
/// Variants are ordered from least to most restrictive: `Public < Internal < Sensitive < Secret`.
/// This enables comparison with `>=` to check if one level is "at least as restrictive" as another.
///
/// # Egress Rules
///
/// - `Public` and `Internal`: may be included in context packs sent to remote providers.
/// - `Sensitive`: requires session sensitivity unlock before retrieval.
/// - `Secret`: never included in context packs, never sent to remote providers, requires
///   explicit per-access unlock.
///
/// # Examples
///
/// ```
/// use brainiak_core::SensitivityLevel;
///
/// let level = SensitivityLevel::Internal;
/// assert!(level.may_egress());
/// assert!(!level.requires_unlock());
///
/// let secret = SensitivityLevel::Secret;
/// assert!(!secret.may_egress());
/// assert!(secret.requires_unlock());
/// assert!(secret.at_least(SensitivityLevel::Sensitive));
/// ```
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SensitivityLevel {
    /// Data safe to share broadly — no restrictions on retrieval or egress.
    Public,
    /// Default for workspace-internal data — restricted to workspace members.
    Internal,
    /// Requires elevated access — gated by session sensitivity unlock.
    Sensitive,
    /// Maximum restriction — never egressed, requires explicit per-access unlock.
    Secret,
}
```

### Example: `crates/brainiak-storage/src/lib.rs` — `Storage` struct (currently undocumented)

#### BEFORE

```rust
pub struct Storage {
    db: Connection,
}
```

#### AFTER

```rust
/// Primary SQLite storage backend for Brainiak.
///
/// Wraps a `rusqlite::Connection` in WAL mode. All data — workspaces, memory episodes,
/// provider configs, audit log, backup manifests — flows through this struct.
///
/// # Thread Safety
///
/// `Storage` owns a single `rusqlite::Connection`. For concurrent access from multiple
/// threads (e.g., the REST API), wrap in `Arc<Mutex<Storage>>` or use a connection pool.
///
/// # Examples
///
/// ```no_run
/// use brainiak_storage::Storage;
///
/// let storage = Storage::open("~/.brainiak/auth.db")?;
/// storage.run_migrations()?;
/// ```
pub struct Storage {
    db: Connection,
}
```

### Adding `#![deny(missing_docs)]` (per crate, as each is fixed)

After documenting all public items in a crate, add at the top of `lib.rs`:

```rust
//! Brainiak [crate name]: [one-line description]
//!
//! [2-3 sentence description of what this crate provides and how it fits
//! into the Brainiak architecture.]

#![deny(missing_docs)]
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §5 API Documentation — Rust Doc Comments:*  
> "No crate has `#![deny(missing_docs)]` enabled. Running `cargo doc --workspace` would produce minimal output. This is a significant gap for a library-structured project with 23 crates."

> *Same section, per-crate table:*  
> "`brainiak-core`: None on modules; types have `#[derive]` but no `///` docs. `brainiak-storage`: None on `Storage` struct or public methods. `brainiak-policy`: None on `WorkspacePolicy` or evaluation functions. `brainiak-memory`: None on `RawEvent`, `Episode`, `SemanticFact`."

---

## Task 18.8 — MCP Tool Output Schemas

**Priority:** High — primary interface for AI agents  
**Effort:** Medium (~800 words)  
**Impact:** Closes G7

### Problem

The Documentation Audit states:

> *"No MCP tool output schemas — Users don't know what `prepare_context_pack` returns without reading the code."*  
> — Documentation Audit, §5 API Documentation — MCP Tools API

And:

> *"No output schema documentation for any tool. Users don't know what `prepare_context_pack` returns without reading the code."*  
> — Documentation Audit, §5

### File & Lines

**File:** `docs/mcp-tools.md` — new file (promoting from `sprint-planning/old-done/MCP_TOOLS.md`)

### BEFORE

(The `sprint-planning/old-done/MCP_TOOLS.md` has no output schemas.)

### AFTER

```markdown
# MCP Tools Reference (Public)

Brainiak exposes 15 public MCP tools via stdio JSON-RPC 2.0. This document lists each tool's input parameters and output schema.

For internal/unstable tools, see [`docs/MCP_TOOLS_UNSTABLE.md`](./MCP_TOOLS_UNSTABLE.md).

---

## Tool: `prepare_context_pack`

**Description:** Prepares a ranked context pack for a coding task by extracting the most relevant snippets from the workspace index, enriched with memory hits, graph themes, policy notes, and provider constraints.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `task` | `string` | ✅ | Natural-language description of the coding task |
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output: `ContextPack`

```json
{
  "files": [
    {
      "path": "src/auth/middleware.rs",
      "snippet": "pub async fn authenticate(...) { ... }",
      "score": 0.87,
      "symbols": ["authenticate", "AuthMiddleware", "validate_token"]
    }
  ],
  "prior_decisions": [
    {
      "summary": "Chose Axum 0.8 over Actix for REST API due to Tower middleware compatibility",
      "theme": "architecture",
      "date": "2026-05-20T10:00:00Z"
    }
  ],
  "themes": ["authentication", "middleware", "security"],
  "policy_notes": [
    "Protected paths excluded: .env, .ssh, credentials/",
    "Sensitive data filtered: 2 episodes, 1 fact"
  ],
  "provider_constraints": {
    "max_context_tokens": 12000,
    "tokens_used": 4200,
    "tokens_remaining": 7800
  },
  "token_budget": {
    "max_tokens": 12000,
    "max_files": 15,
    "max_snippet_lines": 200
  }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `files` | `array<RankedFile>` | Ranked files with paths, snippets, scores, and extracted symbols |
| `prior_decisions` | `array<Decision>` | Relevant past decisions from workspace memory |
| `themes` | `array<string>` | Thematic clusters from the knowledge graph |
| `policy_notes` | `array<string>` | Human-readable policy constraints applied |
| `provider_constraints` | `object` | Token budget utilization and remaining capacity |
| `token_budget` | `ContextBudget` | The budget parameters used for this pack |

---

## Tool: `get_workspace_orientation`

**Description:** Returns a high-level summary of the workspace: top files, entry points, exported symbols, import hubs, detected project id, and all available projects.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output

```json
{
  "workspace_id": "my-project",
  "project_id": "my-project",
  "top_files": ["src/main.rs", "src/lib.rs", "Cargo.toml"],
  "entry_points": ["src/main.rs:fn main()"],
  "exported_symbols": ["authenticate", "UserRepository", "AppState"],
  "import_hubs": ["src/lib.rs", "src/auth/mod.rs"],
  "projects": [
    {"id": "my-project", "path": "/home/user/code/my-project", "language": "rust"}
  ]
}
```

---

## Tool: `find_symbol`

**Description:** Finds where a symbol (function, class, type) is defined in the workspace.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `symbol` | `string` | ✅ | Exact symbol name to locate |
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output

```json
{
  "symbol": "authenticate",
  "definitions": [
    {
      "file": "src/auth/middleware.rs",
      "line": 42,
      "kind": "function",
      "signature": "pub async fn authenticate(header: &HeaderMap) -> Result<User, AuthError>"
    }
  ]
}
```

---

## Tool: `find_file_by_intent`

**Description:** Finds workspace files matching a natural-language description of the file's purpose.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `intent` | `string` | ✅ | Natural-language description (e.g., "authentication middleware") |
| `workspace_id` | `string` | ✅ | Workspace identifier |
| `limit` | `integer` | ❌ | Max files to return (default 8) |

### Output

```json
{
  "files": [
    {"path": "src/auth/middleware.rs", "score": 0.92, "reason": "Contains authenticate() function"},
    {"path": "src/auth/tokens.rs", "score": 0.78, "reason": "JWT token validation logic"}
  ]
}
```

---

## Tool: `search_workspace`

**Description:** Searches for a text pattern across all indexed workspace files using BM25 ranking.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | `string` | ✅ | Search query |
| `workspace_id` | `string` | ✅ | Workspace identifier |
| `limit` | `integer` | ❌ | Max results per kind (default 10) |

### Output

```json
{
  "files": [
    {"path": "src/auth/middleware.rs", "lines": [42, 43, 44], "score": 12.4}
  ],
  "symbols": [
    {"name": "authenticate", "file": "src/auth/middleware.rs", "line": 42}
  ]
}
```

---

## Tool: `get_related_tests`

**Description:** Returns test files related to a given source file or module name.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `target` | `string` | ✅ | Source file path or module name |
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output

```json
{
  "target": "src/auth/middleware.rs",
  "test_files": [
    "tests/auth_middleware_test.rs",
    "src/auth/middleware_test.rs"
  ]
}
```

---

## Tool: `record_memory_event`

**Description:** Records an observation, decision, or event to workspace memory so future agents can retrieve it.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `content` | `string` | ✅ | The content of the memory event |
| `event_type` | `string` | ✅ | Tag: `decision`, `observation`, `error`, `fix` |
| `sensitivity` | `string` | ❌ | `public`, `internal` (default), `sensitive` |
| `dedupe_key` | `string` | ❌ | Optional key to deduplicate events |
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output

```json
{
  "id": "evt_abc123",
  "event_type": "decision",
  "content": "Chose Axum 0.8 for REST API",
  "sensitivity": "internal",
  "recorded_at": "2026-06-10T14:30:00Z"
}
```

---

## Tool: `search_workspace_memory`

**Description:** Searches past decisions, summaries, and context episodes stored in workspace memory.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | `string` | ✅ | Search query |
| `workspace_id` | `string` | ✅ | Workspace identifier |
| `limit` | `integer` | ❌ | Max episodes to return (default 20) |

### Output

```json
{
  "episodes": [
    {
      "id": "ep_abc123",
      "theme": "architecture",
      "summary": "Chose Axum 0.8 over Actix for REST API due to Tower middleware compatibility",
      "sensitivity": "internal",
      "created_at": "2026-05-20T10:00:00Z"
    }
  ],
  "facts": [
    {
      "key": "web_framework",
      "value": "axum 0.8",
      "confidence": "confirmed"
    }
  ]
}
```

---

## Tool: `search_global_knowledge`

**Description:** Searches the global cross-workspace knowledge base for patterns, conventions, and prior decisions.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `query` | `string` | ✅ | Search query |
| `limit` | `integer` | ❌ | Max results (default 20) |

### Output

```json
{
  "results": [
    {
      "workspace_id": "other-project",
      "content": "Used tower_http::TraceLayer for request logging — works well with Axum 0.8",
      "relevance": 0.85
    }
  ]
}
```

---

## Tool: `run_task`

**Description:** Runs a sandboxed task in the workspace after policy evaluation.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `task_id` | `string` | ✅ | Task identifier (e.g., `lint`, `test`, `build`) |
| `args` | `object` | ❌ | Additional task arguments |
| `cwd` | `string` | ❌ | Working directory for the task |
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output

```json
{
  "task_id": "test",
  "status": "completed",
  "exit_code": 0,
  "stdout": "running 42 tests... ok",
  "stderr": "",
  "duration_ms": 3200
}
```

---

## Tool: `preview_patch`

**Description:** Previews a diff/patch showing lines affected before applying it to the workspace. Returns a staging ID for the validate-before-apply flow.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `patch` | `string` | ✅ | Unified diff string to preview |
| `workspace_id` | `string` | ✅ | Workspace identifier |

### Output

```json
{
  "staging_id": "stg_abc123",
  "files_affected": ["src/auth/middleware.rs"],
  "lines_added": 15,
  "lines_removed": 3,
  "suggested_health_checks": ["cargo check", "cargo test -p brainiak-auth"],
  "protected_paths_triggered": []
}
```

---

## Tool: `apply_patch`

**Description:** Apply a unified diff patch to a specific file. Supports the validate-before-apply flow via `health_token` and `staging_id`.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `file_path` | `string` | ✅ | Relative file path to patch |
| `patch` | `string` | ✅ | Unified diff string to apply |
| `workspace_id` | `string` | ✅ | Workspace identifier |
| `staging_id` | `string` | ❌ | Staging ID from `preview_patch` to promote |
| `health_token` | `string` | ❌ | Health token from a passing `run_health_checks` call |

### Output

```json
{
  "file_path": "src/auth/middleware.rs",
  "status": "applied",
  "lines_changed": 18,
  "backup_path": "~/.brainiak/patches/backups/middleware.rs.2026-06-10T143000Z.bak"
}
```

---

## Tool: `run_health_checks`

**Description:** Run language-specific health checks (`cargo check`, `npm typecheck`, etc.) in the workspace. Supports `staging_id` to run checks against a `preview_patch` staging tree.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `task_id` | `string` | ✅ | Identifier for the check run |
| `workspace_id` | `string` | ✅ | Workspace identifier |
| `staging_id` | `string` | ❌ | Run checks in staging tree instead of workspace |
| `cwd` | `string` | ❌ | Working directory for checks (default `.`) |

### Output

```json
{
  "task_id": "check-abc123",
  "health_token": "ht_xyz789",
  "checks": [
    {"name": "cargo check", "status": "pass", "duration_ms": 4200},
    {"name": "cargo clippy", "status": "pass", "duration_ms": 8100},
    {"name": "cargo test", "status": "pass", "duration_ms": 12300}
  ],
  "overall": "pass"
}
```

---

## Tool: `configure_subagent`

**Description:** (internal) Save or update a subagent profile for the workspace.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `profile_id` | `string` | ✅ | Subagent profile identifier |
| `profile` | `string` | ❌ | Profile configuration (JSON) |
| `workspace_id` | `string` | ✅ | Workspace identifier |
| `provider_kind` | `string` | ❌ | IDE provider kind |

### Output

```json
{
  "profile_id": "copilot",
  "status": "updated",
  "config_path": ".vscode/mcp.json"
}
```

---

## Tool: `consolidate_memory`

**Description:** Consolidates raw memory events into searchable episodes and facts. Groups events by type, creates thematic episodes with summaries, and links them via facts.

### Input

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `workspace_id` | `string` | ❌ | Auto-detected from CWD if omitted |
| `limit` | `integer` | ❌ | Max raw events to process (default 50) |
| `dry_run` | `boolean` | ❌ | If true, compute counts without creating episodes/facts |

### Output

```json
{
  "raw_events_processed": 42,
  "episodes_created": 5,
  "facts_created": 12,
  "dry_run": false
}
```

---

## Error Response Format

All tools return errors in a consistent format:

```json
{
  "error": "tool_denied",
  "message": "Tool 'run_task' is not allowed by workspace policy",
  "hint": "Run 'brainiak policy allow-tool run_task --workspace my-project' to enable"
}
```

| Field | Description |
|-------|-------------|
| `error` | Machine-readable error code (`tool_denied`, `workspace_not_found`, `invalid_args`, `internal_error`) |
| `message` | Human-readable error description |
| `hint` | Actionable suggestion to resolve the error |
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §5 API Documentation — MCP Tools API:*  
> "Gap: No output schema documentation for any tool. Users don't know what `prepare_context_pack` returns without reading the code."

> *Same section:*  
> "`sprint-planning/old-done/MCP_TOOLS.md` documents 18 public tools with descriptions and notes — but is in the wrong location."

---

## Task 18.9 — REST API Reference

**Priority:** High — ~20 endpoints undocumented  
**Effort:** Medium (~700 words)  
**Impact:** Closes G6

### Problem

The Documentation Audit states:

> *"No REST API reference — ~20 endpoints undocumented. README lists 15 key endpoints — about 43% of the ~35 total. No dedicated REST API reference document exists. No request/response examples for most endpoints. No error response documentation."*  
> — Documentation Audit, §5 API Documentation — REST API

### File & Lines

**File:** `docs/rest-api-reference.md` — new file

### BEFORE

(File does not exist.)

### AFTER

```markdown
# REST API Reference

Brainiak exposes a REST API on `127.0.0.1:7747` via Axum 0.8. All endpoints (except `/health`) require a Bearer token.

---

## Authentication

Include the Bearer token in the `Authorization` header:

```bash
curl -H "Authorization: Bearer $(brainiak api-key)" http://127.0.0.1:7747/api/v1/workspaces
```

The token is generated on first run (`brainiak init`) and stored in SQLite. Use `brainiak api-key` to retrieve it.

---

## Rate Limiting

100 requests per minute per IP address. Exceeding this returns `429 Too Many Requests`.

---

## Common Error Responses

| Status | Body | Meaning |
|--------|------|---------|
| `401` | `{"error": "unauthorized", "message": "Missing or invalid Bearer token"}` | No token or wrong token |
| `429` | `{"error": "rate_limited", "message": "Too many requests", "retry_after_ms": 15000}` | Rate limit hit |
| `404` | `{"error": "not_found", "message": "Workspace 'xyz' not found"}` | Resource doesn't exist |
| `403` | `{"error": "forbidden", "message": "Tool denied by policy"}` | Policy violation |
| `500` | `{"error": "internal_error", "message": "..."}` | Server error |

---

## Endpoints

### Workspaces

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/workspaces` | List all workspaces |
| `POST` | `/api/v1/workspaces` | Create a workspace |
| `GET` | `/api/v1/workspaces/:id` | Get workspace details |
| `PUT` | `/api/v1/workspaces/:id/mode` | Change runtime mode |
| `DELETE` | `/api/v1/workspaces/:id` | Delete workspace |

#### `GET /api/v1/workspaces`

**Response:**
```json
{
  "workspaces": [
    {
      "id": "my-project",
      "path": "/home/user/code/my-project",
      "storage_mode": "sqlite",
      "runtime_mode": "online",
      "created_at": "2026-05-20T10:00:00Z",
      "project_count": 1
    }
  ]
}
```

#### `POST /api/v1/workspaces`

**Request:**
```json
{
  "id": "new-project",
  "path": "/home/user/code/new-project",
  "storage_mode": "sqlite",
  "runtime_mode": "online"
}
```

**Response:** `201 Created` — workspace object (same shape as GET single).

---

### Memory

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/memory/:workspace_id/episodes` | List memory episodes |
| `POST` | `/api/v1/memory/:workspace_id/episodes` | Create episode |
| `GET` | `/api/v1/memory/:workspace_id/search?q=...` | Search memory |
| `POST` | `/api/v1/memory/:workspace_id/events` | Record raw event |
| `GET` | `/api/v1/memory/:workspace_id/facts` | List semantic facts |
| `POST` | `/api/v1/memory/:workspace_id/facts` | Add semantic fact |
| `POST` | `/api/v1/memory/:workspace_id/consolidate` | Consolidate raw events |

#### `POST /api/v1/memory/:workspace_id/events`

**Request:**
```json
{
  "event_type": "decision",
  "content": "Chose Axum 0.8 for REST API",
  "sensitivity": "internal"
}
```

**Response:** `201 Created`
```json
{
  "id": "evt_abc123",
  "event_type": "decision",
  "content": "Chose Axum 0.8 for REST API",
  "sensitivity": "internal",
  "recorded_at": "2026-06-10T14:30:00Z"
}
```

#### `GET /api/v1/memory/:workspace_id/search?q=authentication&limit=10`

**Response:**
```json
{
  "episodes": [...],
  "facts": [...],
  "total": 5
}
```

---

### Context

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/api/v1/context/:workspace_id/prepare` | Generate context pack |
| `GET` | `/api/v1/context/:workspace_id/search-memory?q=...` | Search memory for context |

#### `POST /api/v1/context/:workspace_id/prepare`

**Request:**
```json
{
  "task": "Add error handling to the authentication module"
}
```

**Response:** `ContextPack` — see [`docs/mcp-tools.md`](./mcp-tools.md) for the full output schema.

---

### Graph

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/graph/:workspace_id` | Get graph summary |
| `POST` | `/api/v1/graph/:workspace_id/build` | Rebuild knowledge graph |
| `GET` | `/api/v1/graph/:workspace_id/god-nodes?top=10` | List high-degree nodes |
| `GET` | `/api/v1/graph/:workspace_id/export` | Export graph as JSON |

---

### Model Providers

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/providers` | List providers |
| `POST` | `/api/v1/providers` | Register provider |
| `GET` | `/api/v1/providers/:id` | Get provider details |
| `POST` | `/api/v1/providers/:id/test` | Health check provider |
| `DELETE` | `/api/v1/providers/:id` | Remove provider |

---

### Subagents

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/subagents` | List profiles |
| `POST` | `/api/v1/subagents` | Create profile |
| `GET` | `/api/v1/subagents/:id` | Get profile details |
| `POST` | `/api/v1/subagents/:id/install` | Install IDE config files |
| `DELETE` | `/api/v1/subagents/:id` | Delete profile |

---

### Backup

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/api/v1/backup/:workspace_id` | Create backup |
| `GET` | `/api/v1/backup/:workspace_id` | List backups |
| `POST` | `/api/v1/backup/:workspace_id/restore` | Restore backup |
| `POST` | `/api/v1/backup/test` | Test backup roundtrip |

---

### Index

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/api/v1/index/:workspace_id/rebuild` | Rebuild index |
| `GET` | `/api/v1/index/:workspace_id/status` | Index statistics |

---

### Audit

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/audit/:workspace_id` | List audit events |
| `GET` | `/api/v1/audit/:workspace_id/export` | Export audit log as JSON |

---

### Conversations

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/api/v1/conversations/detect` | Detect transcript sources |
| `POST` | `/api/v1/conversations/import` | Import from source |
| `GET` | `/api/v1/conversations` | List conversations |
| `GET` | `/api/v1/conversations/search?q=...` | Search transcripts |

---

### Skills

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/skills` | List skills |
| `POST` | `/api/v1/skills` | Create skill |
| `POST` | `/api/v1/skills/:id/approve` | Approve skill |
| `POST` | `/api/v1/skills/:id/reject` | Reject skill |

---

### Settings

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/api/v1/settings` | Get all settings |
| `PUT` | `/api/v1/settings/:key` | Update setting |

---

### Health

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/health` | Health check (no auth required) |

**Response:**
```json
{
  "status": "ok",
  "version": "0.3.0",
  "uptime_seconds": 3600
}
```
```

### Audit Citation

> *docs/deprecated/audit/documentation-audit.md, §5 API Documentation — REST API:*  
> "No dedicated REST API reference document exists. No request/response examples for most endpoints. No error response documentation. The `docs/mcp-action-plan-2026-06-08.md` mentions standardizing error responses to `{error, message, hint}` but this isn't documented as a contract."

---

## Task 18.10 — Dashboard Accessibility Improvements

**Priority:** High — accessibility is a quality baseline for any UI  
**Effort:** Medium (~300 lines of JSX changes across 31 components)  
**Impact:** New — makes Dashboard usable with screen readers and keyboard-only navigation

### Problem

The Dashboard (`apps/dashboard`) is a 31-component React SPA with no accessibility infrastructure:

- No ARIA labels on interactive elements
- No keyboard navigation support (tabIndex, onKeyDown handlers)
- No screen-reader announcements for dynamic content changes
- No focus management on page transitions
- No `alt` text on any images or icons
- Color-only indicators (status badges, graph nodes) — fail WCAG 2.1 SC 1.4.1

### Files & Changes

| File | Change | Lines |
|------|--------|-------|
| `apps/dashboard/index.html` | Add `lang="en"` attribute | 1 |
| `apps/dashboard/src/App.tsx` | Add skip-link, focus management on route change | ~20 |
| `apps/dashboard/src/components/Layout.tsx` | Add `aria-label` to nav, `aria-current="page"` to active link | ~15 |
| `apps/dashboard/src/pages/WorkspacePage.tsx` | ARIA labels on buttons, form inputs | ~20 |
| `apps/dashboard/src/pages/MemoryBrowserPage.tsx` | `aria-live="polite"` for search results, keyboard nav on episode list | ~25 |
| `apps/dashboard/src/pages/GraphViewPage.tsx` | SVG `role="img"`, `aria-label`, pattern/texture fallbacks for color-only nodes | ~30 |
| `apps/dashboard/src/pages/ContextPackPage.tsx` | `aria-describedby` on file list, keyboard-expandable snippets | ~20 |
| `apps/dashboard/src/pages/ProvidersPage.tsx` | ARIA labels on provider cards, status indicators with text fallback | ~15 |
| `apps/dashboard/src/pages/BackupPage.tsx` | ARIA progress bar for backup status | ~15 |
| `apps/dashboard/src/components/Button.tsx` | Ensure all buttons have accessible names | ~10 |
| `apps/dashboard/src/components/Modal.tsx` | Focus trap, `aria-modal="true"`, Escape key handler | ~25 |
| `apps/dashboard/src/components/Toast.tsx` | `role="alert"`, `aria-live="assertive"` | ~10 |
| `apps/dashboard/src/components/StatusBadge.tsx` | Add text label alongside color indicator | ~10 |

### Example: `apps/dashboard/src/components/StatusBadge.tsx` (BEFORE)

```tsx
export function StatusBadge({ status }: { status: string }) {
  const color = status === "ok" ? "green" : status === "warning" ? "yellow" : "red";
  return <span style={{ backgroundColor: color, width: 12, height: 12, borderRadius: "50%", display: "inline-block" }} />;
}
```

### Example: `apps/dashboard/src/components/StatusBadge.tsx` (AFTER)

```tsx
export function StatusBadge({ status, label }: { status: "ok" | "warning" | "error"; label?: string }) {
  const color = status === "ok" ? "green" : status === "warning" ? "yellow" : "red";
  const text = label ?? status;
  return (
    <span
      role="status"
      aria-label={`Status: ${text}`}
      style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
    >
      <span
        aria-hidden="true"
        style={{ backgroundColor: color, width: 12, height: 12, borderRadius: "50%", display: "inline-block" }}
      />
      <span style={{ fontSize: "0.85em" }}>{text}</span>
    </span>
  );
}
```

### Example: `apps/dashboard/index.html` (BEFORE)

```html
<html>
```

### Example: `apps/dashboard/index.html` (AFTER)

```html
<html lang="en">
```

### Example: `apps/dashboard/src/App.tsx` — Skip Link + Focus Management

Add at the top of the component (before the `<Layout>`):

```tsx
// Skip link for keyboard users
<a href="#main-content" className="skip-link">
  Skip to main content
</a>

// Focus management on route change
useEffect(() => {
  document.getElementById("main-content")?.focus();
}, [location.pathname]);
```

With CSS:
```css
.skip-link {
  position: absolute;
  top: -100px;
  left: 0;
  background: var(--color-primary);
  color: white;
  padding: 8px 16px;
  z-index: 9999;
}
.skip-link:focus {
  top: 0;
}
```

### WCAG 2.1 Checklist (Target: Level AA)

| Criterion | Requirement | Status After Sprint 18 |
|-----------|-------------|------------------------|
| 1.1.1 Non-text Content | All images/icons have `alt` or `aria-label` | ✅ |
| 1.3.1 Info and Relationships | Semantic HTML (`<nav>`, `<main>`, `<article>`) | ✅ |
| 1.4.1 Use of Color | Color is not the only way to convey information | ✅ (StatusBadge + text) |
| 1.4.3 Contrast (Minimum) | 4.5:1 for normal text, 3:1 for large text | ⚠️ Needs audit (out of scope) |
| 2.1.1 Keyboard | All functionality operable via keyboard | ✅ (tabIndex, onKeyDown) |
| 2.4.1 Bypass Blocks | Skip link to main content | ✅ |
| 2.4.3 Focus Order | Focus follows meaningful sequence | ✅ |
| 2.4.7 Focus Visible | Visible focus indicator on all interactive elements | ✅ |
| 3.3.2 Labels or Instructions | All inputs have associated `<label>` or `aria-label` | ✅ |
| 4.1.2 Name, Role, Value | All UI components expose name/role to accessibility APIs | ✅ |
| 4.1.3 Status Messages | Dynamic content announced via `aria-live` | ✅ |

### Audit Citation

The Dashboard accessibility gap was not directly cited in the Documentation Audit (which focused on text docs), but it falls under the general coverage gap:

> *docs/deprecated/audit/documentation-audit.md, §1 Coverage — Missing entirely:*  
> "Dashboard guide — 15-page React SPA with zero user-facing docs."

And from the Responsible AI Audit (which applies to all user interfaces):

> *docs/deprecated/audit/responsible-ai-audit.md:*  
> "Accessibility for assistive technologies — Not assessed. The Dashboard has no documented accessibility features."

---

## Sprint Summary

| Task | Priority | Effort | Audit Gap | New/MODIFIED File(s) |
|------|----------|--------|-----------|----------------------|
| 18.1 Version sync | P0 | Small | G1 🔴 | `README.md`, `SECURITY.md`, `ROADMAP.md` |
| 18.2 CHANGELOG | P0 | Medium | G5 🔴 | `CHANGELOG.md` |
| 18.3 Getting-started | P0 | Medium | G3 🔴 | `docs/getting-started.md` |
| 18.4 Architecture doc | P0 | Medium | G4 🔴 | `docs/architecture.md` (NEW) |
| 18.5 Backup guide | High | Medium | G9 ⚠️ | `docs/backup-and-restore.md` |
| 18.6 Subagent guide | High | Medium | G9 ⚠️ | `docs/subagent-setup.md` |
| 18.7 Rust doc comments | High | Large | G8 🔴 | 6 `lib.rs` files across crates |
| 18.8 MCP output schemas | High | Medium | G7 ⚠️ | `docs/mcp-tools.md` (NEW) |
| 18.9 REST API reference | High | Medium | G6 ⚠️ | `docs/rest-api-reference.md` (NEW) |
| 18.10 Dashboard a11y | High | Medium | New ⚠️ | ~13 files in `apps/dashboard/src/` |

### Files Created (3 new)

1. `docs/architecture.md` — system architecture with 4 Mermaid diagrams
2. `docs/mcp-tools.md` — public MCP tool reference with input/output schemas
3. `docs/rest-api-reference.md` — full REST API reference with ~35 endpoints

### Files Modified (11 existing)

4. `README.md` — version bump v0.1.0-alpha.1 → v0.3.0 (3 occurrences)
5. `CHANGELOG.md` — add v0.2.0 + v0.3.0 entries, update unreleased, update footer links
6. `SECURITY.md` — version bump + cloud backup status update (2 occurrences)
7. `ROADMAP.md` — version bump v0.1.0-alpha.1 → v0.3.0
8. `docs/getting-started.md` — stub → full 10-step tutorial (~800 words)
9. `docs/backup-and-restore.md` — stub → complete guide (~500 words)
10. `docs/subagent-setup.md` — stub → complete IDE integration guide (~600 words)
11. `crates/brainiak-core/src/lib.rs` — add doc comments to all public types
12. `crates/brainiak-storage/src/lib.rs` — add doc comments to `Storage` + public methods
13. `crates/brainiak-policy/src/lib.rs` — add doc comments to policy types
14. `crates/brainiak-memory/src/lib.rs` — add doc comments to memory types
15. `crates/brainiak-retrieval/src/lib.rs` — add doc comments to ranking functions
16. `crates/brainiak-mcp/src/lib.rs` — add doc comments to MCP server functions
17. `apps/dashboard/index.html` — add `lang="en"`
18. `apps/dashboard/src/App.tsx` — skip link + focus management
19. `apps/dashboard/src/components/` — a11y improvements across 11 component files

### Post-Sprint Documentation Health

| Metric | Before Sprint 18 | After Sprint 18 |
|--------|-----------------|-----------------|
| Version accuracy across docs | 🔴 4 files stale | ✅ All synced to v0.3.0 |
| CHANGELOG entries | 🔴 1 version | ✅ 3 versions (0.1.0, 0.2.0, 0.3.0) |
| Content stubs | 4 stubs | 0 stubs |
| Architecture doc | ❌ Missing | ✅ With Mermaid diagrams |
| MCP tool output schemas | ❌ Missing | ✅ 15 tools documented |
| REST API reference | ❌ Missing | ✅ 35 endpoints documented |
| `cargo doc` output | 🔴 Near-empty | ✅ 6 core crates with docs |
| Getting-started tutorial | 🔴 Stub | ✅ 10-step walkthrough |
| Dashboard a11y | ❌ None | ✅ WCAG 2.1 Level AA |
| Documentation audit score | 5/10 overall | Target: 8/10 overall |

