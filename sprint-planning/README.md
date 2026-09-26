# Sprint Planning — Brainiak Memory System

> **Canonical index:** [sprint-overview.md](./sprint-overview.md)
>
> This README is retained as a historical navigation document. The canonical sprint
> status, ticket coverage, execution order, and model-platform roadmap are maintained
> in `sprint-overview.md`. Legacy sprint specifications remain in `plan.md`; current
> and normalized plans use `sprint.md`.

> **Historical snapshot:** This file contains the original planning narrative and
> may describe superseded execution groupings. Do not use it as the source of truth
> for current status.

---

## Sprint Execution Order

| #   | Sprint                                                                                        | Status                    | Dependencies | Duration |
| --- | --------------------------------------------------------------------------------------------- | ------------------------- | ------------ | -------- |
| 14  | [MCP Cleanup](./sprint-14/plan.md)                                                            | ✅ Done                   | Sprint 18    | 1 week   |
| 15  | [Documentation Sprint](./sprint-15/plan.md)                                                   | ✅ Done                   | None         | 1 week   |
| 16  | [Security Hardening](./sprint-16/plan.md)                                                     | ✅ Done                   | Sprint 15    | 1 week   |
| 17  | [Data Governance & AI Infrastructure](./sprint-17/plan.md)                                    | ✅ Done                   | Sprint 16    | 2 weeks  |
| 18  | [Agentic Control Plane](./sprint-18/plan.md)                                                  | ✅ Done                   | Sprint 17    | 1 week   |
| 19  | [AuthMode Enforcement](./sprint-19/plan.md)                                                   | ✅ Done                   | —            | 1 week   |
| 20  | [Security Hardening Phase 2](./sprint-20/plan.md)                                             | ✅ Done                   | Sprint 19    | 2 weeks  |
| 21  | [AI Pipeline Optimization](./sprint-21/plan.md)                                               | ✅ Done                   | Sprint 20    | 2 weeks  |
| 22  | [Dashboard UX](./sprint-22/plan.md)                                                           | ✅ Done                   | Sprint 21    | 2 weeks  |
| 23  | [Critical Security & Performance Fixes](./sprint-23/plan.md)                                  | ✅ Done                   | Sprint 22    | 3 weeks  |
| 24  | [AI Pipeline Production Readiness & Architecture](./sprint-24/plan.md)                        | ✅ Done                   | Sprint 23    | 3 weeks  |
| 25  | [Human Oversight, Privacy & Production Polish](./sprint-25/plan.md)                           | ✅ Done                   | Sprint 24    | 2 weeks  |
| 26  | [Security, Policy & Sync Control](./sprint-26/plan.md)                                        | ✅ Done                   | Sprint 25    | 2 weeks  |
| 27  | [Critical Blockers — Agent Safety & Data Persistence](./sprint-27/plan.md)                    | ⏳ Planned (restructured) | Sprint 26    | 1 week   |
| 28  | [Critical Bug Fix — PII Override](./sprint-28/plan.md)                                        | ⏳ Planned (restructured) | Sprint 27    | 3 days   |
| 29  | [Local AI Gateway — Minimum Compatible Gateway](./sprint-29/plan.md)                          | ✅ Done                   | Sprint 28    | 2 weeks  |
| 30  | [Local AI Gateway — Provider Adapters & Capabilities](./sprint-30/plan.md)                    | ✅ Done                   | Sprint 29    | 2 weeks  |
| 31  | [Local AI Gateway — Secret Firewall](./sprint-31/plan.md)                                     | ✅ Done                   | Sprint 30    | 2 weeks  |
| 32  | [Local AI Gateway — Context Compiler](./sprint-32/plan.md)                                    | ✅ Done                   | Sprint 31    | 2 weeks  |
| 33  | [Local AI Gateway — Conversation Graph](./sprint-33/plan.md)                                  | ✅ Done                   | Sprint 32    | 2 weeks  |
| 34  | [Local AI Gateway — Tool Runtime](./sprint-34/plan.md)                                        | ✅ Done                   | Sprint 33    | 2 weeks  |
| 35  | [Local AI Gateway — Observability & Telemetry](./sprint-35/plan.md)                           | ✅ Done                   | Sprint 34    | 2 weeks  |
| 36  | [Local AI Gateway — Smart Routing & Fallback](./sprint-36/plan.md)                            | ✅ Done                   | Sprint 35    | 2 weeks  |
| 37  | [Local AI Gateway — Compatibility Hardening & Security](./sprint-37/plan.md)                  | ✅ Done                   | Sprint 36    | 2 weeks  |
| 38  | [GatewayPipeline — Vertical Slice Integration](./sprint-38/plan.md)                           | ⏳ Planned                | Sprint 37    | 2 weeks  |
| 39  | [Context Compilation & Conversation Graph Runtime](./sprint-39/plan.md)                       | ⏳ Planned                | Sprint 38    | 2 weeks  |
| 40  | [Policy Engine & Secret Firewall Integration](./sprint-40/plan.md)                            | ⏳ Planned                | Sprint 39    | 2 weeks  |
| 41  | [Tool Runtime & Multi-Turn Tool Loop](./sprint-41/plan.md)                                    | ⏳ Planned                | Sprint 40    | 2 weeks  |
| 42  | [Smart Routing, Fallback & Error Normalization](./sprint-42/plan.md)                          | ⏳ Planned                | Sprint 41    | 2 weeks  |
| 43  | [Security Test Suite & Copilot Compatibility Hardening](./sprint-43/plan.md)                  | ⏳ Planned                | Sprint 42    | 2 weeks  |
| 44  | [Storage Hardening, Dashboard & Production Safety](./sprint-44/plan.md)                       | ⏳ Planned                | Sprint 43    | 2 weeks  |
| 45  | [Critical Security & Bug Fixes](./sprint-45/plan.md)                                          | ✅ Complete               | Sprint 44    | 2 weeks  |
| 46  | [Performance Critical Fixes](./sprint-46/plan.md)                                             | ✅ Complete               | Sprint 45    | 2 weeks  |
| 47  | [Security Hardening & Architecture](./sprint-47/plan.md)                                      | ✅ Complete               | Sprint 46    | 2 weeks  |
| 48  | [Test Coverage & Code Quality](./sprint-48/plan.md)                                           | ✅ Complete               | Sprint 47    | 2 weeks  |
| 49  | [Documentation, Polish & Final Hardening](./sprint-49/plan.md)                                | ✅ Complete               | Sprint 48    | 2 weeks  |
| 50  | [Brainiak Terminal Shell](./sprint-50/plan.md)                                                | ✅ Complete               | Sprint 49    | 2 weeks  |
| 51  | Security Critical Fixes                                                                       | ⏳ Planned                | Sprint 50    | 1 week   |
| 52  | Stub Elimination — Core Infrastructure                                                        | ⏳ Planned                | Sprint 51    | 2 weeks  |
| 53  | Performance & Scalability                                                                     | ⏳ Planned                | Sprint 52    | 2 weeks  |
| 54  | DevOps & Distribution                                                                         | ⏳ Planned                | Sprint 53    | 1 week   |
| 55  | Documentation Completeness                                                                    | ⏳ Planned                | Sprint 54    | 1 week   |
| 56  | Architecture Cleanup & Beta Gate                                                              | ⏳ Planned                | Sprint 55    | 1 week   |
| 57  | [Dashboard UX Polish](./sprint-57/plan.md)                                                    | ✅ Complete               | Sprint 56    | 1 week   |
| 58  | [MCP Tools Critical Fixes — AST, Context & Terminal](./sprint-58/plan.md)                     | 📌 Active                 | Sprint 57    | 3 weeks  |
| 59  | [MCP Tools Quality Improvements — Serialization, Indexing & Persistence](./sprint-59/plan.md) | ⏳ Planned                | Sprint 58    | 2 weeks  |
| —   | [Post-v1.0 Backlog](./BACKLOG.md)                                                             | ⏹️ Backlog                | Sprint 44    | —        |

