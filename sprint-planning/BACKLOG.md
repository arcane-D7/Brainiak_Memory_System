# Post-v1.0 Backlog

> **Date:** 2026-06-13
> **Source:** Multi-agent audit (Sprint 20) — items deferred from sprints 23-25

---

## Architecture

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| God crate refactor: create `brainiak-app-service` (L3) | 3 sprints | HIGH | API goes from 14 deps to 2 |
| `brainiak-core` slimming: move domain entities to `brainiak-domain` | 1 sprint | MEDIUM | Core <200 lines target |
| `brainiak-security` crate: move crypto/pii/tls from core | 1 sprint | MEDIUM | L1 crate for all security |
| CLI god binary refactor: depend on app-service | 1 sprint | MEDIUM | CLI goes from 20 deps to 2 |

## Documentation

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| OpenAPI/Swagger specification (35+ endpoints) | 2 sprints | HIGH | Required for production deployment review |
| Architecture Decision Records (ADRs) | 1 sprint | MEDIUM | Key decisions: Rust, SQLite, MCP, AES-GCM, BM25+cosine+RRF |
| REST API reference documentation | 1 sprint | MEDIUM | Currently only in code comments |
| Dashboard documentation with screenshots | 1 sprint | MEDIUM | 17 pages undocumented |
| Troubleshooting guide / FAQ | 0.5 sprint | MEDIUM | Common issues and solutions |
| CONTRIBUTING.md with security guidelines | 0.5 sprint | MEDIUM | External contributor onboarding |
| Migration guide for version upgrades | 0.5 sprint | LOW | Breaking changes documentation |
| Performance guide | 0.5 sprint | LOW | Workspace size limits, indexing expectations |

## Frontend

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| Dashboard i18n full implementation (PT, ES, FR, DE) | 2 sprints | MEDIUM | ~700 strings, translation infrastructure |
| Storybook for component documentation | 1 sprint | LOW | Visual regression testing |
| Drag-and-drop for workspace creation | 0.5 sprint | LOW | Desktop UX enhancement |
| Window state persistence in Tauri | 0.5 sprint | LOW | Size/position restore |
| Node label truncation in graph (24 chars) | 0.5 sprint | LOW | Visualization polish |
| Keyboard shortcuts (Cmd+K, Cmd+,) | 0.5 sprint | LOW | Power user feature |

## Backend

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| SafeCoder runtime "no delete" enforcement | 0.5 sprint | LOW | Agent safety, low occurrence likelihood |
| Per-workspace ContextBudget configurability | 0.5 sprint | LOW | Current defaults work for most users |
| TrustLevel enforcement in policy engine | 1 sprint | MEDIUM | Multi-user feature, not yet needed |
| Session timeout and MFA support | 1 sprint | LOW | Enterprise feature |
| React Query for server state management | 1 sprint | MEDIUM | Eliminates manual useWorkspaceSync polling |

## Agent & AI

| Item | Effort | Priority | Notes |
|------|--------|----------|-------|
| Embedding-based intent classification | 2 sprints | MEDIUM | Replaces all keyword lists, supports 100+ languages |
| DistilBERT-ONNX for neural intent | 2 sprints | LOW | Beyond heuristic + embedding |
| AI-specific telemetry schema (cost, latency per provider) | 0.5 sprint | MEDIUM | Per-provider token tracking |
| LLM-generated episode summaries | 1 sprint | MEDIUM | Enhances consolidation quality |