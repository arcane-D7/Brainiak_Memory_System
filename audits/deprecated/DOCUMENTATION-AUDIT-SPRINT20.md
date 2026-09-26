# Documentation Audit — Brainiak Memory System (Sprint 20)

> **Date:** 2026-06-13
> **Auditor:** SE: Tech Writer
> **Scope:** All 16 documentation files in docs/, README.md, .github/copilot-instructions.md
> **Version Audited:** v0.3.0-sprint20

---

## Executive Summary

The Brainiak Memory System has extensive documentation (16 files) covering architecture, security, CLI, MCP tools, and operational procedures. The documentation is well-structured and technically accurate in most areas. However, this audit reveals significant freshness gaps — several documents are outdated relative to the current codebase, and critical features lack any documentation.

**Overall Grade: B-**

---

## 1. Documentation Strengths
- Comprehensive coverage: 16 documents covering architecture, security, CLI, MCP tools, backup, providers, subagents, and workspace isolation
- Well-structured: Clear headings, consistent formatting, good use of code blocks and tables
- Technical depth: Architecture.md provides crate dependency diagrams and layer responsibilities
- Security model: Security-model.md is thorough with threat model, policy engine, and rate limiting details
- MCP tools documented: All 26 tools with input/output examples in mcp-tools.md
- CLI reference: Comprehensive command listing with descriptions

---

## 2. Specific Inaccuracies Found

### 2.1 architecture.md — OUTDATED CRATE LIST
- Issue: Documents 20 crates but the workspace now has 25 crates
- Missing: brainiak-bitnet, brainiak-conversations, brainiak-techstack, brainiak-ast, brainiak-sandbox

### 2.2 mcp-tools.md — MISSING TOOLS
- Issue: Documents 26 tools but the actual ToolRegistry has 31+ tools
- Missing: run_health_checks, configure_subagent, get_related_tests, consolidate_memory, and internal tools

### 2.3 cli-reference.md — OUTDATED COMMANDS
- Issue: Missing several CLI subcommands that exist in main.rs
- Missing: brainiak sync, brainiak project, brainiak config, brainiak doctor, brainiak smoke-test, brainiak release-check

### 2.4 security-model.md — PARTIALLY OUTDATED
- Issue: Documents PII scanner as "planned" but it's now implemented in Sprint 20
- Issue: Documents certificate pinning as "future work" but it's now implemented (though stub)

### 2.5 getting-started.md — MISSING DASHBOARD SETUP
- Issue: Documents CLI-only setup flow; doesn't mention the dashboard or Tauri desktop app
- Issue: No mention of brainiak dashboard command

### 2.6 backup-and-restore.md — MISSING ENCRYPTION DETAILS
- Issue: Documents backup/restore procedures but doesn't mention AES-256-GCM encryption
- Issue: No mention of key management or icacls permissions

### 2.7 README.md — OUTDATED FEATURE LIST
- Issue: Doesn't mention dashboard, Tauri desktop, or multi-device sync
- Issue: Version shown as v0.3.0-alpha but build-meta.json shows build 3

---

## 3. Missing Documentation
- No Architecture Decision Records (ADRs)
- No REST API reference documentation (35+ endpoints undocumented)
- No OpenAPI/Swagger specification
- No dashboard documentation (17 pages, no screenshots or walkthroughs)
- No CONTRIBUTING.md
- No guide for adding new MCP tools, API endpoints, or dashboard pages
- No troubleshooting guide or FAQ
- No migration guide for version upgrades
- No performance guide

---

## 4. Freshness Assessment

| Document | Status |
|----------|--------|
| architecture.md | OUTDATED — 25 crates, doc says 20 |
| security-model.md | PARTIALLY OUTDATED |
| memory-engine.md | Appears current |
| retrieval-engine.md | Appears current |
| mcp-tools.md | OUTDATED — missing 5+ tools |
| cli-reference.md | OUTDATED — missing 6+ commands |
| getting-started.md | OUTDATED — no dashboard mention |
| backup-and-restore.md | OUTDATED — no encryption details |
| provider-templates.md | Appears current |
| subagent-setup.md | Appears current |
| subagents-reference.md | Appears current |
| workspace-isolation.md | Appears current |
| online-only-warning.md | Appears current |
| mcp-action-plan.md | Current (dated 2026-06-08) |

No document has a last-updated date or version marker.

---

## 5. Terminology Inconsistencies
- "Context pack" vs "context" used interchangeably
- "Subagent" vs "agent profile" vs "agent role" used inconsistently
- "MCP tool" vs "tool" vs "handler" used interchangeably
- "Workspace" vs "project" distinction not clearly defined