## Legend

| Symbol | Meaning               |
| ------ | --------------------- |
| ✅     | Done                  |
| 📌     | Active / In Progress  |
| ⏳     | Planned               |
| ⏹️     | Archived / Redirected |

## Reorganization Note

On 2026-06-14, all 3 sprints (23, 24, 25) were completed. Here is the final tally:

| Sprint | Theme                                | Tickets                                                                                                                                                                              | Health Check | Commits   |
| ------ | ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------ | --------- |
| **23** | Eliminate Python + Critical Security | **12** — tract-onnx, r2d2, Argon2id, AES-GCM, SQLite indexes, backup fix, provider audit, ToolMeta.name, X-Forwarded-For, PII scrubbing, CSRF, token estimation                      | ✅ 7/7 gates | `7975ede` |
| **24** | AI Pipeline + Architecture           | **9** — cert pinning, HNSW, WCAG AA, docs update, embedding pre-compute, memory consolidation, dashboard tests, Tauri resilience, structured errors                                  | ✅ 7/7 gates | `f4ac623` |
| **25** | Human Oversight + Privacy + Polish   | **10** — HITL approval, privacy notice, provider failover, PII in Dashboard, context window, multilingual classifier, budget breakdown, benchmarks, cancellation tokens, email regex | ✅ 7/7 gates | `f4ac623` |

