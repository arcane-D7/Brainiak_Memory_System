# Sprint Planning — Brainiak Memory System

> **Current Date:** 2026-06-20
> **Sprint Organization:** Sprints 23-26 completed. Sprints 27-28 restructured to blockers only. Sprints 29-37 Local AI Gateway roadmap — ALL COMPLETE. Sprints 38-44 Gateway Pipeline Integration — PLANNED (based on Post-Sprint 37 Audit).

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
| 26 | [Security, Policy & Sync Control](./sprint-26/plan.md) | ✅ Done | Sprint 25 | 2 weeks |
| 27 | [Critical Blockers — Agent Safety & Data Persistence](./sprint-27/plan.md) | ⏳ Planned (restructured) | Sprint 26 | 1 week |
| 28 | [Critical Bug Fix — PII Override](./sprint-28/plan.md) | ⏳ Planned (restructured) | Sprint 27 | 3 days |
| 29 | [Local AI Gateway — Minimum Compatible Gateway](./sprint-29/plan.md) | ✅ Done | Sprint 28 | 2 weeks |
| 30 | [Local AI Gateway — Provider Adapters & Capabilities](./sprint-30/plan.md) | ✅ Done | Sprint 29 | 2 weeks |
| 31 | [Local AI Gateway — Secret Firewall](./sprint-31/plan.md) | ✅ Done | Sprint 30 | 2 weeks |
| 32 | [Local AI Gateway — Context Compiler](./sprint-32/plan.md) | ✅ Done | Sprint 31 | 2 weeks |
| 33 | [Local AI Gateway — Conversation Graph](./sprint-33/plan.md) | ✅ Done | Sprint 32 | 2 weeks |
| 34 | [Local AI Gateway — Tool Runtime](./sprint-34/plan.md) | ✅ Done | Sprint 33 | 2 weeks |
| 35 | [Local AI Gateway — Observability & Telemetry](./sprint-35/plan.md) | ✅ Done | Sprint 34 | 2 weeks |
| 36 | [Local AI Gateway — Smart Routing & Fallback](./sprint-36/plan.md) | ✅ Done | Sprint 35 | 2 weeks |
| 37 | [Local AI Gateway — Compatibility Hardening & Security](./sprint-37/plan.md) | ✅ Done | Sprint 36 | 2 weeks |
| 38 | [GatewayPipeline — Vertical Slice Integration](./sprint-38/plan.md) | ⏳ Planned | Sprint 37 | 2 weeks |
| 39 | [Context Compilation & Conversation Graph Runtime](./sprint-39/plan.md) | ⏳ Planned | Sprint 38 | 2 weeks |
| 40 | [Policy Engine & Secret Firewall Integration](./sprint-40/plan.md) | ⏳ Planned | Sprint 39 | 2 weeks |
| 41 | [Tool Runtime & Multi-Turn Tool Loop](./sprint-41/plan.md) | ⏳ Planned | Sprint 40 | 2 weeks |
| 42 | [Smart Routing, Fallback & Error Normalization](./sprint-42/plan.md) | ⏳ Planned | Sprint 41 | 2 weeks |
| 43 | [Security Test Suite & Copilot Compatibility Hardening](./sprint-43/plan.md) | ⏳ Planned | Sprint 42 | 2 weeks |
| 44 | [Storage Hardening, Dashboard & Production Safety](./sprint-44/plan.md) | ⏳ Planned | Sprint 43 | 2 weeks |
| — | [Post-v1.0 Backlog](./BACKLOG.md) | ⏹️ Backlog | Sprint 44 | — |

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

## Sprints 27-28: Restructured to Blockers Only (2026-06-19)

Sprints 27 and 28 were restructured to prioritize only critical blockers and bug fixes.
Non-priority tickets were deferred to the [BACKLOG](./BACKLOG.md) to make room for the
Local AI Gateway roadmap (Sprints 29-37).

| Sprint | Theme | Status | Tickets |
|--------|-------|--------|---------|
| **27** | Critical Blockers — Agent Safety & Data Persistence | ⏳ Planned | UX-2702 (Agent Cancellation), UX-2703 (HITL SQLite) |
| **28** | Critical Bug Fix — PII Override | ⏳ Planned | UX-2801 (PII Override wiring) |

---

## Sprints 29-37: Local AI Gateway Roadmap (2026-06-19)

A 9-sprint roadmap implementing the Brainiak Local AI Gateway — an OpenAI-compatible
local proxy that allows GitHub Copilot BYOK to use Brainiak as a proxy with secret
firewall, context compilation, knowledge graph integration, and smart routing.

