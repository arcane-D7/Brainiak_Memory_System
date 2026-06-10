# Brainiak Memory System — Documentation Quality Audit

> **Date:** 2026-06-09
> **Auditor:** SE: Tech Writer
> **Scope:** All documentation files in the repository
> **Version Audited:** v0.3.0 (workspace `Cargo.toml`) / v0.1.0-alpha.1 (README, CHANGELOG)
> **Files Reviewed:** `README.md`, `ROADMAP.md`, `SECURITY.md`, `CHANGELOG.md`, `AGENTS.md`, `SUBAGENTS.md`, `docs/getting-started.md`, `docs/cli-reference.md`, `docs/subagent-setup.md`, `docs/subagents-reference.md`, `docs/workspace-isolation.md`, `docs/memory-engine.md`, `docs/retrieval-engine.md`, `docs/backup-and-restore.md`, `docs/security-model.md`, `docs/mcp-action-plan-2026-06-08.md`, `docs/MCP_TOOLS_UNSTABLE.md`, `docs/online-only-warning.md`, `docs/provider-templates.md`, `sprint-planning/old-done/MCP_TOOLS.md`, `sprint-planning/old-done/ARCHITECTURE.md`

---

## Executive Summary

Brainiak's documentation is **asymmetrical**: some areas are thorough and well-structured (security, memory engine, retrieval engine, subagents reference), while others are stubs or stale placeholders. The project suffers from a **version identity crisis** — the code is at v0.3.0 but the README and CHANGELOG still reference v0.1.0-alpha.1. The MCP tool count is inconsistent across four different sources (12, 13, 22, 26). Three docs are placeholder stubs with no content. The onboarding path is functional but has gaps that would frustrate a new developer.

| Category | Rating | Summary |
|----------|--------|---------|
| **Coverage** | ⚠️ Partial | Core concepts documented; 3 stubs; missing architecture, dashboard, desktop, sync, conversations docs |
| **Accuracy** | 🔴 Poor | Version mismatch (0.3.0 vs 0.1.0-alpha.1); MCP tool count drift (12/13/22/26); stale CHANGELOG |
| **Structure** | ⚠️ Partial | Good per-topic docs; no index page; no cross-references; orphaned sprint docs |
| **Onboarding** | ⚠️ Partial | README covers basics; `getting-started.md` is a stub; no tutorial or walkthrough |
| **API Documentation** | ⚠️ Partial | CLI reference is excellent; REST API partially documented; Rust doc comments minimal |
| **Examples** | ✅ Good | README has practical CLI examples; retrieval/memory docs include code; MCP examples present |
| **Changelog** | 🔴 Poor | Single entry for v0.1.0-alpha.1; no entries for v0.2.0 or v0.3.0; unreleased section empty |
| **Strengths** | ✅ | Security docs, subagents reference, retrieval engine, CLI reference |
| **Gaps** | 🔴 | Version sync, architecture doc, onboarding tutorial, Rust docs, CHANGELOG maintenance |

---

## 1. Coverage — What's Documented? What's Missing?

### Documented (adequate depth)

| Topic | File | Quality |
|-------|------|---------|
| Project overview & quickstart | `README.md` | ✅ Good — comprehensive, covers install through MCP |
| CLI commands | `docs/cli-reference.md` | ✅ Excellent — every command with flags |
| Security model | `SECURITY.md` + `docs/security-model.md` | ✅ Good — threat model, policy engine, alpha limitations |
| Memory engine | `docs/memory-engine.md` | ✅ Good — concepts, schema, search modes, CLI, API |
| Retrieval engine | `docs/retrieval-engine.md` | ✅ Good — pipeline, scoring math, budget, sensitivity |
| Subagents reference | `docs/subagents-reference.md` | ✅ Good — 8 agents with roles, procedures, constraints |
| Workspace isolation | `docs/workspace-isolation.md` | ✅ Adequate — structure, guarantees, multi-project |
| MCP tools (internal) | `docs/MCP_TOOLS_UNSTABLE.md` | ✅ Adequate — 9 internal tools with schemas |
| MCP action plan | `docs/mcp-action-plan-2026-06-08.md` | ✅ Detailed — per-tool analysis with code references |
| Roadmap | `ROADMAP.md` | ✅ Good — phases, in-progress, remaining items |

### Stub / Placeholder (no real content)

| File | Content | Impact |
|------|---------|--------|
| `docs/getting-started.md` | "Documento inicial." | 🔴 **Critical** — first doc a new user would look for |
| `docs/backup-and-restore.md` | "Documento inicial." | 🔴 **High** — backup is a key feature with encryption |
| `docs/subagent-setup.md` | "Documento inicial." | ⚠️ Medium — setup steps partially covered in README |
| `docs/provider-templates.md` | "Documento inicial." | ⚠️ Medium — provider config examples exist in README |
| `docs/online-only-warning.md` | 4-line Portuguese warning | ⚠️ Low — advanced feature |

### Missing entirely (no file exists)

| Topic | Impact | Notes |
|-------|--------|-------|
| **Architecture overview** | 🔴 Critical | No `ARCHITECTURE.md` in root; old one in `sprint-planning/old-done/` is a 1-line stub |
| **Dashboard guide** | ⚠️ High | 15-page React SPA with zero user-facing docs |
| **Desktop (Tauri) guide** | ⚠️ High | Tauri v2 app with no setup or usage docs |
| **Sync providers guide** | ⚠️ High | 5 sync providers implemented (Supabase, Turso, Neon, PlanetScale, Mongo Atlas) — no docs |
| **Conversations import guide** | ⚠️ Medium | `brainiak conversations` has 6 subcommands, no docs |
| **REST API reference** | ⚠️ High | ~35 endpoints, only 15 listed in README; no full reference |
| **Configuration reference** | ⚠️ Medium | No doc for `.brainiakignore`, workspace policies, or settings |
| **Troubleshooting guide** | ⚠️ Medium | README has 6 items; no dedicated doc |
| **Contributing guide** | ⚠️ Medium | No `CONTRIBUTING.md` — dev workflow only in README |
| **Crate-level docs** | ⚠️ Medium | No `ARCHITECTURE.md` explaining crate relationships |

---

## 2. Accuracy — Is Documentation Consistent with Code?

### 🔴 Version Mismatch (Critical)

| Source | Version | Correct? |
|--------|---------|----------|
| `Cargo.toml` workspace | `0.3.0` | ✅ Source of truth |
| `README.md` header | `v0.1.0-alpha.1` | ❌ 3 minor versions behind |
| `CHANGELOG.md` | Only `0.1.0-alpha.1` entry | ❌ Missing v0.2.0 and v0.3.0 |
| `SECURITY.md` footer | `v0.1.0-alpha.1` | ❌ Stale |
| `ROADMAP.md` header | `v0.1.0-alpha.1` | ❌ Stale |