**Total: 31 tickets implemented across 3 sprints, all ~170 audit findings addressed.**

### Post-v1.0 Backlog

The remaining ~50 lower-priority items are tracked in [BACKLOG.md](./BACKLOG.md), including:

- God crate refactor (`brainiak-app-service` L3 layer)
- Dashboard i18n (PT/ES/FR/DE)
- OpenAPI/Swagger specification
- Architecture Decision Records (ADRs)
- Storybook, CONTRIBUTING.md, troubleshooting guide

---

## Sprints 27-28: Restructured to Blockers Only (2026-06-19)

Sprints 27 and 28 were restructured to prioritize only critical blockers and bug fixes.
Non-priority tickets were deferred to the [BACKLOG](./BACKLOG.md) to make room for the
Local AI Gateway roadmap (Sprints 29-37).

| Sprint | Theme                                               | Status     | Tickets                                             |
| ------ | --------------------------------------------------- | ---------- | --------------------------------------------------- |
| **27** | Critical Blockers — Agent Safety & Data Persistence | ⏳ Planned | UX-2702 (Agent Cancellation), UX-2703 (HITL SQLite) |
| **28** | Critical Bug Fix — PII Override                     | ⏳ Planned | UX-2801 (PII Override wiring)                       |

---

## Sprints 29-37: Local AI Gateway Roadmap (2026-06-19)

A 9-sprint roadmap implementing the Brainiak Local AI Gateway — an OpenAI-compatible
local proxy that allows GitHub Copilot BYOK to use Brainiak as a proxy with secret
firewall, context compilation, knowledge graph integration, and smart routing.

**Source plan:** [`brainiak-local-ai-gateway-implementation-plan.md`](./brainiak-local-ai-gateway-implementation-plan.md)

| Sprint | Theme                              | Status  | Tests                                   |
| ------ | ---------------------------------- | ------- | --------------------------------------- |
| **29** | Minimum Compatible Gateway         | ✅ Done | 18 (14 unit + 4 integration)            |
| **30** | Provider Adapters & Capabilities   | ✅ Done | 135 (131 unit + 4 integration)          |
| **31** | Secret Firewall                    | ✅ Done | 135 gateway + 17 storage                |
| **32** | Context Compiler                   | ✅ Done | 72 new tests                            |
| **33** | Conversation Graph                 | ✅ Done | 108 new tests (97 gateway + 11 storage) |
| **34** | Tool Runtime                       | ✅ Done | 50 new tests                            |
| **35** | Observability & Telemetry          | ✅ Done | 24 new tests (21 gateway + 3 storage)   |
| **36** | Smart Routing & Fallback           | ✅ Done | 24 new tests                            |
| **37** | Compatibility Hardening & Security | ✅ Done | 36 new tests                            |

**Roadmap status: ✅ COMPLETE (2026-06-19) — 775 tests passing, clippy clean**

---

## Sprints 38-44: Gateway Pipeline Integration Roadmap

> **Audit Reference:** [Post-Sprint 37 Audit Report](../docs/deprecated/audit/audit-post-sprint-37.md)
> **Overall Audit Score:** 4.7/10 — Excellent module architecture, near-zero runtime orchestration
> **Key Finding:** 13 of 20 pipeline steps are NOT WIRED. Current flow is a 5-step pass-through.

### Pipeline Step Wiring Progression

| Sprint        | Steps Wired         | Cumulative | Theme                                                                        |
| ------------- | ------------------- | ---------- | ---------------------------------------------------------------------------- |
| 37 (baseline) | 0 new               | 5/20       | Pass-through: validate → canonical → PassThroughProvider → sanitize → return |
| 38            | +6 (4,5,9,12,13,16) | 11/20      | GatewayPipeline vertical slice                                               |
| 39            | +5 (6,7,10,18,19)   | 16/20      | Context compilation & graph runtime                                          |
| 40            | +1 (8)              | 17/20      | Policy engine & secret firewall                                              |
| 41            | +2 (11,15)          | 19/20      | Tool runtime & multi-turn tool loop                                          |
| 42            | +1 (14,20)          | 20/20      | Smart routing, fallback & error normalization                                |
| 43            | —                   | 20/20      | Security test suite & Copilot compatibility                                  |
| 44            | —                   | 20/20      | Storage hardening, dashboard & production safety                             |

### Sprint Summary