**Source plan:** [`brainiak-local-ai-gateway-implementation-plan.md`](./brainiak-local-ai-gateway-implementation-plan.md)

| Sprint | Theme | Status | Tests |
|--------|-------|--------|-------|
| **29** | Minimum Compatible Gateway | ✅ Done | 18 (14 unit + 4 integration) |
| **30** | Provider Adapters & Capabilities | ✅ Done | 135 (131 unit + 4 integration) |
| **31** | Secret Firewall | ✅ Done | 135 gateway + 17 storage |
| **32** | Context Compiler | ✅ Done | 72 new tests |
| **33** | Conversation Graph | ✅ Done | 108 new tests (97 gateway + 11 storage) |
| **34** | Tool Runtime | ✅ Done | 50 new tests |
| **35** | Observability & Telemetry | ✅ Done | 24 new tests (21 gateway + 3 storage) |
| **36** | Smart Routing & Fallback | ✅ Done | 24 new tests |
| **37** | Compatibility Hardening & Security | ✅ Done | 36 new tests |

**Roadmap status: ✅ COMPLETE (2026-06-19) — 775 tests passing, clippy clean**

---

## Sprints 38-44: Gateway Pipeline Integration Roadmap

> **Audit Reference:** [Post-Sprint 37 Audit Report](../docs/audit/audit-post-sprint-37.md)
> **Overall Audit Score:** 4.7/10 — Excellent module architecture, near-zero runtime orchestration
> **Key Finding:** 13 of 20 pipeline steps are NOT WIRED. Current flow is a 5-step pass-through.

### Pipeline Step Wiring Progression

| Sprint | Steps Wired | Cumulative | Theme |
|--------|-------------|------------|-------|
| 37 (baseline) | 0 new | 5/20 | Pass-through: validate → canonical → PassThroughProvider → sanitize → return |
| 38 | +6 (4,5,9,12,13,16) | 11/20 | GatewayPipeline vertical slice |
| 39 | +5 (6,7,10,18,19) | 16/20 | Context compilation & graph runtime |
| 40 | +1 (8) | 17/20 | Policy engine & secret firewall |
| 41 | +2 (11,15) | 19/20 | Tool runtime & multi-turn tool loop |
| 42 | +1 (14,20) | 20/20 | Smart routing, fallback & error normalization |
| 43 | — | 20/20 | Security test suite & Copilot compatibility |
| 44 | — | 20/20 | Storage hardening, dashboard & production safety |

### Sprint Summary

| # | Sprint | Theme | Tickets | Duration |
|---|--------|-------|:-------:|----------|
| 38 | [GatewayPipeline](./sprint-38/plan.md) | Vertical Slice Integration | 7 | 2 weeks |
| 39 | [Context & Graph](./sprint-39/plan.md) | Context Compilation & Conversation Graph Runtime | 8 | 2 weeks |
| 40 | [Policy Engine](./sprint-40/plan.md) | Policy Engine & Secret Firewall Integration | 8 | 2 weeks |
| 41 | [Tool Runtime](./sprint-41/plan.md) | Tool Runtime & Multi-Turn Tool Loop | 6 | 2 weeks |
| 42 | [Smart Routing](./sprint-42/plan.md) | Smart Routing, Fallback & Error Normalization | 7 | 2 weeks |
| 43 | [Security Tests](./sprint-43/plan.md) | Security Test Suite & Copilot Compatibility Hardening | 7 | 2 weeks |
| 44 | [Storage & Prod](./sprint-44/plan.md) | Storage Hardening, Dashboard & Production Safety | 8 | 2 weeks |
| | **Total** | | **51** | **14 weeks** |

### Audit Score Progression

| Area | Sprint 37 | Target after Sprint 44 |
|------|:---:|:---:|
| Architecture | 8.5/10 | 9.0/10 |
| Module Design | 8.0/10 | 9.0/10 |
| Runtime Integration | 3.5/10 | **9.5/10** |
| Security Model | 5.0/10 | **9.0/10** |
| Provider Capability Layer | 5.5/10 | **9.0/10** |
| Context/Graph Engine | 2.0/10 | **9.0/10** |
| Tool Runtime | 4.0/10 | **9.0/10** |
| Telemetry & Observability | 4.2/10 | **9.0/10** |
| Copilot Compatibility | 7.0/10 | **9.5/10** |
| Policy & Safety | 5.9/10 | **9.0/10** |
| Storage & Persistence | 5.0/10 | **9.0/10** |
| Test Coverage | 6.5/10 | **9.0/10** |
| **Overall** | **4.7/10** | **9.2/10** |

**Roadmap status: ⏳ PLANNED (2026-06-20) — 7 sprints, 51 tickets, 14 weeks**
