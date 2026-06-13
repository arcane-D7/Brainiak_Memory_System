# Sprint Planning — Brainiak Memory System

> **Current Date:** 2026-06-13
> **Sprint Organization:** Sprints 14-18 reordered by priority on 2026-06-11. Sprints 21-22 completed on 2026-06-12. Sprints 23-25 planned after comprehensive multi-agent audit.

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
| 23 | [Critical Security & Performance Fixes](./sprint-23/plan.md) | 📌 **Active** | Sprint 22 | 3 weeks |
| 24 | [AI Pipeline Production Readiness & Architecture](./sprint-24/plan.md) | ⏳ Planning | Sprint 23 | 3 weeks |
| 25 | [Human Oversight, Privacy & Production Polish](./sprint-25/plan.md) | ⏳ Planning | Sprint 24 | 2 weeks |
| — | [Post-v1.0 Backlog](./BACKLOG.md) | ⏹️ Backlog | Sprint 25 | — |

## Legend

| Symbol | Meaning |
|--------|---------|
| ✅ | Done |
| 📌 | Active / In Progress |
| ⏳ | Planned |
| ⏹️ | Archived / Redirected |

## Reorganization Note

On 2026-06-13, after verifying git history (sprints 21-22 confirmed completed via commits `e7b504b`, `22cf991`, `bfdf7bb`), sprints 23-25 were created based on the multi-agent audit findings, prioritized by severity. A comprehensive mapping of all ~170 audit findings was performed to ensure complete coverage.

### Coverage Summary

| Sprint | Findings Covered | Theme |
|--------|-----------------|-------|
| 23 | **12 tickets / ~50 findings** | Eliminate Python + all CRITICAL security items |
| 24 | **9 tickets / ~40 findings** | AI pipeline hardening + WCAG AA + docs + error handling |
| 25 | **10 tickets / ~30 findings** | Human oversight + privacy + benchmarks + remaining items |
| BACKLOG | **~50 items** | Post-v1.0: god crate, i18n, ADRs, OpenAPI, Storybook |