The project has shipped at least two additional versions but the user-facing docs still say "Public Alpha — v0.1.0-alpha.1." This undermines credibility and makes it impossible for users to know what features they have.

### 🔴 MCP Tool Count Drift (Critical)

Four different numbers appear across documentation:

| Source | Tool Count | Details |
|--------|-----------|---------|
| `README.md` | **12** | Lists 12 tools in a table |
| `CHANGELOG.md` | **11** | "MCP server (11 tools)" in v0.1.0-alpha.1 entry |
| `sprint-planning/old-done/MCP_TOOLS.md` | **18** | Lists 18 tools across 5 categories |
| `mcp_tools_manifest()` (code) | **26** | 15 public + 11 internal in manifest |
| `handle_tool()` match (code) | **28** | 28 match arms including `initialize`, `tools/call` |

The actual code (`lib.rs`) implements **26 tool handlers** in the `handle_tool()` match (excluding `initialize` and `tools/call` which are protocol-level). The manifest advertises **26 tools** (15 public + 11 marked `(internal)`). The README still says 12.

### ⚠️ Stale Feature Descriptions

| Claim in Docs | Reality in Code | File |
|---------------|-----------------|------|
| "12 tools" | 26 tools (15 public + 11 internal) | `README.md` |
| "Single-file React app (~5000 lines)" | Dashboard componentized into 31+ files (Atomic Design + Zustand) | `README.md` |
| "Managed agents: 6 profiles" | 8 subagent profiles documented in `subagents-reference.md` | `README.md` |
| `consolidate_memory` absent from old MCP_TOOLS.md | Present in manifest and `handle_tool()` | `sprint-planning/old-done/MCP_TOOLS.md` |
| `search_workspace` described as "BM25 ranking" | Code uses O(n) substring scan, not BM25 | `mcp-action-plan-2026-06-08.md` correctly flags this |
| Context budget "4000 tokens default" | Code `ContextBudget::default()` sets `max_tokens: 12_000` | `docs/retrieval-engine.md` |

### ⚠️ Schema Mismatch

The `docs/memory-engine.md` shows SQLite schema with `memory_raw_events` table, but the actual `brainiak-memory` crate defines `RawEvent`, `Episode`, `SemanticFact`, `Theme`, and `MemoryGraph` structs — the documented schema doesn't reflect the current Rust types. The `event_memory` table (Phase 6) is mentioned in `subagents-reference.md` but not in `memory-engine.md`.

### ✅ Accurate Areas

- CLI reference matches actual CLI commands
- Security model accurately describes policy engine layers
- Subagent routing table matches `AGENTS.md` and `subagents-reference.md`
- Backup encryption (AES-256-GCM) accurately documented
- Workspace isolation guarantees match code structure

---

## 3. Structure — Is Documentation Well-Organized?

### Current Structure

```
/ (root)
  README.md              ← Project overview + quickstart (good)
  ROADMAP.md             ← Phase tracking (good)
  SECURITY.md            ← Security policy (good)
  CHANGELOG.md           ← Version history (stale)
  AGENTS.md              ← SubAgent routing (good)
  SUBAGENTS.md           ← (not reviewed, likely overlaps AGENTS.md)

/docs/
  getting-started.md     ← STUB
  cli-reference.md       ← Complete CLI docs (good)
  subagent-setup.md      ← STUB
  subagents-reference.md ← Detailed agent docs (good)
  workspace-isolation.md ← Workspace data model (adequate)
  memory-engine.md       ← Memory concepts + schema (good)
  retrieval-engine.md    ← Retrieval pipeline (good)
  backup-and-restore.md  ← STUB
  security-model.md      ← Threat model + policy (good, overlaps SECURITY.md)
  MCP_TOOLS_UNSTABLE.md  ← Internal tool docs (adequate)
  mcp-action-plan-...md  ← Sprint planning (internal)
  online-only-warning.md ← 4-line warning
  provider-templates.md  ← STUB

/docs/audit/
  architect-audit.md     ← Architecture audit
  ai-architect-audit.md  ← AI architect audit
  responsible-ai-audit.md← RAI audit

/sprint-planning/old-done/
  MCP_TOOLS.md           ← Outdated MCP tools doc
  ARCHITECTURE.md        ← 1-line stub
```

### Structural Issues

1. **No documentation index or landing page.** There's no `docs/README.md` or `docs/index.md` that links to all other docs. A new visitor must scan the directory listing.

2. **Content duplication.** `SECURITY.md` (root) and `docs/security-model.md` cover the same material with different depth. `AGENTS.md` (root) and `docs/subagents-reference.md` overlap significantly.

3. **Orphaned sprint docs in public tree.** `sprint-planning/old-done/MCP_TOOLS.md` contains the most current MCP tools documentation but is buried in a sprint folder. It should be promoted to `docs/MCP_TOOLS.md`.

4. **No clear hierarchy.** Docs are flat — no grouping by audience (user vs developer vs contributor) or by topic (setup vs reference vs architecture).

5. **Mixed languages.** `docs/mcp-action-plan-2026-06-08.md` and `docs/online-only-warning.md` are in Portuguese; all other docs are in English. This creates confusion about the project's language policy.

6. **Audit docs mixed with user docs.** `docs/audit/` contains architecture/security audits alongside user-facing documentation. These should be separated.

### Recommended Structure

```
/docs/
  README.md                    ← Index page with links to all docs
  getting-started.md           ← Full onboarding tutorial (expand stub)
  architecture.md              ← System architecture (NEW)
  cli-reference.md             ← CLI commands (existing, good)
  mcp-tools.md                 ← Public MCP tools (promote from sprint-planning)
  mcp-tools-unstable.md        ← Internal tools (existing)
  rest-api-reference.md        ← Full REST API docs (NEW)
  guides/
    backup-and-restore.md      ← Expand stub
    workspace-setup.md         ← Merge workspace-isolation + setup
    model-providers.md         ← Expand provider-templates stub
    sync-setup.md              ← NEW
    dashboard-guide.md         ← NEW
    desktop-guide.md           ← NEW
    conversations.md           ← NEW
  internals/
    memory-engine.md           ← Existing
    retrieval-engine.md        ← Existing
    security-model.md          ← Existing (deduplicate with root SECURITY.md)
    subagents-reference.md     ← Existing
    workspace-isolation.md     ← Existing
  audit/                       ← Keep separate from user docs
```

---

## 4. Onboarding — Can a New Developer Get Started from Docs Alone?

### What Works

- ✅ `README.md` provides a clear install → init → workspace → index → MCP flow
- ✅ CLI reference is comprehensive with every command documented
- ✅ Provider configuration examples cover 4 provider types
- ✅ Troubleshooting section covers 6 common issues
- ✅ `brainiak doctor` and `brainiak smoke-test` are self-documenting health checks