---

## 6. Recommendations

### Priority 1 (Sprint 21)
1. Add last-updated dates and version markers to all docs
2. Update architecture.md with all 25 crates
3. Update mcp-tools.md with all 31+ tools
4. Update cli-reference.md with all commands
5. Update security-model.md with Sprint 20 changes

### Priority 2 (Sprint 22)
6. Create API reference documentation (OpenAPI spec)
7. Create dashboard documentation with screenshots
8. Create CONTRIBUTING.md with development guide
9. Create troubleshooting guide

### Priority 3 (Sprint 23+)
10. Create Architecture Decision Records (ADRs)
11. Create migration guide
12. Create performance guide
13. Standardize terminology across all docs

### Security Cross-Review (by SE: Security)

**Date:** 2026-06-13

#### 🔴 HIGH: `security-model.md` Is Partially Outdated — Creates False Confidence
The documentation audit flags that `security-model.md` documents PII scanning and certificate pinning as "planned" / "future work" when both are now implemented (though pinning is not enforced). **Outdated security documentation is a liability** — users reading `security-model.md` will believe the system lacks PII protection and certificate pinning, and may make deployment decisions based on stale information. Worse, if a security incident occurs, the outdated docs become evidence of negligence. **Mitigation:** Update `security-model.md` in Sprint 21 with: (1) current PII scanner capabilities and regex coverage, (2) certificate pinning current status ("validated but not enforced — see SEC-20xx"), (3) AES-256-GCM backup encryption details, and (4) the constant-time auth implementation. Add a "Last Updated" date to all security docs.

#### 🟡 HIGH: No REST API Reference = No Security Review Surface
The 35+ undocumented REST endpoints (`crates/brainiak-api/src/lib.rs` lines 2650–2799) have no public documentation. This means security reviewers cannot audit the API surface for missing authentication, missing rate limiting, or information disclosure. **Mitigation:** Generate OpenAPI/Swagger spec in Sprint 22. This is a security audit prerequisite for any production deployment.

#### 🟡 HIGH: `backup-and-restore.md` Missing Encryption Details
The audit flags that backup documentation does not mention AES-256-GCM encryption or key management. Users performing backups may store unencrypted archives, not realizing encryption is available. This is a **security usability gap**. **Mitigation:** Update `backup-and-restore.md` with: (1) encryption is enabled by default, (2) how the encryption key is derived (Argon2id), (3) how to verify backup integrity, and (4) Windows `icacls` / Unix permissions for the backup directory.

#### 🟡 MEDIUM: No CONTRIBUTING.md = No Security Guidelines for Contributors
Without contributor documentation, external developers have no guidance on: secure coding practices, how to handle API keys in tests, PII handling in new features, or the threat model. This increases the risk of security regressions. **Mitigation:** Create `CONTRIBUTING.md` with a "Security Considerations" section covering: (a) never hardcode secrets, (b) all user input must pass through `brainiak_core::pii`, (c) new API endpoints must have auth middleware, (d) new DB queries need index review, and (e) the OWASP Top 10 checklist for Rust.

#### 🟡 MEDIUM: No Troubleshooting Guide = Incident Response Blindness
Without a troubleshooting guide, operators cannot diagnose security events (e.g., "Why are all API requests failing?" could be a TLS certificate expiry, a rate limit, or an auth failure). Incident response time increases. **Mitigation:** Include security-relevant troubleshooting: how to verify API key validity, how to check audit logs, how to rotate compromised keys, and how to restore from encrypted backup.

#### 🟢 LOW: Missing ADRs for Security Decisions
The lack of Architecture Decision Records means the rationale for key security choices (AES-GCM over ChaCha20-Poly1305, Argon2id over bcrypt, `constant_time_eq` over `==`) is not documented. Future maintainers may "simplify" these choices without understanding the threat model. **Mitigation:** Create ADRs for: SEC-2002 (key derivation), SEC-2001 (path traversal), SEC-2004 (PII scanner), and the auth middleware design.

### AI Architecture Cross-Review (by ai-architect) — 2026-06-13

#### Executive Summary
The Documentation Audit correctly identifies freshness gaps, missing API docs, and terminology inconsistencies. From an AI architecture perspective, the most critical documentation debt is the complete absence of AI pipeline operational guides. There is no documentation on how the RAG fusion works, how to tune token budgets, how to configure provider failover, or how to debug agent loop failures. For a system whose core value proposition is AI-augmented memory, the lack of AI-specific documentation is a significant onboarding and operational risk.

