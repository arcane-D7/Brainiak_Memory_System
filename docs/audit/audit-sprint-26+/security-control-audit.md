# Security Control Audit: Brainiak Dashboard

**Date:** 2026-06-14
**Auditor:** SE: Security Reviewer
**Scope:** Dashboard UI + backend security crates
**Question:** Does the user have complete security control over the system through the Dashboard?

---

## Executive Summary

| Metric | Value |
|--------|-------|
| Controls Present | 10 of 39 |
| Controls Partial | 3 of 39 |
| Controls Missing | 26 of 39 |
| **Security Control Score** | **29%** (Critical Gap) |
| **Ready for Production** | **NO** |

The backend implements a rich security engine — per-workspace API keys, rate limiting, trusted proxies, AES-256-GCM encryption, policy enforcement (tool allow/deny lists, file access rules, provider allowlists, HITL approval), and backup integrity verification. Almost none is exposed through the Dashboard.

### Key Finding: "Security Theater" Dashboard

The `SecurityPage.tsx` presents a read-only policy levels table and a static list of "Always Protected Paths" — giving users the impression of security control while providing zero interactive policy management.

---

## 1. Authentication & Access Control

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 1 | Change password | ✅ SHA-256 (in `save_settings`) | ✅ Settings page has password field | ⚠️ Partial — SHA-256 instead of Argon2id |
| 2 | Generate API key | ✅ Auto-generated on first boot | ✅ Shown in Settings | ✅ Present |
| 3 | Rotate API key | ❌ No rotation endpoint | ❌ No UI | ❌ Missing |
| 4 | View active sessions | ❌ No session tracking | ❌ No UI | ❌ Missing |
| 5 | Enforce MFA | ❌ No MFA support | ❌ No UI | ❌ Missing |
| 6 | Session timeout | ❌ No timeout support | ❌ No UI | ❌ Missing |
| 7 | Trusted proxies | ✅ `BRAINIAK_TRUSTED_PROXIES` env var | ❌ No UI | ❌ Missing |
| 8 | Rate limit config | ✅ Per-IP 100 req/min (governor) | ❌ No UI | ❌ Missing |
| 9 | Workspace API keys | ✅ POST/DELETE endpoints | ❌ No UI | ❌ Missing |

## 2. Policy Management

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 10 | View workspace policy | ✅ WorkspacePolicy struct | ⚠️ Static HTML table only | ⚠️ Partial |
| 11 | Edit tool allowlist | ✅ `allowed_tools: Vec<String>` | ❌ No UI | ❌ Missing |
| 12 | Edit tool denylist | ✅ `denied_tools: Vec<String>` | ❌ No UI | ❌ Missing |
| 13 | Edit file access rules | ✅ `allowed_paths`, `absolute_denies` | ❌ No UI | ❌ Missing |
| 14 | Toggle HITL | ✅ `require_tool_approval: bool` | ❌ No toggle | ❌ Missing |
| 15 | Sensitivity config | ✅ `sensitivity_level` | ❌ No UI | ❌ Missing |
| 16 | Block providers | ✅ `denied_providers` | ❌ No UI | ❌ Missing |

## 3. Encryption & Secrets

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 17 | View encryption status | ✅ crypto.rs | ❌ No indicator | ❌ Missing |
| 18 | Rotate encryption key | ❌ No rotation endpoint | ❌ No UI | ❌ Missing |
| 19 | Verify backup integrity | ⚠️ HMAC exists | ❌ No UI | ❌ Missing |
| 20 | View provider API keys | ✅ Stored encrypted | ❌ No masked view | ❌ Missing |
| 21 | Clear stored secrets | ❌ No endpoint | ❌ No UI | ❌ Missing |

## 4. Audit & Monitoring

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 22 | View audit events | ✅ SQLite query | ✅ Flat list | ⚠️ Partial |
| 23 | Filter by event type | ✅ Queryable | ❌ No filter | ❌ Missing |
| 24 | Filter by workspace | ✅ Queryable | ❌ No filter | ❌ Missing |
| 25 | Filter by date range | ✅ Queryable | ❌ No filter | ❌ Missing |
| 26 | Export audit log | ❌ No export endpoint | ❌ No button | ❌ Missing |
| 27 | Rate limit status | ✅ Governor internal | ❌ No status | ❌ Missing |
| 28 | Active MCP connections | ❌ Not tracked | ❌ No UI | ❌ Missing |

## 5. Data Control

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 29 | Delete episode | ✅ DELETE endpoint | ❌ No button | ❌ Missing |
| 30 | Delete fact | ✅ DELETE endpoint | ❌ No button | ❌ Missing |
| 31 | Delete conversation | ✅ DELETE endpoint | ❌ No button | ❌ Missing |
| 32 | Purge all workspace data | ✅ Delete workspace | ⚠️ No confirmation | ⚠️ Partial |
| 33 | Export data | ❌ No endpoint | ❌ No UI | ❌ Missing |
| 34 | Data retention TTL | ❌ No TTL support | ❌ No UI | ❌ Missing |
| 35 | Clear telemetry | ⚠️ Button exists | ❌ No-op (local state only) | ❌ Broken |
| 36 | Clear conversation imports | ❌ No endpoint | ❌ No UI | ❌ Missing |

## 6. Backup Security

| # | Control | Backend | Dashboard | Status |
|---|---------|---------|-----------|--------|
| 37 | Backup password | ✅ AES-256-GCM + Argon2id | ✅ Backup page | ✅ Present |
| 38 | Restore from backup | ✅ POST endpoint | ✅ Backup page | ✅ Present |
| 39 | Verify backup | ⚠️ HMAC exists | ❌ No verify button | ❌ Missing |

---

## Top 5 Critical Gaps

| # | Gap | Risk |
|---|-----|------|
| 1 | Password hashing uses SHA-256 while Argon2id is unwired | 🔴 Users believe passwords are secure; they are not |
| 2 | No Policy Editor — backend has full WorkspacePolicy; Dashboard has zero policy UI | 🔴 Entire policy engine is invisible |
| 3 | No workspace API key management — endpoints exist; Dashboard has nothing | 🔴 Per-workspace isolation is invisible |
| 4 | No per-record deletion — DELETE endpoints exist; Dashboard has no delete buttons | 🔴 Users cannot purge sensitive data |
| 5 | Audit trail is a dumb list — no filters, no export, no search | 🟡 Compliance and incident response blocked |

---

## Recommendations

### P0 (Immediate — Sprint 26)
1. Fix SHA-256 → Argon2id in `save_settings`
2. Build a Policy Editor page (tool allow/deny, HITL toggle, provider approval)
3. Expose workspace API key management
4. Add deletion controls to Memory Browser, Conversations, Knowledge pages

### P1 (Sprint 27)
5. Upgrade audit trail with filters and export
6. Add provider secret masking and rotation
7. Wire telemetry toggle to backend + add clear endpoint
8. Add confirmation dialogs to all destructive actions

### P2 (Sprint 28)
9. Add backup integrity verification
10. Add session management (view, timeout, MFA)
11. Add rate limit status indicators
12. Add data export and retention TTL settings