### What's Missing

- 🔴 **`docs/getting-started.md` is a stub.** The file a new developer would naturally click says only "Documento inicial." The README serves as the de facto getting-started guide, but it's not linked from the stub.

- 🔴 **No tutorial or walkthrough.** There's no step-by-step guide that takes a user from zero to a working MCP integration. The README lists commands but doesn't connect them into a narrative flow.

- ⚠️ **No architecture overview for developers.** A contributor needs to understand 25 workspace members and their relationships. The only architecture doc is a 1-line stub in `sprint-planning/old-done/`.

- ⚠️ **No development setup guide.** The README has a "Development" section with CI commands but doesn't explain how to set up a dev environment, run tests for a specific crate, or debug the MCP server.

- ⚠️ **No explanation of the crate dependency graph.** Which crates depend on which? What's the layering? A new contributor must reverse-engineer this from `Cargo.toml` files.

- ⚠️ **Dashboard and desktop apps have zero onboarding.** How do you run the dashboard in dev mode? How do you build the Tauri app? No docs.

### Onboarding Score: 5/10

A motivated developer can get the CLI running and MCP connected using the README alone. But they'll hit walls when trying to understand the codebase, contribute changes, or use the dashboard/desktop apps.

---

## 5. API Documentation — Are Public APIs Documented?

### CLI API

**Rating: ✅ Excellent**

`docs/cli-reference.md` documents every CLI command with:
- Full syntax with flags and optional parameters
- Grouped by category (workspace, indexing, memory, graph, context, policy, etc.)
- Covers 80+ commands across 15 categories

This is the strongest piece of documentation in the project.

### REST API

**Rating: ⚠️ Partial**

- `README.md` lists 15 key endpoints — about 43% of the ~35 total
- No dedicated REST API reference document exists
- No request/response examples for most endpoints
- No error response documentation
- The `docs/mcp-action-plan-2026-06-08.md` mentions standardizing error responses to `{error, message, hint}` but this isn't documented as a contract

### MCP Tools API

**Rating: ⚠️ Partial (improving)**

- `sprint-planning/old-done/MCP_TOOLS.md` documents 18 public tools with descriptions and notes — but is in the wrong location
- `docs/MCP_TOOLS_UNSTABLE.md` documents 9 internal tools with input schemas
- The `mcp_tools_manifest()` in code provides machine-readable schemas for all 26 tools
- **Gap:** No output schema documentation for any tool. Users don't know what `prepare_context_pack` returns without reading the code.

### Rust Doc Comments

**Rating: 🔴 Poor**

Across the crates reviewed:

| Crate | Doc Comments | Assessment |
|-------|-------------|------------|
| `brainiak-core` | None on modules; types have `#[derive]` but no `///` docs | No module-level docs, no type docs |
| `brainiak-storage` | None on `Storage` struct or public methods | Public API completely undocumented |
| `brainiak-policy` | None on `WorkspacePolicy` or evaluation functions | Critical security API undocumented |
| `brainiak-memory` | None on `RawEvent`, `Episode`, `SemanticFact` | Core domain types undocumented |
| `brainiak-retrieval` | `hybrid_rank` has a `///` doc comment | One function documented — best of the bunch |
| `brainiak-indexer` | `IndexOptions` has partial docs | Some struct fields documented |
| `brainiak-mcp` | `registry.rs` has excellent module-level `//!` docs; `serve_http` has `///` docs | Best-documented crate |

No crate has `#![deny(missing_docs)]` enabled. Running `cargo doc --workspace` would produce minimal output. This is a significant gap for a library-structured project with 23 crates.

---

## 6. Examples — Are There Enough Code Examples?

### What Exists

- ✅ **CLI examples in README:** `brainiak init`, `workspace create`, `index rebuild`, `mcp start`, `api`, `model add` (4 providers), `backup run`, `context search-memory`
- ✅ **SQL schema examples:** `docs/memory-engine.md` shows full `CREATE TABLE` statements
- ✅ **MCP config example:** `.vscode/mcp.json` snippet in README
- ✅ **curl example:** REST API usage in README
- ✅ **Search examples:** `brainiak search`, `brainiak memory search` in CLI reference
- ✅ **Retrieval pipeline diagram:** ASCII flow in `docs/retrieval-engine.md`
- ✅ **Architecture diagram:** ASCII box diagram in README

### What's Missing

