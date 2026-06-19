# Sprint 32: Local AI Gateway — Context Compiler

> **Date:** 2026-06-19
> **Sprint:** 32
> **Theme:** Create workspace resolver, project profiles, skill library, rule compiler, and context budget manager
> **Duration:** 2 weeks
> **Dependencies:** Sprint 31 (Secret Firewall)
> **Status:** ✅ Complete (2026-06-19, 72 new tests)
> **Source:** `sprint-planning/brainiak-local-ai-gateway-implementation-plan.md` — Phase P3 (§3.13, §3.14, §3.15, §3.16, §3.17)

---

## 1. Executive Summary

Sprint 32 creates the **context compiler** — the deterministic system that selects and compiles the minimal relevant context for each request. Instead of the Copilot injecting everything, Brainiak resolves the workspace, loads the project profile, selects skills, compiles rules, and respects a token budget.

**Goal:** Copilot stays clean. Brainiak injects minimal, relevant context.

---

## 2. Goals & Objectives

| # | Goal | KPI |
|---|------|-----|
| G1 | Workspace resolver | Gateway knows which project is active |
| G2 | Project profiles (`brainiak.profiles.yaml`) | Per-project stack, rules, skills, tools |
| G3 | Skill library external to Copilot | Skills loaded by Brainiak, not Copilot |
| G4 | Rule compiler | Compact system prompt with selected rules |
| G5 | Context budget manager | Token budget respected deterministically |

---

## 3. Technical Specification

### GW-3201: Workspace Resolver

**Priority:** P3 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/context/workspace_resolver.rs` — NEW

**Solution:** The gateway needs to know which project is active. Options:
1. Model alias per workspace: `brainiak/{workspace}/profile`
2. Endpoint per workspace
3. Custom header (if possible)
4. Local state updated by extension/MCP
5. Path inference from prompt (fallback)

Initial recommendation: model alias = `brainiak/{workspace}/profile`

Example:
```txt
brainiak/home_app/debug
brainiak/llm-worker/debug
brainiak/brainiak/research
```

**Acceptance:**
- [ ] Workspace resolved from model alias
- [ ] Fallback path inference from prompt content
- [ ] Unknown workspace returns clear error
- [ ] Unit tests for alias-based and path-based resolution

---

### GW-3202: Project Profiles

**Priority:** P3 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `brainiak.profiles.yaml` — NEW (project root)
- `crates/brainiak-gateway/src/context/profile.rs` — NEW

**Solution:** Per-project configuration:
```yaml
projects:
  home_app:
    root: "C:/Users/mafsc/Documents/Projects/home_app"
    stack:
      - nextjs
      - turborepo
      - convex
    rules:
      - AGENTS.md
      - .github/copilot-instructions.md
    skills:
      include:
        - search-first
        - frontend-patterns
        - backend-patterns
        - tdd-workflow
        - security-review
      exclude:
        - ckm-*
        - pdf
        - docx
    tools:
      profile: "web-dev"
```

**Acceptance:**
- [ ] YAML file created with at least 2 project profiles
- [ ] Profile loader parses and validates
- [ ] Stack, rules, skills, and tool profile accessible per project
- [ ] Missing profile gives clear error
- [ ] Unit tests for profile loading

---

### GW-3203: Skill Library

**Priority:** P3 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `~/.brainiak/skills/index.json` — NEW
- `~/.brainiak/skills/` — directory for SKILL.md files
- `crates/brainiak-gateway/src/context/skill_loader.rs` — NEW

**Solution:** Move skill logic to Brainiak. Structure:
```txt
~/.brainiak/skills/
  index.json
  search-first/SKILL.md
  frontend-patterns/SKILL.md
  backend-patterns/SKILL.md
```

Brainiak flow:
```txt
task classification
-> select skills
-> load only selected SKILL.md
-> inject compact skill content
```

Skill index:
```json
{
  "name": "frontend-patterns",
  "description": "Project-specific frontend patterns",
  "tags": ["react", "nextjs", "ui"],
  "path": "...",
  "budget_tokens": 1200,
  "priority": 80
}
```

**Acceptance:**
- [ ] Skill index created with at least 3 skills
- [ ] Skill loader reads index and loads selected SKILL.md files
- [ ] Only selected skills injected (not all)
- [ ] Token budget per skill respected
- [ ] Unit tests for skill selection and loading

---

### GW-3204: Rule Compiler

**Priority:** P3 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/context/rule_compiler.rs` — NEW

**Solution:** Select and compact:
- Global Brainiak rules
- Repo `AGENTS.md`
- Provider policy
- Selected skills
- Current task instructions
- Tool rules

Output should be short:
```txt
System base
Project rules summary
Selected skills
Tool policy
Relevant context
Current request
```

Do NOT inject everything.

**Acceptance:**
- [ ] Rule compiler selects relevant rules based on project profile
- [ ] AGENTS.md content compacted (not full text)
- [ ] Selected skills included
- [ ] Tool policy included
- [ ] Output is compact and within budget
- [ ] Unit tests for rule compilation

---

### GW-3205: Context Budget Manager

**Priority:** P3 — MEDIUM
**Story Points:** 5
**Owner:** Backend

**Files:**
- `crates/brainiak-gateway/src/context/budget.rs` — NEW

**Solution:** Every request has a budget:
```yaml
budgets:
  minimal:
    max_context_tokens: 12000
    max_rules_tokens: 1500
    max_skills_tokens: 2000
    max_memory_tokens: 2500
    max_files_tokens: 4000

  deep_debug:
    max_context_tokens: 48000
    max_rules_tokens: 3000
    max_skills_tokens: 5000
    max_memory_tokens: 10000
    max_files_tokens: 20000
```

The compiler respects budget deterministically — if budget is exceeded, lowest-priority items are dropped first.

**Acceptance:**
- [ ] Budget profiles defined (minimal, default, deep_debug)
- [ ] Budget enforced on all context components
- [ ] Overflow handled by dropping lowest-priority items
- [ ] Budget selection based on task type / model alias
- [ ] Unit tests for budget enforcement

---

## 4. Files Changed

| File | What |
|------|------|
| `crates/brainiak-gateway/src/context/mod.rs` | NEW — context module |
| `crates/brainiak-gateway/src/context/workspace_resolver.rs` | NEW — workspace resolution |
| `crates/brainiak-gateway/src/context/profile.rs` | NEW — project profiles |
| `crates/brainiak-gateway/src/context/skill_loader.rs` | NEW — skill library |
| `crates/brainiak-gateway/src/context/rule_compiler.rs` | NEW — rule compilation |
| `crates/brainiak-gateway/src/context/budget.rs` | NEW — budget management |
| `brainiak.profiles.yaml` | NEW — project profiles config |

## 5. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| GW-3201: Workspace resolver | 5 | Backend |
| GW-3202: Project profiles | 5 | Backend |
| GW-3203: Skill library | 5 | Backend |
| GW-3204: Rule compiler | 5 | Backend |
| GW-3205: Context budget manager | 5 | Backend |
| **Total** | **25** | — |

## 6. Expected Outcome

```txt
Copilot stays clean.
Brainiak injects minimal, relevant context.
Budgets are respected deterministically.
```
