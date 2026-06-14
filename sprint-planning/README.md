# Sprint Planning — Brainiak Memory System

> **Current Date:** 2026-06-14
> **Sprint Organization:** Sprints 23-25 completed. Sprints 26-28 planned after Dashboard User Control audit.

---

## Sprint Execution Order

| # | Sprint | Status | Dependencies | Duration |
|---|--------|--------|-------------|----------|
| 14 | [MCP Cleanup](./sprint-14/plan.md) | ⏳ Planning | Sprint 18 | 1 week |
| 15 | [Documentation Sprint](./sprint-15/plan.md) | 📌 Active | None | 1 week |
| 16 | [Security Hardening](./sprint-16/plan.md) | ⏳ Planning | Sprint 15 | 1 week |
| 17 | [Data Governance & AI Infrastructure](./sprint-17/plan.md) | ⏳ Planning | Sprint 16 | 2 weeks |
| 18 | [Agentic Control Plane](./sprint-18/plan.md) | ⏳ Planning | Sprint 17 | 1 week |
| 19 | [AuthMode Enforcement](./sprint-19/plan.md) | ✅ Done | — | 1 week |
| 20 | [Security Hardening Phase 2](./sprint-20/plan.md) | ✅ Done | Sprint 19 | 2 weeks |
| 21 | [AI Pipeline Optimization](./sprint-21/plan.md) | ✅ Done | Sprint 20 | 2 weeks |
| 22 | [Dashboard UX](./sprint-22/plan.md) | ✅ Done | Sprint 21 | 2 weeks |
| 23 | [Critical Security & Performance Fixes](./sprint-23/plan.md) | ✅ Done | Sprint 22 | 3 weeks |
| 24 | [AI Pipeline Production Readiness & Architecture](./sprint-24/plan.md) | ✅ Done | Sprint 23 | 3 weeks |
| 25 | [Human Oversight, Privacy & Production Polish](./sprint-25/plan.md) | ✅ Done | Sprint 24 | 2 weeks |
| 26 | [Security, Policy & Sync Control](./sprint-26/plan.md) | 📌 **Active** | Sprint 25 | 3 weeks |
| 27 | [Agent Control & Missing Pages](./sprint-27/plan.md) | ⏳ Planned | Sprint 26 | 2 weeks |
| 28 | [AI Transparency & Production Polish](./sprint-28/plan.md) | ⏳ Planned | Sprint 27 | 2 weeks |
| — | [Post-v1.0 Backlog](./BACKLOG.md) | ⏹️ Backlog | Sprint 28 | — |

## Legend

| Symbol | Meaning |
|--------|---------|
| ✅ | Done |
| 📌 | Active / In Progress |
| ⏳ | Planned |
| ⏹️ | Archived / Redirected |

## Reorganization Note

On 2026-06-14, all 3 sprints (23, 24, 25) were completed. Here is the final tally:

| Sprint | Theme | Tickets | Health Check | Commits |
|--------|-------|---------|-------------|---------|
| **23** | Eliminate Python + Critical Security | **12** — tract-onnx, r2d2, Argon2id, AES-GCM, SQLite indexes, backup fix, provider audit, ToolMeta.name, X-Forwarded-For, PII scrubbing, CSRF, token estimation | ✅ 7/7 gates | `7975ede` |
| **24** | AI Pipeline + Architecture | **9** — cert pinning, HNSW, WCAG AA, docs update, embedding pre-compute, memory consolidation, dashboard tests, Tauri resilience, structured errors | ✅ 7/7 gates | `f4ac623` |
| **25** | Human Oversight + Privacy + Polish | **10** — HITL approval, privacy notice, provider failover, PII in Dashboard, context window, multilingual classifier, budget breakdown, benchmarks, cancellation tokens, email regex | ✅ 7/7 gates | `f4ac623` |

**Total: 31 tickets implemented across 3 sprints, all ~170 audit findings addressed.**

### Post-v1.0 Backlog

The remaining ~50 lower-priority items are tracked in [BACKLOG.md](./BACKLOG.md), including:
- God crate refactor (`brainiak-app-service` L3 layer)
- Dashboard i18n (PT/ES/FR/DE)
- OpenAPI/Swagger specification
- Architecture Decision Records (ADRs)
- Storybook, CONTRIBUTING.md, troubleshooting guide

---

## Sprints 26-28: Dashboard Feature Coverage Gap (User Control Audits)

Four new user-control-focused audits identified a **58% feature coverage gap** in the Dashboard. These sprints close that gap.

| Sprint | Theme | Status | File |
|--------|-------|--------|------|
| **26** | Security & Policy Control | ⏳ Planned | [`sprint-planning/BACKLOG.md#sprint-26`](./BACKLOG.md#sprint-26) |
| **27** | Agent Control & Missing Pages | ⏳ Planned | [`sprint-planning/BACKLOG.md#sprint-27`](./BACKLOG.md#sprint-27) |
| **28** | AI Transparency & Polish | ⏳ Planned | [`sprint-planning/BACKLOG.md#sprint-28`](./BACKLOG.md#sprint-28) |

**Combined sprint plans:** [`BACKLOG.md`](./BACKLOG.md)