#### AI Pipeline Documentation Gaps

**1. No RAG Pipeline Operational Guide (Severity: HIGH)**
- The Documentation Audit flags a missing performance guide. The AI-specific expansion: there is no documentation explaining how the hybrid retrieval pipeline works in practice. A user configuring Brainiak for the first time has no guide explaining:
  - How BM25, cosine similarity, and git recency are combined
  - What `c=60` means in RRF and when to adjust it
  - How `POLICY_RESERVE` (500 tokens) is deducted from the budget
  - How greedy drop decides which files to exclude
  - When semantic search (embeddings) vs. lexical search (BM25) is used
  - How to interpret `RankedFile::reasons` in the API response
- **Recommendation:** Create `docs/retrieval-guide.md` covering the full RAG pipeline with diagrams, tuning parameters, and example queries with expected outputs.

**2. No Agent Configuration Guide (Severity: HIGH)**
- The Documentation Audit notes missing troubleshooting and migration guides. The AI-specific gap: there is no guide for configuring and debugging managed agents. Users cannot find documentation on:
  - How to write a custom agent system prompt
  - What `max_steps` means and how to set it
  - How the policy engine gates agent tool calls (and how to debug denials)
  - How to interpret `AgentRunResult` and step-by-step tool calls
  - How to enable/disable specific providers for agents
  - What happens when `PolicyDecisionKind::Ask` is hit (currently: nothing, because it's unimplemented — but users don't know this)
- **Recommendation:** Create `docs/agent-guide.md` with configuration examples, a step-by-step debugging walkthrough, and a troubleshooting matrix.

**3. No Embedding Provider Setup Guide (Severity: MEDIUM-HIGH)**
- The Audit flags missing dashboard setup in `getting-started.md`. The AI-specific gap: there is no documentation explaining how to configure embedding providers. Users don't know:
  - The difference between local (`all-MiniLM-L6-v2` via Python subprocess/ONNX) and remote (`text-embedding-3-small`) embeddings
  - That there is a dimension mismatch risk (384 vs. 1536) when switching providers
  - How the embedding cache TTL works and when to adjust it
  - That HNSW is not yet implemented and semantic search is O(N)
  - How to pre-compute embeddings for a workspace
- **Recommendation:** Add an "Embedding & Semantic Search" section to `getting-started.md` with provider comparison, cache configuration, and performance expectations.

**4. Provider Templates Documentation Is Incomplete (Severity: MEDIUM)**
- The Documentation Audit rates `provider-templates.md` as "Appears current," but the AI architecture audit found that certificate pinning is a stub and provider failover does not exist in code — yet these may be documented as features. If `provider-templates.md` describes failover, pinning, or multi-provider routing, it is documenting fictional capabilities.
- **Recommendation:** Audit `provider-templates.md` against actual `brainiak-models` capabilities. Remove or mark as "Planned" any features not yet implemented (e.g., certificate pinning enforcement, automatic provider failover).

**5. MCP Tools Documentation Missing AI-Specific Tools (Severity: MEDIUM)**
- The Audit flags 5+ missing tools in `mcp-tools.md`. The AI-specific tools most likely missing are:
  - `run_managed_agent` — how to launch an agent via MCP
  - `configure_subagent` — how to set agent profiles
  - `consolidate_memory` — how AI memory consolidation works
  - These are the most AI-centric tools and the ones least discoverable without documentation.
- **Recommendation:** Prioritize documenting the AI-centric MCP tools first, with input/output schemas and example JSON-RPC requests.

**6. No API Reference for AI Endpoints (Severity: MEDIUM)**
- The Audit flags 35+ undocumented REST endpoints. The AI-specific priority endpoints are:
  - `POST /api/v1/context` — context pack generation (the core AI feature)
  - `POST /api/v1/agents/run` — managed agent execution
  - `GET /api/v1/search` — hybrid search with intent classification
  - `POST /api/v1/memory/search` — semantic memory search
  - `GET /api/v1/providers` — LLM provider status and health
  - Without these documented, frontend developers cannot build AI features.
- **Recommendation:** Create an OpenAPI spec starting with the 5 AI-critical endpoints, using the actual Axum router in `brainiak-api/src/lib.rs` as the source of truth.