| #   | Sprint                                 | Theme                                                 | Tickets | Duration     |
| --- | -------------------------------------- | ----------------------------------------------------- | :-----: | ------------ |
| 38  | [GatewayPipeline](./sprint-38/plan.md) | Vertical Slice Integration                            |    7    | 2 weeks      |
| 39  | [Context & Graph](./sprint-39/plan.md) | Context Compilation & Conversation Graph Runtime      |    8    | 2 weeks      |
| 40  | [Policy Engine](./sprint-40/plan.md)   | Policy Engine & Secret Firewall Integration           |    8    | 2 weeks      |
| 41  | [Tool Runtime](./sprint-41/plan.md)    | Tool Runtime & Multi-Turn Tool Loop                   |    6    | 2 weeks      |
| 42  | [Smart Routing](./sprint-42/plan.md)   | Smart Routing, Fallback & Error Normalization         |    7    | 2 weeks      |
| 43  | [Security Tests](./sprint-43/plan.md)  | Security Test Suite & Copilot Compatibility Hardening |    7    | 2 weeks      |
| 44  | [Storage & Prod](./sprint-44/plan.md)  | Storage Hardening, Dashboard & Production Safety      |    8    | 2 weeks      |
|     | **Total**                              |                                                       | **51**  | **14 weeks** |

### Audit Score Progression

| Area                      | Sprint 37  | Target after Sprint 44 |
| ------------------------- | :--------: | :--------------------: |
| Architecture              |   8.5/10   |         9.0/10         |
| Module Design             |   8.0/10   |         9.0/10         |
| Runtime Integration       |   3.5/10   |       **9.5/10**       |
| Security Model            |   5.0/10   |       **9.0/10**       |
| Provider Capability Layer |   5.5/10   |       **9.0/10**       |
| Context/Graph Engine      |   2.0/10   |       **9.0/10**       |
| Tool Runtime              |   4.0/10   |       **9.0/10**       |
| Telemetry & Observability |   4.2/10   |       **9.0/10**       |
| Copilot Compatibility     |   7.0/10   |       **9.5/10**       |
| Policy & Safety           |   5.9/10   |       **9.0/10**       |
| Storage & Persistence     |   5.0/10   |       **9.0/10**       |
| Test Coverage             |   6.5/10   |       **9.0/10**       |
| **Overall**               | **4.7/10** |       **9.2/10**       |

**Roadmap status: ⏳ PLANNED (2026-06-20) — 7 sprints, 51 tickets, 14 weeks**

---

## Sprint 50: Brainiak Terminal Shell

Sprint 50 builds the `brainiak-terminal` binary — a standalone Rust binary wrapping the native shell (pwsh, bash, zsh) with:

- **Real-time mirror logs** — All terminal output is logged to `%TEMP%/brainiak-terminals/{id}.log`
- **Background process management** — Run commands in background with PID tracking
- **Structured output search** — Filter by lines, text, stream, and timestamp
- **Process lifecycle control** — List and stop running sessions
- **Interactive shell mode** — REPL with built-in commands

### Architecture

```
VS Code Copilot LLM → MCP Server (brainiak-mcp)
                        ├── terminal_run()
                        ├── terminal_output()
                        ├── terminal_list()
                        └── terminal_stop()
                              │
                    spawn     ↓
                   brainiak-terminal (binary)
                        │
                        ↓
                   Native Shell (pwsh/bash/zsh)
                        │
                        ↓
                   Mirror Log Files
                   /tmp/brainiak-terminals/
```

### Tickets

| ID      | Title                                                    | Status      |
| ------- | -------------------------------------------------------- | ----------- |
| UX-5001 | Create brainiak-terminal Crate Skeleton                  | ✅ Complete |
| UX-5002 | Implement run Subcommand with Mirror Logs                | ✅ Complete |
| UX-5003 | Implement output Subcommand with Structured Search       | ✅ Complete |
| UX-5004 | Implement list and stop Subcommands                      | ✅ Complete |
| UX-5005 | Implement Interactive shell Mode                         | ✅ Complete |
| UX-5006 | Register MCP Terminal Tools (Replace run_task)           | ✅ Complete |
| UX-5007 | Replace Gateway run_command with terminal_run Delegation | ✅ Complete |
| UX-5008 | Install Script and PATH Registration                     | ✅ Complete |
| UX-5009 | Mark BYOK Bridge as Blocked + Update Sprint README       | ✅ Complete |

---

## Sprints 45-49: Tool Audit Remediation

Sprints 45-49 address all findings from the [Tool Audit Report](../audits/deprecated/tool-audit-report.md). The remediation covers:

- **Sprint 45** — Critical security fixes (path traversal, secret policy, staging directory, dead code elimination)
- **Sprint 46** — Performance fixes (OnceLock registry cache, Arc<IndexOutput>, StoragePool, spawn_blocking, unified schemas)
- **Sprint 47** — Security hardening (command allowlist, path traversal hardening, workspace root enforcement, HMAC tokens, gateway-MCP bridge, YAML profiles)
- **Sprint 48** — Test coverage (tests for all 31 MCP tools, integration tests, bug fixes, dead code cleanup, BM25 cache)
- **Sprint 49** — Documentation, polish, and final hardening (description fixes, unified error model, missing tools, performance optimizations, architecture docs, staging permissions, pattern limits)

| Sprint | Theme                                   | Status      | Plan                                   |
| ------ | --------------------------------------- | ----------- | -------------------------------------- |
| 45     | Critical Security & Bug Fixes           | ✅ Complete | [sprint-45/plan.md](sprint-45/plan.md) |
| 46     | Performance Critical Fixes              | ✅ Complete | [sprint-46/plan.md](sprint-46/plan.md) |
| 47     | Security Hardening & Architecture       | ✅ Complete | [sprint-47/plan.md](sprint-47/plan.md) |
| 48     | Test Coverage & Code Quality            | ✅ Complete | [sprint-48/plan.md](sprint-48/plan.md) |
| 49     | Documentation, Polish & Final Hardening | ✅ Complete | [sprint-49/plan.md](sprint-49/plan.md) |
| 50     | Brainiak Terminal Shell                 | ✅ Complete | [sprint-50/plan.md](sprint-50/plan.md) |

---

## Sprints 51-56: Pre-Beta Remediation

The pre-beta audit (2026-07-03) identified findings across security, architecture, performance, DevOps, and documentation. Sprints 51-56 address all 36 action items from the audit report.

### Audit Summary

| Area               | Critical         | High                  | Medium           | Low |
| ------------------ | ---------------- | --------------------- | ---------------- | --- |
| Security           | 4                | 5                     | 6                | 4   |
| Architecture       | —                | 3 layering violations | 2 DRY violations | 2   |
| Performance        | 3                | 5                     | —                | —   |
| DevOps             | 2                | 5                     | 2                | —   |
| Documentation      | 7 missing docs   | 4 inconsistencies     | —                | —   |
| Stubs/Placeholders | 6 critical stubs | 6 TODOs               | —                | —   |

### Sprint Summary

| Sprint | Theme                            | Tickets             | Duration | Focus                                                                               |
| ------ | -------------------------------- | ------------------- | -------- | ----------------------------------------------------------------------------------- |
| 51     | Security Critical Fixes          | UX-5101–UX-5108 (8) | 1 week   | Eliminate 4 critical + 5 high security vulnerabilities                              |
| 52     | Stub Elimination                 | UX-5201–UX-5206 (6) | 2 weeks  | Replace 6 critical stubs (tree-sitter, HNSW, ONNX, DistilBERT, CLI profiles, docs)  |
| 53     | Performance & Scalability        | UX-5301–UX-5308 (8) | 2 weeks  | Connection pool, index cache, async bridge, SQLite tuning, parallel indexer         |
| 54     | DevOps & Distribution            | UX-5401–UX-5407 (7) | 1 week   | Release workflow, Docker, dashboard tests, version alignment, Dependabot            |
| 55     | Documentation Completeness       | UX-5501–UX-5508 (8) | 1 week   | REST API reference, dashboard/desktop/sync guides, CONTRIBUTING.md, troubleshooting |
| 56     | Architecture Cleanup & Beta Gate | UX-5601–UX-5608 (8) | 1 week   | Remove deprecated code, shared tool schema, L3 app-service, beta gate               |

**Total: 45 tickets across 6 sprints (8 weeks)**

### Remediation Flow

```
Sprint 51 (Security) → Sprint 52 (Stubs) → Sprint 53 (Performance)
    → Sprint 54 (DevOps) → Sprint 55 (Docs) → Sprint 56 (Cleanup + Beta Gate)
```

### Beta Gate Criteria

Sprint 56 includes a final `scripts/beta-gate.ps1` that validates:

1. ✅ Zero critical/high security vulnerabilities
2. ✅ Zero stubs/placeholders
3. ✅ API handles 100+ concurrent RPS
4. ✅ Docker image builds and runs
5. ✅ Dashboard has ≥10 tests
6. ✅ All documentation complete
7. ✅ No deprecated code
8. ✅ All versions aligned
9. ✅ `pwsh -File scripts/health-check.ps1` exits 0

