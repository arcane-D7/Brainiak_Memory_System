# Sprint 34: Local AI Gateway — Tool Runtime

> **Date:** 2026-06-19
> **Sprint:** 34
> **Theme:** Create controlled tool runtime — provider requests tools, Brainiak validates and executes
> **Duration:** 2 weeks
> **Dependencies:** Sprint 33 (Conversation Graph)
> **Status:** ✅ Complete (2026-06-19, 50 new tests)
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P5 (§3.22, §3.23, §3.24)

---

## 1. Executive Summary

Sprint 34 creates the **tool runtime** — the system that separates Copilot tools, Brainiak tools, and provider tools. The provider never executes tools directly; it only requests tool calls. Brainiak validates, executes, and audits all tool calls server-side.

**Goal:** Provider only requests tools. Brainiak decides, executes, and audits.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Tool registry with profiles | Tools controlled by profile (readonly, coder, troubleshooter) |
| G2 | Tool call validation | All tool calls validated before execution |
| G3 | Server-side execution with policy | Sensitive actions require approval |

---

## 3. Technical Specification

### GW-3401: Tool Registry & Profiles

**Priority:** P5 — MEDIUM
**Story Points:** 8
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/tools/registry.rs` — NEW
- `crates/brainiak-gateway/src/tools/profiles.rs` — NEW

**Solution:** Create `ToolRuntime`:
```rust
ToolRuntime {
    registry,
    policy_engine,
    executor,
    redactor,
    audit_logger,
}
```

Tool profiles:
```yaml
tool_profiles:
  readonly:
    - read_file
    - grep_search
    - list_dir

  coder:
    - read_file
    - grep_search
    - apply_patch

  troubleshooter:
    - read_file
    - run_command
    - get_logs

  web_debug:
    - browser_open
    - browser_click
    - browser_screenshot
```

The prompt final only receives tool schemas from the selected profile.

**Acceptance:**
- [ ] Tool registry created with tool definitions
- [ ] Tool profiles defined (readonly, coder, troubleshooter, web_debug)
- [ ] Only profile-selected tool schemas injected into prompt
- [ ] Tool runtime integrates with policy engine
- [ ] Unit tests for profile selection and schema injection

---

### GW-3402: Tool Call Validation

**Priority:** P5 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/tools/validation.rs` — NEW

**Solution:** Before executing any tool call:
1. Validate tool exists in registry
2. Validate args against schema
3. Validate workspace boundary (no access outside workspace)
4. Validate path safety (no path traversal)
5. Validate secret policy (no reading .env, private keys)
6. Validate destructive action (delete, write outside workspace)
7. Require approval if needed

Sensitive actions requiring approval:
```txt
delete files, write outside workspace, read .env, read private keys,
network exfiltration, git push, package publish, deployment
```

**Acceptance:**
- [ ] All 7 validation steps implemented
- [ ] Workspace boundary enforced
- [ ] Path traversal blocked
- [ ] Secret-protected files (.env, private keys) blocked
- [ ] Destructive actions require HITL approval
- [ ] Unit tests for each validation rule

---

### GW-3403: Server-Side Execution & Redaction

**Priority:** P5 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/tools/executor.rs` — NEW

**Solution:** 
1. Execute validated tool calls server-side
2. Capture output
3. Redact secrets from tool results (using Sprint 31 redactor)
4. Return redacted result to the conversation
5. Log execution in audit log

Flow:
```txt
provider requests tool call
-> Brainiak validates
-> Brainiak executes (or asks HITL approval)
-> Brainiak redacts result
-> Brainiak returns to conversation
```

**Acceptance:**
- [ ] Tool calls executed server-side
- [ ] HITL approval requested for sensitive actions
- [ ] Tool results redacted (secrets removed)
- [ | Execution logged in audit log
- [ ] Timeout enforced per tool
- [ ] Unit tests for execution and redaction

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/tools/mod.rs` | NEW — tools module |
| `crates/brainiak-gateway/src/tools/registry.rs` | NEW — tool registry |
| `crates/brainiak-gateway/src/tools/profiles.rs` | NEW — tool profiles |
| `crates/brainiak-gateway/src/tools/validation.rs` | NEW — validation logic |
| `crates/brainiak-gateway/src/tools/executor.rs` | NEW — server-side execution |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3401: Tool registry & profiles | 8 | Backend |
| GW-3402: Tool call validation | 5 | Backend |
| GW-3403: Server-side execution & redaction | 5 | Backend |
| **Total** | **18** | — |

## 6. Expected Outcome

```txt
Provider only requests tools.
Brainiak decides, executes, and audits.
Tool results are redacted before returning.
```
