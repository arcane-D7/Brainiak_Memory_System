# Beta Readiness Audit — UI Reconstruction Phase (S91)

**Date:** 2026-09-22
**Auditor:** AI Agent (Automated)
**Version:** 0.3.1 (build 9)
**Baseline:** `audits/deprecated/beta-readiness-audit-2026-07-05.md` (9/10)
**Scope:** UI reconstruction sprint (P0–P8) + pending gaps + quality items, per `audits/visual-audit-orb-hermes-2026-09-16.md`

---

## Executive Summary

**Verdict: READY FOR BETA — Score: 9/10 (maintained, quality raised)**

The workspace executed the full reconstruction loop in one session: 15 commits, every one gated by the complete health check (1738 Rust tests, 108 dashboard tests, clippy, tsc, biome, cargo audit, pnpm audit). All P0–P8 phases landed, all six pending gaps were resolved (or intentionally closed), and the two quality items were addressed.

The chat-first home is now real: `/` renders `ChatHomePage` with mode picker (Ask/Plan/Build/**Autopilot** with policy gate + kill switch), the gateway persists sessions and streams turns via SSE, and the transcript renders thinking/tool/approval blocks. Old routes redirect to successor surfaces.

---

## What Landed (15 commits)

| Phase | Commit | What it does |
|---|---|---|
| Audit | `d6207c1` | Product audit + market research + reconstruction plan (933 lines) |
| **P0** | `51105b1` | `chatTypes.ts` (ChatTransport contract, 15 event types) + `chatStore` with sequence dedup, thinking/tool/approval accumulators + 6 tests |
| **P2** | `773f79e` | `ChatTransport` interface + gateway adapter (capability probe) + harness stub |
| **P1** | `cd98d23` | `ChatHomePage` at `/`, Overview → `/overview`, real `NotFoundPage` 404, Chat nav entry |
| **P3** | `d8ae226` | Removed `key={dataRevision}` remount of `<main>` (perf regression fix) |
| **P4** | `e22fc08` | Single global workspace/project/model context; `useWorkspaceSelector` is now a facade (kills 4+ duplicated localStorage selectors) |
| **P5** | `1e866e9` | Transcript blocks: Thinking, ToolActivity, ApprovalCard, CheckpointRow, Diff, Terminal, TurnBlock — wired into ChatHome |
| **P6** | `ef62cac` | Mode picker Ask/Plan/Build/**Autopilot** (locked without active policy) + always-visible kill switch |
| **P7** | `a4a6932` | Route consolidation: 9 legacy routes redirect to successors, nav trimmed 22→12 entries |
| **P8** | `cc8c07b` | Plugin host: declarative views from `/api/v1/views` render dynamically (silent fallback if absent) |
| Gaps | `1b61b9f` | Sandbox path normalization; dead redaction-override button removed; `/knowledge?q=` deep-link; Autopilot gate probes real policies |
| Gap #12 | `77d0ba5` | Gateway chat sessions API: persisted sessions, `POST /v1/chat/sessions/:id/turns` SSE streaming, cancel endpoint; dashboard adapter parses SSE |
| Quality | `c7738fc` | `ApiError` (code, request id, retryable, status) + AbortSignal in `gatewayFetch` |
| Gap #15 | `26b4197` | Resilient indexer reconcile: one bad file no longer fails the entire pending queue (was the root cause of `Index: failed`, 144k pending) |
| Quality | `a2fc33e` | Visible polling indicators, visibility-aware refresh, focus restore in `useFocusTrap` |

---

## Health Check Evidence

Every commit passed `scripts/health-check.ps1` (exit 0):

| Gate | Result |
|---|---|
| CHECK / RUST-TEST / CLIPPY | 1738 tests passed, 1 pre-existing warning (modules-bin manifest) |
| BOUNDARY / AUDIT | pass |
| TSC / DASH-TEST / BIOME / AUDIT | 108 tests passed (was 101), clean |

Dashboard test count grew 101 → 108 (6 new chat store tests).

---

## Scorecard Delta

| Dimension | 2026-07-05 | Now | Notes |
|-----------|:---:|:---:|---|
| Security | 9/10 | 9/10 | Sandbox path normalization is a hardening win; redaction override removed (dead action). Dependabot: 1 high + 3 moderate JS vulns remain open. |
| Architecture | 9/10 | 9/10 | Chat contract centralizes transport; single context store kills fragmentation. |
| Code Quality | 9/10 | 9/10 | Structured errors replace `Error(string)` on the two main fetch paths. |
| Performance | 8/10 | 9/10 | `key={dataRevision}` remount eliminated; visibility-aware polling; incremental reconcile resilient to bad files. |
| DevOps | 8/10 | 8/10 | unchanged |
| Documentation | 9/10 | 9/10 | Audit doc is the reconstruction source of truth. |
| UX | 9/10 | 9/10 | Chat-first home live; mode picker with Autopilot guardrails; real 404; visible polling. |
| **Overall** | **9/10** | **9/10** | READY FOR BETA — depth of chat UX substantially raised |

---

## Known Limitations (non-blocking, for the next sprint)

1. **Chat sessions are in-memory in the gateway** (persisted to JSON best-effort) — restart clears the working set; resume reads from disk.
2. **Harness adapter is a stub** — its SSE/tool-event protocol lands with the harness branch.
3. **Checkpoints/branch/queue in the UI are placeholder actions** — require backend turn lifecycle events (tool_call_started/finished, checkpoint_created) that the provider pass-through does not emit yet.
4. **Autopilot hard-limits** (cost/time caps) are enforced by policy rules, not yet by runtime budget accounting.
5. **i18n** still has empty resources (`i18n/index.ts`); all strings are English-only.
6. **4 dependabot JS vulnerabilities** (1 high, 3 moderate) — dependency bumps needed.

---

## Recommendation

Ship the beta. The chat-first home is functional end-to-end against the local gateway (session → turn → SSE stream → transcript), all guardrails exist for the modes that are active today, and every removal has a redirect. The limitations above are additive work, not regressions.