**7. Terminology Inconsistencies — AI Confusion Risk (Severity: MEDIUM)**
- The Audit flags "Context pack" vs "context" and "Subagent" vs "agent profile" as inconsistent. The AI-specific concern: these inconsistencies create confusion about AI capabilities:
  - Is a "managed agent" the same thing as a "subagent"? (No — subagents are blueprints, managed agents are runtime instances.)
  - Is "context pack" the input to an LLM or the output of retrieval? (It's both — the output of retrieval that becomes the input to the LLM.)
  - What is the difference between "embedding" and "vector"? (Used interchangeably in code but may mean different things to ML engineers vs. developers.)
- **Recommendation:** Add a "Terminology" section to `docs/architecture.md` specifically defining AI-related terms. Enforce these terms in all user-facing documentation.

**8. No Architecture Decision Record for AI Pipeline Choices (Severity: MEDIUM)**
- The Audit recommends creating ADRs. The AI-specific priority ADRs should cover:
  - Why BM25 + cosine + RRF was chosen over pure dense retrieval
  - Why `all-MiniLM-L6-v2` was chosen over larger embedding models
  - Why a heuristic intent classifier was chosen over a neural model
  - Why Python subprocess was chosen for local embeddings (and why ONNX is the planned replacement)
  - Why greedy drop was chosen over ILP or LP for budget enforcement
- **Recommendation:** Create `docs/architecture/ADR-015` through `ADR-019` covering AI/LLM pipeline decisions.

**9. Security Model Documentation Does Not Cover AI Security (Severity: MEDIUM)**
- The Audit flags `security-model.md` as partially outdated. The AI-specific gap: there is no documentation on:
  - How PII scanning works in the AI pipeline (which patterns trigger, what happens to redacted content)
  - How the policy engine prevents tool misuse by agents
  - How API key storage for LLM providers is secured
  - What data is sent to external LLM providers (and what stays local)
  - How to audit LLM provider calls for compliance
- **Recommendation:** Add an "AI Security" section to `security-model.md` covering data flow to providers, PII pipeline, and audit logging.

**10. `architecture.md` Missing AI Pipeline Diagram (Severity: LOW-MEDIUM)**
- The Audit notes `architecture.md` documents 20 crates but 25 exist. The AI-specific addition: even if the crate list is updated, there is no visual diagram of the AI data flow (task → intent → retrieval → budget → policy → pack → LLM). The Mermaid diagram in the AI-Architecture Audit (`AI-ARCHITECT-AUDIT.md`) should be incorporated into the official architecture docs.
- **Recommendation:** Add the AI pipeline Mermaid diagram to `docs/architecture.md` with section-by-section explanations.

#### Documentation Priority for AI Features

| Document | Status | Sprint | Why |
|----------|--------|--------|-----|
| `docs/retrieval-guide.md` | Missing | 21 | Core AI feature — users can't tune RAG without it |
| `docs/agent-guide.md` | Missing | 21 | Safety-critical — users must understand policy gating |
| OpenAPI spec (5 AI endpoints) | Missing | 21 | Blocks frontend AI feature development |
| `provider-templates.md` audit | Possibly stale | 21 | May document fictional AI features |
| `mcp-tools.md` AI tools | Incomplete | 21 | AI-centric tools are least discoverable |
| ADR-015 to ADR-019 (AI pipeline) | Missing | 22 | Explains why design decisions were made |
| `security-model.md` AI section | Missing | 22 | AI security is a distinct concern |
| `getting-started.md` embeddings | Missing | 22 | New users can't configure semantic search |
| `architecture.md` AI diagram | Missing | 22 | Visual reference for onboarding |

#### Recommendations
1. **Create `docs/retrieval-guide.md` as Sprint 21 P1** — document the full RAG pipeline with tuning parameters, example queries, and expected outputs.
2. **Create `docs/agent-guide.md` as Sprint 21 P1** — cover agent configuration, policy debugging, and interpreting run results.
3. **Audit `provider-templates.md` against actual code** — remove or mark as planned any AI features not yet implemented (failover, pinning).
4. **Prioritize OpenAPI spec for 5 AI-critical endpoints** — start with `/context`, `/agents/run`, `/search`, `/memory/search`, `/providers`.
5. **Add an AI Terminology glossary** — define "context pack", "subagent", "managed agent", "embedding", "vector", "intent" consistently across all docs.
6. **Document the PII + AI pipeline** — explain what data flows to providers, what is redacted before storage, and what audit logs capture.

**Security Verdict:** Documentation gaps directly impede security review and operator response. Updating `security-model.md` and documenting the API surface are prerequisites for any production security assessment. The documentation audit's recommendation to add version markers to all docs should include a `Security Review Date` field.
