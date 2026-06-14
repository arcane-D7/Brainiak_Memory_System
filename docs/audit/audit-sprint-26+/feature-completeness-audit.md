# Brainiak Memory System — Feature Completeness Audit

**Date**: 2026-06-14
**Auditor**: SE: Architect
**Scope**: Dashboard ↔ Backend capability matrix (18 feature areas)
**Pages**: 18 | **API Routes**: ~45 | **Backend Tables**: ~30

---

## Executive Summary

### Dashboard Feature Coverage: ~58%

| Metric | Value |
|--------|-------|
| Backend API Endpoints | ~45 routes |
| Dashboard Pages | 18 pages |
| Fully Covered Features | 9 / 18 (50%) |
| Partially Covered | 4 / 18 (22%) |
| Not Covered / CLI-Only | 5 / 18 (28%) |
| **Critical Gaps** | 5 HIGH-severity areas |

The Brainiak Dashboard provides solid coverage for **core operations** (workspaces, providers, subagents, context packs, memory browsing, knowledge graph, conversations, tech stack, skills, backup, audit, approval queue). However, significant gaps exist in **security hardening**, **multi-device sync**, **sandbox task management**, **MCP tool control**, and **telemetry/privacy controls**.

---

## 1. Feature Area Coverage Matrix

| # | Area | Backend Status | Dashboard Status | Coverage | Severity |
|---|------|---------------|-----------------|----------|----------|
| 1 | Workspace mgmt | Full CRUD + projects + api-key | ✅ Full (list, create, delete) | 80% | LOW |
| 2 | Provider config | Add/remove/test/models | ✅ Full | 90% | LOW |
| 3 | Subagent profiles | Create/edit/delete/IDE files | ⚠️ Partial (list + IDE export only) | 40% | HIGH |
| 4 | Memory mgmt | Episodes/facts/events + search + delete | ⚠️ Partial (browse only, no delete) | 60% | MEDIUM |
| 5 | Context pack | Generate with budget/PII/sensitivity | ✅ Full | 90% | LOW |
| 6 | Knowledge graph | Nodes/edges with filters | ✅ Full with 2D force-graph | 85% | LOW |
| 7 | Conversations | Import/browse/delete | ⚠️ Partial (browse only, no delete UI) | 60% | MEDIUM |
| 8 | Tech stack | Analyze workspace dependencies | ✅ Full | 90% | LOW |
| 9 | Backup & restore | Create/restore/verify | ✅ Full | 85% | LOW |
| 10 | Audit trail | View events | ⚠️ Partial (list only, no filters/export) | 40% | HIGH |
| 11 | Security | Password/policy/API key | ❌ Minimal (read-only policy table) | 10% | CRITICAL |
| 12 | Settings | Startup/terminal/theme/i18n | ⚠️ Partial (theme ok, others static) | 50% | MEDIUM |
| 13 | Desktop/Tauri | Tray/window/native features | ❌ None (web-view only) | 5% | MEDIUM |
| 14 | Sync | 5 providers (Supabase/Turso/Neon/PlanetScale/MongoDB) | ❌ No page exists | 0% | HIGH |
| 15 | Sandbox | Custom tasks with timeout/validation | ❌ No page exists | 0% | MEDIUM |
| 16 | Agent control | Approval queue + managed agents | ⚠️ Partial (approval queue only) | 30% | HIGH |
| 17 | Telemetry | Session events/opt-in/clear | ⚠️ Partial (toggle may not persist) | 40% | MEDIUM |
| 18 | Workflow skills | CRUD for skills | ✅ Full | 90% | LOW |

---

## 2. Critical Gaps (HIGH Severity)

### Gap 1: Security Policy Editor — Dashboard: 10% coverage
- Backend has full `WorkspacePolicy` with 12 configurable fields
- Dashboard SecurityPage shows a **static HTML table** with no edit capability
- No UI for: tool allow/deny lists, file access rules, provider approval, HITL toggle, sensitivity levels

### Gap 2: Multi-device Sync — Dashboard: 0% coverage
- Backend supports 5 providers: Supabase, Turso, Neon, PlanetScale, MongoDB Atlas
- Zero Dashboard UI for sync configuration
- CLI-only feature — inaccessible to non-technical users

### Gap 3: Subagent Profile Editing — Dashboard: 40% coverage
- Backend supports full CRUD with tool deny lists and provider assignments
- Dashboard only lists profiles and generates IDE files
- No create/edit/delete in UI

### Gap 4: Audit Trail — Dashboard: 40% coverage
- Backend stores full audit events per workspace
- Dashboard shows raw list with no filters, no date range, no event type filter, no export
- Cannot filter by workspace, event type, date, or actor

### Gap 5: Agent Control — Dashboard: 30% coverage
- Approval Queue page exists (HITL)
- No agent run history page
- No agent cancellation
- No per-agent configuration (max_steps, provider selection, tool lists)

---

## 3. Missing Pages (Backend-ready, no Dashboard)

| Page Needed | Backend Support | Priority |
|------------|----------------|----------|
| **Sync Configuration** | 5 providers, push/pull/status endpoints | HIGH |
| **Sandbox Tasks** | Full custom task CRUD with validation | MEDIUM |
| **Agent Run History** | Full `AgentRunResult` with step traces | HIGH |
| **Policy Editor** | 12-field WorkspacePolicy struct | HIGH |
| **MCP Tool Inspector** | 31+ tools registered | LOW |

---

## 4. Missing Controls on Existing Pages

| Page | Missing Control | Backend API Exists? |
|------|----------------|---------------------|
| Memory Browser | Delete episode button | ✅ DELETE endpoint |
| Conversations | Delete conversation button | ✅ DELETE endpoint |
| Knowledge | Delete fact button | ✅ DELETE endpoint |
| Security | Policy edit form | ✅ Full WorkspacePolicy |
| Settings | Per-workspace budget | ✅ ContextBudget |
| Settings | Embedding model selection | ✅ OnnxEmbeddingPipeline |
| Providers | Secret rotation | ✅ crypto.rs encrypt/decrypt |
| Audit | Filter by type/date/workspace | ✅ SQLite queryable |
| Audit | Export audit log | ❌ Not implemented |
| Backup | Verify backup integrity | ⚠️ Partial (HMAC exists) |

---

## 5. Recommendations

### Sprint 26: Security & Policy Control
1. Build Policy Editor page (tool allow/deny, HITL toggle, provider approval, sensitivity levels)
2. Add Sync Configuration page
3. Add Agent Run History page
4. Add delete buttons to Memory Browser, Conversations, Knowledge pages
5. Upgrade Audit trail with filters and export

### Sprint 27: Subagent & Desktop
6. Add Subagent create/edit/delete UI
7. Add Sandbox Tasks page
8. Add per-workspace API key management to Security page
9. Add telemetry viewer to Settings
10. Wire telemetry toggle to backend

### Sprint 28: Polish
11. Add confirmation dialogs to ALL destructive actions
12. Add MCP Tool Inspector page
13. Add provider secret rotation UI
14. Add data retention/export settings