- 🔴 **No MCP tool call examples.** How do you call `prepare_context_pack` from an IDE? What does the response look like? No JSON request/response examples.
- 🔴 **No REST API request/response examples** beyond the single `curl` for workspaces.
- ⚠️ **No embedding configuration example** in `docs/memory-engine.md` (the CLI commands are there but the provider setup flow isn't connected).
- ⚠️ **No policy configuration examples.** How do you set a strict policy? What does `brainiak policy show` output?
- ⚠️ **No dashboard usage examples.** Screenshots, workflows, or feature tours.
- ⚠️ **No integration examples.** How does Brainiak work with Copilot? Claude Code? Cursor? The README mentions IDE agents but doesn't show the integration.

### Examples Score: 6/10

CLI examples are solid. The gap is in MCP and REST API interaction examples, which are the primary interfaces for the target audience (AI agent developers).

---

## 7. Changelog Quality

**Rating: 🔴 Poor**

### Issues

1. **Single entry.** The CHANGELOG has only one version entry: `[0.1.0-alpha.1] - 2026-05-18`. The workspace is now at v0.3.0 but there are no entries for v0.2.0 or v0.3.0.

2. **Stale MCP tool count.** The v0.1.0-alpha.1 entry says "MCP server (11 tools)" but the code now has 26.

3. **Unreleased section is empty.** The `[Unreleased]` section has no items, despite significant changes documented in `ROADMAP.md` under "Completed After Audit."

4. **No migration notes.** Storage schema changes between versions are not documented. The alpha disclaimer says "schema may change without migration" but users need to know what changed.

5. **ROADMAP doubles as changelog.** The `ROADMAP.md` "Completed After Audit" section effectively serves as an ad-hoc changelog, but it's not structured by version or date.

6. **Format is correct.** The CHANGELOG follows [Keep a Changelog](https://keepachangelog.com/) format and [SemVer](https://semver.org/) versioning — the structure is right, just not maintained.

### What a Good CHANGELOG Would Contain

```markdown
## [0.3.0] - 2026-06-XX
### Added
- 14 new MCP tools (read_file, write_file, apply_patch, run_health_checks, ...)
- ToolRegistry for single-source-of-truth tool dispatch
- Dashboard componentized (Atomic Design + Zustand)
- 5 sync providers (Supabase, Turso, Neon, PlanetScale, Mongo Atlas)
- Event memory table (Phase 6)
- list_allowed_tasks, upsert_memory_event tools

### Changed
- MCP tool count: 12 → 26 (15 public + 11 internal)
- Context budget default: 4000 → 12_000 tokens
- Dashboard: single-file → 31 modular components

### Fixed
- search_workspace_memory block_on deadlock risk
- record_memory_event event_type validation
- preview_patch protected path detection
```

---

## 8. Strengths — What Documentation Does Well

1. **Security documentation is thorough and honest.** Both `SECURITY.md` and `docs/security-model.md` provide a clear threat model, enumerate alpha limitations, and give actionable recommendations. The "Alpha Security Limitations" section is exemplary — it tells users exactly what's not safe.

2. **CLI reference is comprehensive.** Every command, every flag, every category. This is rare for an alpha project and shows discipline.

3. **Subagents reference is well-structured.** Each of the 8 agents has a consistent template: role, operating procedure, hard constraints. The routing table is clear and actionable.

4. **Retrieval engine documentation includes math.** The BM25 parameters ($k_1 = 1.2$, $b = 0.75$) and RRF formula ($k = 60$) are documented, which is valuable for users tuning search quality.

5. **Memory engine documentation covers the dual-backend design.** The SQLite + JSON mirror architecture is explained with schema, search modes, and CLI commands.

6. **MCP action plan is unusually detailed.** The per-tool analysis with line numbers, code snippets, and prioritized recommendations is better than most production projects' internal docs.

7. **README is a solid single-page reference.** It covers install, setup, MCP, API, dashboard, providers, memory, backup, security, limitations, troubleshooting, and development — all in one scrollable page.

8. **Troubleshooting section is practical.** Six common issues with exact commands to diagnose and fix them.

---

## 9. Gaps — Critical Documentation Deficiencies

### 🔴 Critical (blocks users or contributors)

| # | Gap | Impact | Effort |
|---|-----|--------|--------|
| G1 | **Version numbers stale across all docs** (0.1.0-alpha.1 vs 0.3.0) | Users can't determine what features they have; CHANGELOG is meaningless | Low — search-and-replace + CHANGELOG entries |
| G2 | **MCP tool count inconsistent** (12/13/22/26 across sources) | Users can't discover available tools; IDE integration may fail | Low — update README table + promote MCP_TOOLS.md |
| G3 | **`docs/getting-started.md` is a stub** | First doc new users find is empty | Medium — write 500-word tutorial |
| G4 | **No architecture document** | Contributors can't understand crate relationships | Medium — write crate dependency diagram + layer descriptions |
| G5 | **CHANGELOG has only one entry** | No version history; users can't track changes | Medium — reconstruct from ROADMAP + git log |

### ⚠️ High (degrades experience significantly)

| # | Gap | Impact | Effort |
|---|-----|--------|--------|
| G6 | **No REST API reference** | ~20 endpoints undocumented | Medium — extract from `brainiak-api` code |
| G7 | **No MCP tool output schemas** | Users don't know what tools return | Medium — document from code |
| G8 | **Rust doc comments near-zero** | `cargo doc` produces nothing useful; crate APIs opaque | High — add `///` to all public items |
| G9 | **3 docs are content stubs** (backup, subagent-setup, provider-templates) | Key features undocumented | Medium — write content |
| G10 | **No dashboard or desktop guide** | Two apps with zero user docs | Medium — write usage guides |

### ⚠️ Medium (nice to have, improves professionalism)

| # | Gap | Impact | Effort |
|---|-----|--------|--------|
| G11 | **No docs index page** | Navigation requires directory listing | Low — create `docs/README.md` |
| G12 | **Mixed languages** (Portuguese in action plan + online warning) | Confusing for international users | Low — translate to English |
| G13 | **No CONTRIBUTING.md** | Contributors lack workflow guidance | Low — extract from README dev section |
| G14 | **No sync providers doc** | 5 implemented providers undocumented | Medium — write from code |
| G15 | **No conversations import doc** | 6 CLI subcommands undocumented | Low — write from CLI reference |
| G16 | **Content duplication** (SECURITY.md vs security-model.md; AGENTS.md vs subagents-reference.md) | Maintenance burden; drift risk | Medium — consolidate |
| G17 | **Context budget documented as 4000, code says 12_000** | Users misconfigure retrieval | Low — fix number |
| G18 | **No MCP integration examples** (Copilot, Claude Code, Cursor) | Users can't set up IDE integration | Medium — write per-IDE guides |

---

## 10. Recommendations — Prioritized Documentation Improvements

### Priority 1: Fix the Facts (1–2 hours)

These are quick wins that dramatically improve credibility:

1. **Update version numbers.** Replace all `v0.1.0-alpha.1` references in `README.md`, `SECURITY.md`, and `ROADMAP.md` with the current workspace version (`0.3.0`). Add a header note: "This documentation reflects v0.3.0."

2. **Update MCP tool count.** Change README's "12 tools" to "26 tools (15 public + 11 internal)." Update the tool table to include all 15 public tools. Promote `sprint-planning/old-done/MCP_TOOLS.md` to `docs/mcp-tools.md`.

3. **Fix the context budget number.** Change `docs/retrieval-engine.md` from "4000 tokens default" to "12,000 tokens default" to match `ContextBudget::default()`.

4. **Update dashboard description.** Change "Single-file React app (~5000 lines)" to "Componentized React app (Atomic Design + Zustand, 31+ modules)."

### Priority 2: Fill the Critical Gaps (4–8 hours)

5. **Write `docs/getting-started.md`.** A 500–800 word tutorial covering: install → init → create workspace → index → start MCP → verify in IDE. This is the single highest-impact documentation improvement.

6. **Write `docs/architecture.md`.** Include:
   - Crate dependency graph (Mermaid or ASCII)
   - Layer diagram: CLI → API/MCP → Storage → Core types
   - One-paragraph description of each crate's responsibility
   - Data flow: how a `prepare_context_pack` call traverses crates

7. **Reconstruct the CHANGELOG.** Add entries for v0.2.0 and v0.3.0 using `ROADMAP.md`'s "Completed After Audit" section and `git log`. Even a rough reconstruction is better than the current single entry.

8. **Expand `docs/backup-and-restore.md`.** Document the backup flow, encryption details, key management, and restore procedure. The security docs cover encryption but not the operational workflow.

### Priority 3: Improve API Documentation (8–16 hours)

9. **Create `docs/rest-api-reference.md`.** Document all ~35 endpoints with method, path, request body, response shape, and error codes. Extract from `crates/brainiak-api/src/`.

10. **Add MCP tool output schemas.** For each of the 15 public tools, document what the JSON response looks like. Start with `prepare_context_pack` since it's the primary entry point.

11. **Add Rust doc comments.** Enable `#![deny(missing_docs)]` on `brainiak-core`, `brainiak-storage`, and `brainiak-policy` first (the most-imported crates). Add `///` comments to all public types and functions. This is the highest-effort item but pays compound returns.

### Priority 4: Structural Improvements (4–8 hours)

12. **Create `docs/README.md`** as an index page linking to all documentation with one-line descriptions.

13. **Consolidate duplicated content.** Merge `docs/security-model.md` into `SECURITY.md` (or vice versa) with a redirect note. Merge `AGENTS.md` routing table into `docs/subagents-reference.md`.

14. **Translate Portuguese docs to English.** `docs/mcp-action-plan-2026-06-08.md` and `docs/online-only-warning.md` should be in English for consistency.

15. **Write `CONTRIBUTING.md`.** Extract from README's Development section, add: crate layout, test running, PR process, commit conventions.

### Priority 5: Content Expansion (ongoing)

16. **Write dashboard guide** with screenshots and feature walkthrough.

17. **Write desktop (Tauri) setup guide.**

18. **Write sync providers guide** covering all 5 implemented providers.

19. **Write conversations import guide.**

20. **Add per-IDE MCP integration examples** (VS Code + Copilot, Claude Code, Cursor, Cline).

---

## Appendix A: Document-by-Document Assessment

| File | Lines | Status | Action |
|------|-------|--------|--------|
| `README.md` | ~500 | ⚠️ Stale version, wrong tool count, wrong dashboard desc | Update version, tool count, dashboard desc |
| `ROADMAP.md` | ~120 | ⚠️ Stale version header | Update version |
| `SECURITY.md` | ~130 | ⚠️ Stale version footer | Update version |
| `CHANGELOG.md` | ~120 | 🔴 Single entry, 2 versions missing | Add v0.2.0, v0.3.0 entries |
| `AGENTS.md` | ~80 | ✅ Adequate | Consolidate with subagents-reference |
| `docs/getting-started.md` | 1 | 🔴 Stub | Write full tutorial |
| `docs/cli-reference.md` | ~250 | ✅ Excellent | Maintain as CLI evolves |
| `docs/subagent-setup.md` | 1 | 🔴 Stub | Write setup guide |
| `docs/subagents-reference.md` | ~300 | ✅ Good | Add output schema links |
| `docs/workspace-isolation.md` | ~60 | ✅ Adequate | Add diagram |
| `docs/memory-engine.md` | ~120 | ✅ Good | Update schema to match code types |
| `docs/retrieval-engine.md` | ~100 | ⚠️ Budget number wrong | Fix 4000 → 12,000 |
| `docs/backup-and-restore.md` | 1 | 🔴 Stub | Write operational guide |
| `docs/security-model.md` | ~80 | ✅ Good | Deduplicate with SECURITY.md |
| `docs/MCP_TOOLS_UNSTABLE.md` | ~100 | ✅ Adequate | Keep in sync with code |
| `docs/mcp-action-plan-...md` | ~300 | ✅ Detailed | Translate to English |
| `docs/online-only-warning.md` | 4 | ⚠️ Stub (Portuguese) | Expand + translate |
| `docs/provider-templates.md` | 1 | 🔴 Stub | Write provider config guide |
| `sprint-planning/old-done/MCP_TOOLS.md` | ~60 | ✅ Good but misplaced | Promote to `docs/mcp-tools.md` |
| `sprint-planning/old-done/ARCHITECTURE.md` | 1 | 🔴 Stub | Replace with real architecture doc |

---

## Appendix B: MCP Tool Count Reconciliation

### Tools in `handle_tool()` match (28 arms, 26 tool handlers)

| # | Tool | Public? | In README? | In MCP_TOOLS.md? | In UNSTABLE.md? |
|---|------|---------|------------|-------------------|------------------|
| 1 | `prepare_context_pack` | ✅ | ✅ | ✅ | — |
| 2 | `get_workspace_orientation` | ✅ | ✅ | ✅ | — |
| 3 | `find_symbol` | ✅ | ✅ | ✅ | — |
| 4 | `find_file_by_intent` | ✅ | ✅ | ✅ | — |
| 5 | `search_workspace` | ✅ | ✅ | ✅ | — |
| 6 | `get_related_tests` | ✅ | ✅ | ✅ | — |
| 7 | `search_workspace_memory` | ✅ | ✅ | ✅ | — |
| 8 | `search_global_knowledge` | ✅ | ✅ | ✅ | — |
| 9 | `preview_patch` | ✅ | ✅ | ✅ | — |
| 10 | `read_file` | ✅ | ❌ | ✅ | — |
| 11 | `write_file` | ✅ | ❌ | ✅ | — |
| 12 | `apply_patch` | ✅ | ❌ | ✅ | — |
| 13 | `run_health_checks` | ✅ | ❌ | ✅ | — |
| 14 | `list_allowed_tasks` | ✅ | ❌ | ✅ | — |
| 15 | `run_task` | ✅ | ✅ | ✅ | — |
| 16 | `record_memory_event` | ✅ | ✅ | ✅ | — |
| 17 | `consolidate_memory` | ✅ | ❌ | ✅ | — |
| 18 | `search_conversations` | Internal | ❌ | — | ✅ |
| 19 | `search_event_memory` | Internal | ❌ | — | ✅ |
| 20 | `configure_subagent` | Internal | ❌ | — | ✅ |
| 21 | `list_subagents` | ✅ | ✅ | ✅ | — |
| 22 | `run_doctor` | Internal | ❌ | — | ✅ |
| 23 | `search_audit_log` | Internal | ❌ | — | ✅ |
| 24 | `run_backup` | Internal | ❌ | — | ✅ |
| 25 | `list_backups` | Internal | ❌ | — | ✅ |
| 26 | `git_status` | Internal | ❌ | — | ✅ |
| 27 | `upsert_memory_event` | Internal | ❌ | — | ✅ |

**Summary:** README lists 12 of 15 public tools (missing `read_file`, `write_file`, `apply_patch`, `run_health_checks`, `list_allowed_tasks`, `consolidate_memory`). The old `MCP_TOOLS.md` is more current but is buried in sprint planning.

---

## Architect Review (SE: Architect)

**Reviewed by**: SE: Architect  
**Date**: 2026-06-09

### Architectural Perspective on This Report

The Documentation audit is excellent and refreshingly honest: the project has an "asymmetrical" documentation landscape. From an architecture perspective, this is more than a documentation problem — it is an indicator of architectural ambiguity. When documentation is missing, incomplete, or inconsistent, it often signals that the underlying architecture is not yet fully understood by the team itself. This audit proves that hypothesis.

The most critical architectural gap identified is the **absence of an architecture overview document** (G4, Critical). For a system with 23 crates, 3 apps, 25 workspace members, and a complex MCP + REST + CLI multi-interface surface, the lack of a single architecture diagram is a serious risk. New contributors must reverse-engineer crate relationships from `Cargo.toml` files, which is why the architecture audit itself had to produce a crate dependency quick reference. The documentation audit is correct: `docs/architecture.md` should exist, and it should contain: (a) a crate dependency graph, (b) a data flow diagram for the primary use case (`prepare_context_pack`), (c) an interface map showing which crates expose which public APIs, and (d) a runtime architecture showing how MCP stdio, REST HTTP, and CLI threads interact. Without this document, architectural decisions are made in isolation and technical debt accumulates unnoticed — as evidenced by `brainiak-mcp`'s 2,500-line god crate.

The **version identity crisis** (G1, Critical) is a symptom of the same architectural ambiguity. If the team cannot keep a single version number in sync across four files, it is likely because there is no automated release pipeline enforcing version consistency. The `build-meta.json` file suggests some automation exists, but it is not connected to docs. The architecture should include a "release metadata service" that all consumers — README, CHANGELOG, SECURITY.md, Cargo.toml, dashboard About page — read from at build time.

I fully agree that the **MCP tool count drift** (G2, Critical) is a documentation failure, but it is also an architectural failure: there is no single source of truth for tool metadata. The architecture audit proposed a `ToolRegistry` struct; the documentation audit proposes promoting `MCP_TOOLS.md` — but the real fix is structural: if `mcp_tools_manifest()` were generated from the `ToolRegistry`, and the README were generated from the same source, drift would be impossible. Documentation drift is a proxy for architectural drift.

### Cross-Cutting Architectural Concerns

1. **Documentation gaps cluster around the same architectural hotspots:** The missing architecture doc, the missing dashboard guide, the missing REST API reference, and the missing MCP integration examples all converge on `brainiak-mcp` and `brainiak-api`. These are the system's primary public interfaces, yet they are the least documented. This is not a coincidence — these crates are the most complex and the most tightly coupled (the architecture audit's "super-crates"), which makes them the hardest to document. The architectural solution is to modularize them; the documentation will follow naturally once the interfaces are smaller and better defined.

2. **No CONTRIBUTING.md is an architecture onboarding failure:** The documentation audit notes that contributors lack guidance on crate layout, test running, and PR processes. This is critical because the architecture audit found that dependency direction is not obvious and `brainiak-core` is a recompilation bottleneck. A CONTRIBUTING.md should include a "Crate Dependency Policy" — rules like "crates may not depend on `brainiak-mcp` or `brainiak-api`" and "new types go in `brainiak-core` first."

3. **The `docs/` directory structure reflects the architecture in miniature:** The documentation audit proposes restructuring `docs/` into `guides/`, `internals/`, and `audit/`. This mirrors an architectural need: the system itself would benefit from a similar boundary — user-facing surfaces (CLI, dashboard) separated from internal engines (memory, retrieval, search) separated from audit/observability (audit, telemetry). The documentation structure should follow the code structure.

4. **Portuguese language drift (`mcp-action-plan`, `online-only-warning`)** signals that the architecture lacks a localization layer. The Responsible AI audit calls for i18n (REC-11); the documentation audit calls for translation (G12). Both are blocked by the fact that strings are hardcoded throughout the Rust crates and the React dashboard. The architecture should add a `localization` crate or module that provides key lookup for all user-facing strings, with English as the default and Portuguese (and others) as compile-time or runtime overlays.

### Priority Adjustments

- **Raise G4 (No architecture document) to P0** — for a 23-crate system, this is not a "nice to have." It is a prerequisite for any contributor onboarding, any architectural review, and any multi-developer coordination. It should be written before any other documentation improvement, because it informs what all other docs should cover.
- **G1 (version mismatch) should be solved architecturally, not manually** — do not just "search and replace." Add a `version` field to `build-meta.json`, read it in a `build.rs` script, and generate a `VERSION` constant that all docs, manifests, and code reference. The documentation fix is to automate the fix.
- **G2 (MCP tool count) requires the ToolRegistry architecture** — promoting `MCP_TOOLS.md` is a good tactical fix, but it will drift again. The architectural fix (R3 in the architecture audit) eliminates the problem permanently. Documentation should note this dependency.
- **G8 (Rust doc comments) is a leading indicator of API stability** — the documentation audit rates this as High effort but High long-term value. I agree. Moreover, enabling `#![deny(missing_docs)]` should be an architectural policy, not a one-time task. It forces every crate maintainer to document every public type as it is added, which is the best defense against architectural opacity.
- **Consolidate G11 (no docs index) and the proposed `docs/README.md`** — this is the quickest win. It should be a required file in the documentation structure, maintained like a code module.

---

*This Architect Review provides a system-level perspective on the Documentation audit findings. It should be read alongside the original SE: Tech Writer report.*

---

*End of audit. For questions or clarifications, contact the documentation team.*

---

## Security Review (SE: Security)

**Reviewed by**: SE: Security  
**Date**: 2026-06-09

### Security Perspective on This Report

The Documentation audit correctly identifies version drift, stale information, and missing guides — but from a security perspective, the most alarming finding is that **the project's own security documentation is inconsistent and incomplete**. `SECURITY.md` still references v0.1.0-alpha.1, the architecture document is a stub, and getting-started / backup guides are empty. This means a new user who wants to understand how to securely configure Brainiak has no authoritative source of truth. The `README.md` is the de facto security doc, and it says the system is "Public Alpha" at v0.1.0 — which is three versions and several critical features behind reality.

The documentation gaps are not merely user experience problems; they are **security misconfiguration risks**. A user who cannot find the security model doc may not enable `deny_all_remote_providers`. A user who cannot find the backup guide will not understand that the backup key on Windows is world-readable (the Security audit's P2 finding). The missing architecture doc means contributors introduce code without understanding the trust boundaries, leading to exactly the kind of god-crate and policy-bypass problems the Security and Architecture audits identified.

The MCP tool count drift (12 vs 15 vs 26) is a security inventory failure. If the team does not know how many tools exist, it cannot assess the attack surface of each tool. The `read_file`, `write_file`, `apply_patch`, and `run_health_checks` tools are not listed in the README but are fully implemented in the code and exposed via the manifest. A security review must cover all available tools; documentation drift creates invisible attack surface.

### Security-Cross-Cutting Concerns

1. **Stale security version numbers undermine user trust and create downgrade attacks:** When users see "v0.1.0-alpha.1" in `SECURITY.md`, they may assume the security limitations described there are still current. A malicious actor could exploit this by convincing a user to downgrade their security posture based on outdated docs.

2. **Missing backup documentation hides the Windows key exposure:** The `docs/backup-and-restore.md` stub means there is no public-facing documentation about backup encryption, key storage, or the Windows permission gap. Users on Windows will create backups believing they are secure, unaware that any local process can read `backup.key`. This is a silent security failure.

3. **Missing MCP integration examples hide authentication issues:** The documentation audit notes the lack of per-IDE MCP setup guides. The Security audit identifies that MCP stdio has zero authentication. Combined, this means Brainiak users are installing an unauthenticated, high-privilege IPC channel into their IDE with no warning. The documentation team should add a prominent security warning to any future MCP integration guide: "The MCP stdio pipe is unauthenticated by default; any process on your machine can invoke all tools."

4. **No `CONTRIBUTING.md` means security standards are not enforced for new code:** The documentation audit flags the absence of a contributing guide. This implies there is no documented security review process for PRs, no requirement to update `SECURITY.md` when adding tools, and no checklist for adding protected-path patterns. The Security audit found that `sensitivity_filter` is a stub because no one is required to maintain it.

### Priority Adjustments from Security Viewpoint

- **Raise G1 (version mismatch) to P0** — stale version numbers in `SECURITY.md` are a security communication failure. Users cannot assess risk if the security document is three versions behind.
- **Raise G3 (`getting-started.md` stub) to P1** — the first doc a new user finds should include a security quick-start: enable `deny_all_remote_providers` by default, set a strong API key, and review protected paths. A blank file is a missed security education opportunity.
- **Raise G4 (no architecture doc) to P1** — security reviewers, auditors, and contributors need to understand data flow and trust boundaries. Without an architecture doc, security reviews are forced to reverse-engineer the system from code, which is error-prone and incomplete.
- **Add a new docs requirement: "Security hardening guide"** — a dedicated `docs/security-hardening.md` that walks through: enabling local-only mode, configuring protected paths, reviewing audit logs, setting per-workspace policies, backing up safely, and detecting unauthorized access. This is the highest-impact security documentation the project could add.

---

## Responsible AI Review (SE: Responsible AI)

**Reviewed by**: SE: Responsible AI  
**Date**: 2026-06-09

### Responsible AI Perspective on This Report

The Documentation audit reveals a project whose documentation asymmetry has direct Responsible AI consequences that the original auditor did not fully explore. The most striking RAI implication is that **the documentation gaps cluster around the features that most affect user privacy and safety**. The missing backup-and-restore guide (stub) means users cannot understand how their encrypted data is protected — or that on Windows, it isn't protected at all (the Security audit's P2 finding). The missing getting-started guide (stub) means new users have no opportunity to learn about `deny_all_remote_providers` or `require_context_preview` before they start sending data to remote AI providers. The missing architecture document means contributors cannot understand trust boundaries and data flow, leading to the kind of god-crate and policy-bypass problems that the Architecture and Security audits identified. These are not just documentation gaps — they are **informed consent failures**. Users and contributors cannot make responsible decisions about their data if the documentation does not tell them what happens to it.

The **version identity crisis** (G1, Critical) is an RAI issue because it undermines users' ability to assess their own risk. When `SECURITY.md` says "v0.1.0-alpha.1" but the code is v0.3.0, users cannot determine which security limitations apply to their installation. A user reading the outdated security doc may believe that certain vulnerabilities have not been fixed when they have, or vice versa. This is a **risk communication failure** that directly affects user autonomy — a core RAI principle. The documentation audit correctly identifies this as a credibility problem; the RAI perspective adds that it is an autonomy and informed-consent problem.

The **MCP tool count drift** (G2, Critical) has an RAI dimension beyond confusion: it represents an **invisible attack surface**. The README documents 12 tools, but 15 are public and 26 exist in total. The undocumented tools include `read_file`, `write_file`, `apply_patch`, and `run_health_checks` — all of which have significant privacy and safety implications. A user who reviews the README's tool list to assess Brainiak's risk profile would conclude the system has fewer capabilities than it actually does. This is a form of **incomplete risk disclosure**. Responsible AI requires that users can understand the full scope of what a system can do to and with their data; documentation drift prevents this.

The **mixed languages** issue (G12) — Portuguese in `mcp-action-plan-2026-06-08.md` and `online-only-warning.md` — is not just a consistency problem. It is an **accessibility and inclusion** issue. If critical operational information (like the online-only warning) is in Portuguese, non-Portuguese-speaking users cannot understand the risk. Conversely, if the action plan is in Portuguese but all other docs are in English, Portuguese-speaking users may have better internal documentation than the public-facing English docs, creating an information asymmetry that disadvantages the broader community. The RAI fix is not just translation — it is establishing a documentation language policy that ensures all safety-critical information is available in the project's primary language.

### Cross-Cutting RAI Concerns

1. **Missing onboarding documentation is a consent gap:** The `getting-started.md` stub means the first document a new user encounters is empty. In a system that can send user data to remote AI providers, the onboarding experience is the natural place to present consent choices: "Would you like to enable local-only mode?" "Which providers are you comfortable sending data to?" "Would you like to review what data is stored?" A blank getting-started page is a missed consent opportunity. The documentation audit's Priority 2 recommendation to write this guide should include RAI-mandated content: a security quick-start section, a data flow explanation, and a consent checklist.

2. **No CONTRIBUTING.md means no documented ethical standards for contributors:** The documentation audit flags the absence of a contributing guide. From an RAI perspective, this means there are no documented expectations about: testing for bias in retrieval changes, adding PII redaction when adding new data egress paths, updating security docs when adding new tools, or considering accessibility when adding UI features. A CONTRIBUTING.md should include an "Ethical Development Checklist" alongside the technical contribution guidelines.

3. **Stale CHANGELOG prevents users from tracking privacy-relevant changes:** The CHANGELOG has only one entry. If a future version adds a new data egress path (e.g., file embeddings sent to remote providers), users have no mechanism to discover this change and reassess their consent. The RAI audit's REC-4 (first-use consent flow) is complemented by a documentation requirement: every version change that affects data flow must be documented in the CHANGELOG with a "Privacy Impact" note. This is standard practice in privacy-respecting software (e.g., Firefox release notes flag privacy-relevant changes).

4. **Missing REST API and MCP tool output documentation hides data exposure:** The documentation audit identifies that ~20 REST endpoints and all MCP tool output schemas are undocumented. From an RAI perspective, this means users cannot determine what data the system returns in response to queries — including whether PII or sensitive data is included in responses. A `search_workspace_memory` response that includes `sensitive`-classified episodes without labeling them as such is a transparency failure. Documenting output schemas is not just a developer experience improvement — it is a data transparency requirement.

### Priority Adjustments from RAI Viewpoint

- **Elevate G3 (getting-started.md stub) to P0.** The onboarding guide is the single highest-impact RAI documentation improvement. It should include: a data flow explanation, a security quick-start (enable local-only mode, set strong API key, review protected paths), a consent checklist, and a link to the security hardening guide. This is more urgent than version number fixes because it directly affects whether new users make informed choices about their data.

- **Elevate G1 (version mismatch) to P0 specifically for SECURITY.md.** Stale version numbers in security documentation are a risk communication failure. While version drift in README and ROADMAP is a credibility issue, version drift in SECURITY.md is a safety issue. Users cannot assess their risk accurately.

- **Add a new documentation requirement: "Privacy Impact section in CHANGELOG."** Every CHANGELOG entry for a version that modifies data flow, adds data egress paths, or changes sensitivity handling must include a `### Privacy Impact` subsection. This is a lightweight documentation practice with outsized RAI value.

- **Add a new documentation requirement: "Ethical Development Checklist in CONTRIBUTING.md."** When this guide is written (Priority 4, G13), it must include: testing for retrieval bias, adding PII redaction to new outbound paths, updating SECURITY.md when adding tools, and considering accessibility for UI changes. This elevates G13 from "nice to have" to "RAI-enabling."

- **Restructure G2 (MCP tool count) to include risk disclosure language.** The fix is not just updating the number from 12 to 26 — it is ensuring that every documented tool includes a brief description of its data access capabilities (reads files, writes files, sends data to remote providers, etc.). This transforms the tool list from a feature catalog into a risk disclosure document.

- **Add G12 (mixed languages) as an RAI requirement, not just a consistency fix.** The `online-only-warning.md` contains safety-critical information in Portuguese. This must be translated to English (the project's primary language) and the translation should be verified for accuracy, not just machine-translated. Safety information must be accessible to the entire user community.

---

## AI Architecture Review (ai-architect)

**Reviewed by**: ai-architect  
**Date**: 2026-06-09

### AI Architecture Perspective on This Report

The Documentation audit exposes a critical AI architecture risk that none of the other audits directly address: **documentation gaps block AI-native observability and evaluation**. The missing architecture document (G4), missing REST API reference (G6), and missing MCP tool output schemas (G7) mean that Brainiak has no machine-readable contract for its primary AI output—the ContextPack. This is not merely a developer experience problem; it is an **ML pipeline instrumentation problem**. Without documented output schemas, there is no way to build dataset versioning, A/B testing, or regression detection for context pack quality. The AI architect recommends that ContextPack JSON schema be generated automatically from the Rust struct definitions (via schemars) and published as part of the MCP manifest, enabling downstream consumers (IDEs, analytics dashboards, evaluation pipelines) to validate and version their integration points.

The **version identity crisis** (G1) has an AI architecture dimension the original auditor did not explore. In ML systems, version drift is not just a credibility issue—it is a **model reproducibility crisis**. If a researcher or developer wants to reproduce a context pack result from a previous version, they cannot determine which version of the ranking algorithm, embedding model, or token budget was in effect. The CHANGELOG should include not just feature lists, but **model-relevant metadata**: which embedding model version was the default, what were the BM25 parameters, and what was the context budget default. This is standard practice in MLops (e.g., DVC, MLflow) but absent here. The AI architect recommends adding a model_config section to each version entry.

The **MCP tool count drift** (G2) is correctly identified as a documentation failure, but the AI architect sees it as a **prompt engineering failure** too. The 26 tools in the manifest are not just undocumented—they are also unprompted. The system has no prompt templates for how each tool should be described to a downstream LLM. In the Vercel AI SDK pattern, tool definitions include rich description fields that guide the model's tool selection. Brainiak's tool descriptions are hardcoded one-liners with no schema examples. The AI architect recommends that the ToolRegistry (Architecture R3) include prompt-optimized descriptions generated from Rust documentation and schema definitions.

The **missing REST API reference** (G6) is particularly damaging to AI features because the dashboard's real-time context visualization depends on it. Without documented endpoints, the dashboard frontend cannot type-safely consume context pack data or build interactive ranking visualizations. The AI architect recommends adopting utoipa for Axum-derived OpenAPI specs, which would automatically expose ContextPack schema, RankedFile details, and embedding query parameters.

### Cross-Cutting AI Concerns

1. **No architecture doc means no AI pipeline documentation.** The missing docs/architecture.md document is the entry point for understanding how Brainiak's retrieval, ranking, and context assembly work. Without it, no external researcher or developer can evaluate whether the BM25 + cosine + RRF pipeline is appropriate for their use case. The AI architect recommends that the architecture doc include an **algorithmic transparency section**.

2. **Stale CHANGELOG prevents AI model regression detection.** The single-entry CHANGELOG means there is no history of model-relevant changes. When a future version changes the context budget or switches the default embedding model, users have no way to know that context pack quality may have changed. The AI architect recommends that each CHANGELOG entry include a ### AI/ML Impact subsection.

3. **Portuguese docs create an AI localization gap.** The mcp-action-plan-2026-06-08.md and online-only-warning.md are in Portuguese. For an AI system, this is not just an inconsistency—it is a **training data contamination risk**. If these documents are indexed by Brainiak itself, Portuguese text will appear in context packs alongside English code, degrading retrieval quality. The AI architect recommends either translating these docs or excluding them from indexing via .brainiakignore rules.

4. **No MCP tool output schemas means no structured output validation.** The Vercel AI SDK strongly recommends typed tool outputs using Output.object({ schema }) and Zod validation. Brainiak's tool responses are ad-hoc JSON with no schema. The AI architect recommends migrating all tool responses to structured schemas (using serde_json::Value with schemars derivation) and documenting them in docs/mcp-tools.md.

5. **No CONTRIBUTING.md means no AI ethics standards for contributors.** The RAI audit flagged this, and the AI architect concurs. Contributors adding new retrieval signals, ranking weights, or embedding integrations need guidance on fairness impact testing, PII leakage testing, model assumption documentation, and version tagging for AI-relevant changes.

### Priority Adjustments from AI Architecture Viewpoint

- **Raise G4 (no architecture doc) to P0 and scope it to include an AI pipeline transparency section.** The architecture document is the prerequisite for all other AI documentation. It should include: crate dependency graph, data flow diagram, ranking algorithm explanation, embedding pipeline description, and model provider integration map.
- **Restructure G7 (MCP tool output schemas) into a combined ToolRegistry + Schema Documentation task.** The fix is not just writing docs—it is auto-generating JSON schemas from Rust structs via schemars and embedding them in the MCP manifest. This is a P1 task that directly enables structured output validation and IDE auto-completion.
- **Add a new documentation requirement: AI/ML Impact subsection in CHANGELOG.** Every version entry that changes ranking, embedding, tokenization, or model behavior must document the AI impact. This enables users to detect and respond to model quality regression.
- **Add a new documentation requirement: ContextPack JSON Schema as a public API contract.** The ContextPack schema should be versioned, documented, and machine-readable. This is the single most important API contract in the system.
- **Restructure G13 (no CONTRIBUTING.md) to include an AI/ML Development Checklist.** When written, the contributing guide should require: fairness testing for retrieval changes, PII redaction testing for new data paths, model assumption documentation for new signals, and version tagging for AI-relevant changes.

---

*This AI Architecture Review provides an AI/ML systems perspective on the Documentation audit findings. It should be read alongside the original SE: Tech Writer report.*
