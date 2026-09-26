# Sprint 16 — Security Hardening: Auth, Egress Gateway & Platform Equity

> **Date:** 2026-06-11  
> **Sprint:** 16  
> **Theme:** Close all P1/P2 security gaps from the 2026-06-09 Security Audit  
> **Audit Reference:** `docs/deprecated/audit/architect-audit.md` §1–§11 (Security section)  
> **OWASP Coverage:** A01, A02, A03, A04, A05, LLM01, LLM06, LLM07  
> **Dependencies:** Sprint 15  
> **Status:** Planning

> **⚠️ CONTENT SWAP NOTICE: This sprint plan should contain the Security Hardening content. The original Sprint 15 content is the source of truth — see `sprint-planning/sprint-15/plan.md` for complete task details (Task 15.1–15.9), which should be renumbered to 16.1–16.9. The Data Governance content currently here has been merged into Sprint 17.**

---

## Audit-to-Task Traceability Matrix

| Task | RAI Risk | RAI REC | Audit Quote |
|------|----------|---------|-------------|
| 16.1 | R2 — HIGH | REC-2 | "No `SensitivityLevel` enum in Rust — Sensitivity is a free-form string with no compile-time validation" |
| 16.2 | Cross-cut | Architect R12 | "No architectural component responsible for *governing* data quality, consent, and lifecycle" |
| 16.3 | R3 — HIGH | REC-4 | "No explicit consent flow — There is no consent dialog or prompt when data is about to be sent" |
| 16.4 | R4 — HIGH | REC-5, REC-6 | "No data retention policy — No configurable retention period, no per-event deletion API" |
| 16.5 | R2 — HIGH | REC-3 | "Sensitivity is not enforced at retrieval time — results returned regardless of caller's authorization" |
| 16.6 | R8 — MEDIUM | REC-10 | "No diversity/re-ranking — If top 8 files are all from the same subdirectory, context pack is skewed" |
| 16.7 | R1 — CRITICAL | REC-1, REC-7 | "PII leakage through context pack snippets sent to remote providers — Content is not scrubbed" |

---

## Task 16.1 — `SensitivityLevel` Enum in `brainiak-core`

**Priority:** P0 — blocks all sensitivity enforcement  
**Effort:** Small  
**Impact:** Closes R2 (HIGH)

### Problem

The RAI audit states:

> "No `SensitivityLevel` enum in Rust — Sensitivity is a free-form string with no compile-time validation. Any string value is accepted by `record_event_db()`, `add_fact_db()`, and `create_episode_db()`. The MCP schema validates the enum but direct API or storage calls bypass this validation."

`SECURITY.md` implies a 4-tier model (public, internal, confidential, secret), the MCP schema defines 3 values (`["public", "internal", "sensitive"]`), and the Rust code accepts any `String`. Three sources of truth, zero reconciliation.

### Files & Lines

**file:** `crates/brainiak-core/src/lib.rs` — after line ~51 (after `RuntimeMode` enum, before type aliases)

### BEFORE (current state at lines 51-53)

```rust
}

pub type WorkspaceId = String;
```

### AFTER

```rust
}

// ---------------------------------------------------------------------------
// Sensitivity classification — authoritative typed contract for all crates
// ---------------------------------------------------------------------------

/// Sensitivity level for memory events, episodes, facts, and context data.
/// This is the single source of truth for data classification.
/// All crates MUST use this enum instead of raw strings.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SensitivityLevel {
    /// Safe to share broadly — no restrictions on retrieval or egress.
    Public,
    /// Default for workspace-internal data — restricted to workspace members.
    Internal,
    /// Requires elevated access — gated by session sensitivity unlock.
    Sensitive,
    /// Maximum restriction — never included in context packs, never sent to
    /// remote providers, requires explicit session unlock per-access.
    Secret,
}

impl SensitivityLevel {
    /// Returns true if `self` is at least as restrictive as `other`.
    pub fn at_least(self, other: Self) -> bool {
        self >= other
    }

    /// Returns the highest sensitivity among two levels.
    pub fn max(self, other: Self) -> Self {
        if self >= other { self } else { other }
    }

    /// Returns true if data at this level may be included in a context pack
    /// sent to a remote provider.
    pub fn may_egress(self) -> bool {
        matches!(self, Self::Public | Self::Internal)
    }

    /// Returns true if the caller requires a sensitivity unlock to access
    /// data at this level.
    pub fn requires_unlock(self) -> bool {
        matches!(self, Self::Sensitive | Self::Secret)
    }
}

impl Default for SensitivityLevel {
    fn default() -> Self {
        Self::Internal
    }
}

impl std::fmt::Display for SensitivityLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Public => write!(f, "public"),
            Self::Internal => write!(f, "internal"),
            Self::Sensitive => write!(f, "sensitive"),
            Self::Secret => write!(f, "secret"),
        }
    }
}

impl std::str::FromStr for SensitivityLevel {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "public" => Ok(Self::Public),
            "internal" => Ok(Self::Internal),
            "sensitive" => Ok(Self::Sensitive),
            "secret" => Ok(Self::Secret),
            other => Err(format!("unknown sensitivity level: '{other}'")),
        }
    }
}

pub type WorkspaceId = String;
```

**Also change `EventMemory.sensitivity` field** at `crates/brainiak-core/src/lib.rs` line ~462:

### BEFORE (line ~467)

```rust
    pub sensitivity: String,
    pub created_at: DateTime<Utc>,
```

### AFTER

```rust
    pub sensitivity: SensitivityLevel,
    pub created_at: DateTime<Utc>,
```

### Propagation Plan

After the enum is in `brainiak-core`, these files must be updated to replace `sensitivity: String` with `sensitivity: SensitivityLevel`:

| Crate | File | Struct/Function | Current type |
|-------|------|-----------------|-------------|
| `brainiak-memory` | `src/lib.rs:16` | `RawEvent.sensitivity` | `String` |
| `brainiak-memory` | `src/lib.rs:28` | `Episode.sensitivity` | `String` |
| `brainiak-memory` | `src/lib.rs:42` | `SemanticFact.sensitivity` | `String` |
| `brainiak-memory` | `src/lib.rs:72` | `record_event()` hardcoded | `"internal".to_string()` |
| `brainiak-memory` | `src/lib.rs:88` | `create_episode()` hardcoded | `"internal".to_string()` |
| `brainiak-memory` | `src/lib.rs:105` | `add_fact()` hardcoded | `"internal".to_string()` |
| `brainiak-memory` | `src/lib.rs:146` | `record_event_db()` param | `sensitivity: &str` |
| `brainiak-memory` | `src/lib.rs:206` | `create_episode_db()` param | `sensitivity: &str` |
| `brainiak-memory` | `src/lib.rs:222` | `add_fact_db()` param | `sensitivity: &str` |
| `brainiak-storage` | `src/event_memory.rs:37` | `record_event_memory()` param | `sensitivity: &str` |
| `brainiak-storage` | `src/event_memory.rs:82` | `search_event_memory()` | Reads as `String` |
| `brainiak-storage` | `src/memory.rs:14` | `save_memory_event()` param | `sensitivity: &str` |
| `brainiak-storage` | `src/memory.rs:25` | `save_episode()` param | `sensitivity: &str` |
| `brainiak-storage` | `src/memory.rs:40` | `save_fact()` param | `sensitivity: &str` |
| `brainiak-mcp` | `src/lib.rs:1302` | `record_memory_event` handler | `sensitivity.unwrap_or("internal")` |

### RAI Audit Citation

> *docs/deprecated/audit/responsible-ai-audit.md, Section 1 — Data Privacy & Sensitivity Classification:*  
> "No `SensitivityLevel` enum in Rust — Sensitivity is a free-form string with no compile-time validation. … The `SensitivityLevel` enum recommendation (REC-2) is the most important architectural fix because it establishes a typed contract that every crate can depend on."

> *Appendix A — Sensitivity Model Comparison:*  
> "Type safety: N/A — `String` everywhere — No `SensitivityLevel` enum"

### Architect Review Citation

> *Architect Review in docs/deprecated/audit/responsible-ai-audit.md:*  
> "The `SensitivityLevel` enum recommendation (REC-2) is the most important architectural fix because it establishes a typed contract that every crate can depend on. Without this contract, the storage layer, retrieval layer, memory layer, and dashboard all implement their own ad-hoc sensitivity logic (or none at all)."

---

## Task 16.2 — `DataGovernanceService` Trait

**Priority:** P0 — architectural prerequisite for consent and retention  
**Effort:** Medium  
**Impact:** Closes Architect Review gap (cross-cutting)

### Problem

The Architect Review identified a cross-cutting architectural gap:

> "The most significant architectural insight from this audit is the absence of a data governance layer — the system stores, classifies, retrieves, and transmits data, but there is no architectural component responsible for *governing* data quality, consent, and lifecycle. This is a cross-cutting gap that spans 14 of the 23 crates."

The policy engine (`brainiak-policy`) handles tool/file access decisions but does not govern data sensitivity classification, consent, retention, or content scanning for egress.

### File & Location

**Create:** `crates/brainiak-policy/src/governance.rs` (new file, ~150 lines)

### Code

```rust
use async_trait::async_trait;
use brainiak_core::SensitivityLevel;
use serde::{Deserialize, Serialize};

/// Result of a content scan for PII, secrets, and prompt injection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub content: String,
    pub redacted: bool,
    pub redaction_log: Vec<RedactionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactionEntry {
    pub pattern: String,
    pub offset_start: usize,
    pub offset_end: usize,
}

/// Consent status for a specific tool or data category.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ConsentStatus {
    Granted,
    Denied,
    Pending,
    Revoked,
}

/// A consent record for a workspace user regarding a specific tool or data category.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsentRecord {
    pub workspace_id: String,
    pub tool_or_category: String,
    pub status: ConsentStatus,
    pub granted_at: Option<String>,
    pub revoked_at: Option<String>,
    pub expires_at: Option<String>,
}

/// The unified data governance service. All crates that handle user data
/// should depend on this trait rather than implementing ad-hoc checks.
#[async_trait]
pub trait DataGovernanceService: Send + Sync {
    /// Classify the sensitivity of arbitrary content. Default returns Internal,
    /// but may auto-escalate based on secret/PII patterns.
    async fn classify_sensitivity(&self, content: &str) -> SensitivityLevel {
        if contains_secret_patterns(content) {
            SensitivityLevel::Sensitive
        } else {
            SensitivityLevel::Internal
        }
    }

    /// Check whether consent has been granted for a tool/category in this workspace.
    async fn check_consent(
        &self, workspace_id: &str, tool_or_category: &str,
    ) -> ConsentStatus;

    /// Record a consent grant for a tool/category.
    async fn grant_consent(
        &self, workspace_id: &str, tool_or_category: &str,
        expires_in_days: Option<u32>,
    ) -> anyhow::Result<()>;

    /// Revoke consent for a tool/category.
    async fn revoke_consent(
        &self, workspace_id: &str, tool_or_category: &str,
    ) -> anyhow::Result<()>;

    /// List all consent records for a workspace.
    async fn list_consent(
        &self, workspace_id: &str,
    ) -> anyhow::Result<Vec<ConsentRecord>>;

    /// Scan content for PII, secrets, and prompt injection markers.
    /// MUST be called before any data leaves the local machine.
    async fn scan_content(&self, content: &str) -> ScanResult;

    /// Enforce data retention for a workspace. Purges events older than retention_days.
    async fn enforce_retention(
        &self, workspace_id: &str, retention_days: u32,
    ) -> anyhow::Result<u64>;
}

fn contains_secret_patterns(content: &str) -> bool {
    let secret_indicators = [
        "api_key", "apikey", "secret_key", "private_key",
        "password", "passwd", "token", "credential",
        "sk-", "ghp_", "glpat-", "Bearer ", "Authorization:",
        "aws_secret_access_key", "BEGIN RSA PRIVATE KEY",
        "BEGIN OPENSSH PRIVATE KEY",
    ];
    let low = content.to_lowercase();
    secret_indicators.iter().any(|k| low.contains(k))
}
```

**Register module** in `crates/brainiak-policy/src/lib.rs` after line 1:

### BEFORE (line 1-2)

```rust
use brainiak_core::{PolicyDecision, PolicyDecisionKind};
use serde::{Deserialize, Serialize};
```

### AFTER

```rust
pub mod governance;

use brainiak_core::{PolicyDecision, PolicyDecisionKind, SensitivityLevel};
use serde::{Deserialize, Serialize};
```

**Add `retention_days` to `WorkspacePolicy`** — `crates/brainiak-policy/src/lib.rs` line ~66 (struct definition):

### BEFORE (after `deny_all_remote_providers`)

```rust
    /// Block all remote provider calls.
    pub deny_all_remote_providers: bool,
}
```

### AFTER

```rust
    /// Block all remote provider calls.
    pub deny_all_remote_providers: bool,
    /// Number of days to retain memory events, episodes, and facts.
    /// Events older than this are purged by `enforce_retention()`.
    /// Default: 365 (1 year). Set to 0 to disable automatic purging.
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
}

fn default_retention_days() -> u32 { 365 }
```

### RAI Audit Citation

> *Architect Review in docs/deprecated/audit/responsible-ai-audit.md:*  
> "Add 'Implement a DataGovernanceService trait' as Architecture Recommendation R12 — this is a new recommendation that sits alongside the existing architecture R4 (service traits). It should define an async trait for: `classify_sensitivity`, `check_consent`, `scan_content`, `enforce_retention`."

> *Cross-Cutting Architectural Concerns, Point 1:*  
> "No data governance layer … there is no architectural component responsible for *governing* data quality, consent, and lifecycle."

---

## Task 16.3 — Consent Flow (Grant / Revoke / List MCP Tools)

**Priority:** P1 — blocks safe remote provider usage  
**Effort:** Medium  
**Impact:** Closes R3 (HIGH), R14 (MEDIUM)

### Problem

The RAI audit states:

> "No explicit consent flow — There is no consent dialog or prompt when data is about to be sent to a remote provider for the first time. The `require_context_preview` flag exists but is off by default. … Default configurations allow data to flow to remote providers and be stored in memory without explicit user consent."

### Implementation

Three new MCP tools: `grant_consent`, `revoke_consent`, `list_consent`. A consent gate in `prepare_context_pack`.

### File & Location

**Create:** `crates/brainiak-storage/src/consent.rs` (new file, ~120 lines)

### Code — SQLite storage for consent records

```rust
use crate::Storage;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;

/// SQL migration for consent table (add to Storage::migrate)
pub const CONSENT_MIGRATION: &str = "
CREATE TABLE IF NOT EXISTS consent_records (
    id          TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    tool_or_category TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'pending',
    granted_at  TEXT,
    revoked_at  TEXT,
    expires_at  TEXT,
    created_at  TEXT NOT NULL,
    UNIQUE(workspace_id, tool_or_category)
);
";

impl Storage {
    pub fn grant_consent(
        &self, workspace_id: &str, tool_or_category: &str,
        expires_in_days: Option<u32>,
    ) -> Result<()> {
        let id = format!("consent_{}", uuid::Uuid::new_v4());
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let expires_str = expires_in_days.map(|d| {
            (now + chrono::Duration::days(d as i64)).to_rfc3339()
        });
        self.conn.execute(
            "INSERT INTO consent_records(id,workspace_id,tool_or_category,status,granted_at,expires_at,created_at)
             VALUES (?1,?2,?3,'granted',?4,?5,?6)
             ON CONFLICT(workspace_id,tool_or_category) DO UPDATE SET
               status='granted', granted_at=excluded.granted_at,
               expires_at=excluded.expires_at, revoked_at=NULL",
            params![id, workspace_id, tool_or_category, now_str, expires_str, now_str],
        )?;
        Ok(())
    }

    pub fn revoke_consent(
        &self, workspace_id: &str, tool_or_category: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO consent_records(id,workspace_id,tool_or_category,status,revoked_at,created_at)
             VALUES (?1,?2,?3,'revoked',?4,?5)
             ON CONFLICT(workspace_id,tool_or_category) DO UPDATE SET
               status='revoked', revoked_at=excluded.revoked_at",
            params![format!("consent_{}", uuid::Uuid::new_v4()), workspace_id, tool_or_category, now, now],
        )?;
        Ok(())
    }

    pub fn check_consent(&self, workspace_id: &str, tool_or_category: &str) -> Result<bool> {
        let mut stmt = self.conn.prepare(
            "SELECT status, expires_at FROM consent_records
             WHERE workspace_id=?1 AND tool_or_category=?2
             ORDER BY created_at DESC LIMIT 1",
        )?;
        let result = stmt.query_row(params![workspace_id, tool_or_category], |row| {
            let status: String = row.get(0)?;
            let expires: Option<String> = row.get(1)?;
            Ok((status, expires))
        });
        match result {
            Ok((ref status, ref expires)) if status == "granted" => {
                if let Some(exp) = expires {
                    let exp_dt = chrono::DateTime::parse_from_rfc3339(exp)
                        .ok().map(|d| d.with_timezone(&Utc));
                    if let Some(exp_dt) = exp_dt {
                        Ok(Utc::now() < exp_dt)
                    } else { Ok(true) }
                } else { Ok(true) }
            }
            Ok((ref status, _)) => Ok(status == "granted"),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub fn list_consent(&self, workspace_id: &str) -> Result<Vec<serde_json::Value>> {
        let mut stmt = self.conn.prepare(
            "SELECT tool_or_category, status, granted_at, revoked_at, expires_at
             FROM consent_records WHERE workspace_id=?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            Ok(serde_json::json!({
                "tool_or_category": row.get::<_, String>(0)?,
                "status": row.get::<_, String>(1)?,
                "granted_at": row.get::<_, Option<String>>(2)?,
                "revoked_at": row.get::<_, Option<String>>(3)?,
                "expires_at": row.get::<_, Option<String>>(4)?,
            }))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
```

### Code — MCP tools in `crates/brainiak-mcp/src/lib.rs`

Add to `handle_tool()` match block after `record_memory_event` handler (~line 1430):

```rust
        "grant_consent" => {
            let tool_or_category = get_str_param(request, "tool_or_category")?;
            let expires_in_days = request.args.get("expires_in_days")
                .and_then(|v| v.as_u64()).map(|d| d as u32);
            let storage = brainiak_storage::Storage::open(&db_path)?;
            storage.grant_consent(&request.workspace_id, tool_or_category, expires_in_days)?;
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "workspace_id": request.workspace_id,
                    "tool_or_category": tool_or_category,
                    "status": "granted",
                    "expires_in_days": expires_in_days,
                }),
            })
        }
        "revoke_consent" => {
            let tool_or_category = get_str_param(request, "tool_or_category")?;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            storage.revoke_consent(&request.workspace_id, tool_or_category)?;
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "workspace_id": request.workspace_id,
                    "tool_or_category": tool_or_category,
                    "status": "revoked",
                }),
            })
        }
        "list_consent" => {
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let records = storage.list_consent(&request.workspace_id)?;
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "workspace_id": request.workspace_id,
                    "consent_records": records,
                }),
            })
        }
```

### Consent gate in `prepare_context_pack` (~line 2250, after `redacted` boolean):

```rust
    let consent_granted = (|| -> anyhow::Result<bool> {
        let storage = brainiak_storage::Storage::open(&db_path)?;
        storage.check_consent(&request.workspace_id, "context_pack_export")
    })().unwrap_or(false);

    if !consent_granted && !policy.deny_all_remote_providers {
        policy_notes.push(
            "CONSENT REQUIRED: Context pack will not be sent to remote providers. \
             Use grant_consent with tool_or_category='context_pack_export'.".to_string()
        );
    }
```

### RAI Audit Citation

> *docs/deprecated/audit/responsible-ai-audit.md, Section 4 — User Consent & Control:*  
> "No explicit consent flow — There is no consent dialog or prompt when data is about to be sent to a remote provider for the first time."

> *Section 4, Gaps:*  
> "No consent for memory recording — When `record_memory_event` is called, the content is stored without asking the user. … Conversation import has no consent gate."

---

## Task 16.4 — Data Lifecycle (Retention Policy + Per-Event Deletion)

**Priority:** P1 — blocks GDPR compliance  
**Effort:** Medium  
**Impact:** Closes R4 (HIGH), R12 (MEDIUM)

### Problem

The RAI audit states:

> "No data retention policy — There is no configurable retention period for memory events, episodes, or facts. Data persists indefinitely once recorded. No per-event deletion API — Users cannot delete individual memory events, episodes, or facts through the MCP tools. No 'forget me' endpoint. Cascading deletion is incomplete."

### Files & Locations

**File A:** `crates/brainiak-storage/src/event_memory.rs` — add `delete_event_memory()` after line ~106  
**File B:** `crates/brainiak-storage/src/memory.rs` — add `delete_raw_event()`, `delete_episode()`, `delete_fact()`, and `enforce_retention()`  
**File C:** `crates/brainiak-mcp/src/lib.rs` — add `delete_memory_event`, `delete_episode`, `delete_fact`, `enforce_retention` tools

### Code — Deletion APIs (storage layer)

**`crates/brainiak-storage/src/event_memory.rs` after line ~106:**

```rust
    pub fn delete_event_memory(&self, workspace_id: &str, event_id: &str) -> Result<bool> {
        let affected = self.conn.execute(
            "DELETE FROM event_memory WHERE workspace_id=?1 AND id=?2",
            params![workspace_id, event_id],
        )?;
        Ok(affected > 0)
    }
```

**`crates/brainiak-storage/src/memory.rs` after `save_fact()` (~line 60):**

```rust
    pub fn delete_raw_event(&self, workspace_id: &str, event_id: &str) -> Result<bool> {
        let affected = self.conn.execute(
            "DELETE FROM memory_raw_events WHERE workspace_id=?1 AND id=?2",
            params![workspace_id, event_id],
        )?;
        Ok(affected > 0)
    }

    pub fn delete_episode(&self, workspace_id: &str, episode_id: &str) -> Result<bool> {
        let affected = self.conn.execute(
            "DELETE FROM memory_episodes WHERE workspace_id=?1 AND id=?2",
            params![workspace_id, episode_id],
        )?;
        Ok(affected > 0)
    }

    pub fn delete_fact(&self, workspace_id: &str, fact_id: &str) -> Result<bool> {
        let affected = self.conn.execute(
            "DELETE FROM memory_facts WHERE workspace_id=?1 AND id=?2",
            params![workspace_id, fact_id],
        )?;
        Ok(affected > 0)
    }

    pub fn enforce_retention(&self, workspace_id: &str, retention_days: u32) -> Result<u64> {
        let cutoff = (Utc::now() - chrono::Duration::days(retention_days as i64))
            .to_rfc3339();
        let mut total = 0u64;
        total += self.conn.execute(
            "DELETE FROM memory_raw_events WHERE workspace_id=?1 AND created_at < ?2",
            params![workspace_id, cutoff],
        )? as u64;
        total += self.conn.execute(
            "DELETE FROM memory_episodes WHERE workspace_id=?1 AND created_at < ?2",
            params![workspace_id, cutoff],
        )? as u64;
        total += self.conn.execute(
            "DELETE FROM memory_facts WHERE workspace_id=?1 AND created_at < ?2",
            params![workspace_id, cutoff],
        )? as u64;
        total += self.conn.execute(
            "DELETE FROM event_memory WHERE workspace_id=?1 AND created_at < ?2",
            params![workspace_id, cutoff],
        )? as u64;
        Ok(total)
    }
```

### Code — MCP tools in `crates/brainiak-mcp/src/lib.rs` (add to match block):

```rust
        "delete_memory_event" => {
            let event_id = get_str_param(request, "event_id")?;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let deleted = storage.delete_event_memory(&request.workspace_id, event_id)?;
            Ok(ToolResponse { ok: deleted, output: serde_json::json!({"event_id": event_id, "deleted": deleted}) })
        }
        "delete_episode" => {
            let episode_id = get_str_param(request, "episode_id")?;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let deleted = storage.delete_episode(&request.workspace_id, episode_id)?;
            Ok(ToolResponse { ok: deleted, output: serde_json::json!({"episode_id": episode_id, "deleted": deleted}) })
        }
        "delete_fact" => {
            let fact_id = get_str_param(request, "fact_id")?;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let deleted = storage.delete_fact(&request.workspace_id, fact_id)?;
            Ok(ToolResponse { ok: deleted, output: serde_json::json!({"fact_id": fact_id, "deleted": deleted}) })
        }
        "enforce_retention" => {
            let retention_days = get_u64_param(request, "retention_days", 365) as u32;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let deleted = storage.enforce_retention(&request.workspace_id, retention_days)?;
            Ok(ToolResponse { ok: true, output: serde_json::json!({"workspace_id": request.workspace_id, "retention_days": retention_days, "rows_deleted": deleted}) })
        }
```

### RAI Audit Citation

> *docs/deprecated/audit/responsible-ai-audit.md, Section 8 — Data Retention & Right to be Forgotten:*  
> "No data retention policy — There is no configurable retention period. … No per-event deletion API: Users cannot delete individual memory events, episodes, or facts through the MCP tools or REST API."

> *Section 8, Risk Level:*  
> "**HIGH** — Users cannot selectively delete their data. The absence of a data lifecycle means data accumulates indefinitely."

---

## Task 16.5 — Sensitivity-Gated Retrieval

**Priority:** P1 — blocks sensitivity enforcement at read time  
**Effort:** Medium  
**Impact:** Closes R2 (HIGH); fulfills REC-3

### Problem

The RAI audit states:

> "Sensitivity is not enforced at retrieval time: `search_workspace_memory_db()` and `search_global_knowledge_db()` return results regardless of the caller's authorization level. There is no session-based sensitivity gate on read operations."

The `Session` struct in `brainiak-core` has `sensitive_unlocked_until: Option<DateTime<Utc>>` (line ~337) but it's never wired into any read path.

### Files & Locations

**File A:** `crates/brainiak-storage/src/memory.rs` — modify `list_facts()` at line ~76 to accept `max_sensitivity: Option<&SensitivityLevel>` and add sensitivity filter clause  
**File B:** `crates/brainiak-mcp/src/lib.rs` — modify `search_workspace_memory` handler at line ~618, `search_global_knowledge` at line ~680, and `prepare_context_pack` around line ~2120

### Code — Sensitivity-gated search in MCP layer

**Modify `search_workspace_memory` handler** — add caller sensitivity filtering after search results:

```rust
        "search_workspace_memory" => {
            // ...existing param extraction...
            let caller_max_sensitivity = request.args.get("session_sensitivity")
                .and_then(|v| v.as_str())
                .and_then(|s| SensitivityLevel::from_str(s).ok())
                .unwrap_or(SensitivityLevel::Internal);

            // ...existing search logic...

            let episodes: Vec<_> = scored.iter()
                .filter(|se| {
                    SensitivityLevel::from_str(&se.episode.sensitivity)
                        .map(|s| s <= caller_max_sensitivity)
                        .unwrap_or(false)
                })
                .map(|se| { /* ...existing mapping... */ })
                .collect();
```

**Modify `prepare_context_pack`** — filter `prior_decisions` by sensitivity (~line 2120):

```rust
    let caller_max_sensitivity = request.args.get("session_sensitivity")
        .and_then(|v| v.as_str())
        .and_then(|s| SensitivityLevel::from_str(s).ok())
        .unwrap_or(SensitivityLevel::Internal);

    let prior_decisions: Vec<String> = hybrid_search_episodes(
        &db_path, &request.workspace_id, task, query_emb.as_deref(), 10,
    ).unwrap_or_default().into_iter()
        .filter(|se| {
            SensitivityLevel::from_str(&se.episode.sensitivity)
                .map(|s| s <= caller_max_sensitivity).unwrap_or(false)
        })
        .take(5)
        .map(|se| format!("[{}] {}: {}", se.match_kind, se.episode.title, se.episode.summary))
        .collect();
```

### RAI Audit Citation

> *docs/deprecated/audit/responsible-ai-audit.md, Section 1 — Data Privacy & Sensitivity Classification:*  
> "Sensitivity is not enforced at retrieval time … There is no session-based sensitivity gate on read operations."

> *Architect Review — Priority Adjustments:*  
> "Raise REC-3 (sensitivity-gated retrieval) to Priority 1 … Without read-time enforcement, the `SensitivityLevel` is a label, not a control."

---

## Task 16.6 — Diversity Re-Ranking (MMR)

**Priority:** P2 — improves fairness  
**Effort:** Medium  
**Impact:** Closes R8 (MEDIUM); fulfills REC-10

### Problem

The RAI audit states:

> "No diversity/re-ranking — The retrieval pipeline does not apply any diversity re-ranking. If the top 8 files are all from the same subdirectory, the context pack will be heavily skewed toward that area."

> "Git recency bias: Files changed recently always get a +2.0 bonus regardless of relevance. This systematically favors active development areas over stable, well-tested code."

### File & Location

**File:** `crates/brainiak-retrieval/src/lib.rs` — after `hybrid_rank` (~line 107), before `enforce_budget`

### Code — MMR diversity re-ranking

```rust
/// Applies MMR diversity re-ranking to balance relevance with subdirectory diversity.
/// - diversity_weight 0.0 = pure relevance, 0.5 = balanced (default), 1.0 = pure diversity
pub fn mmr_rerank(mut ranked: Vec<RankedFile>, diversity_weight: f32) -> Vec<RankedFile> {
    if ranked.is_empty() || diversity_weight <= 0.0 { return ranked; }
    let mut selected: Vec<RankedFile> = Vec::new();
    let mut remaining = ranked;
    if let Some(first) = remaining.first().cloned() {
        selected.push(first);
        remaining.remove(0);
    }
    while !remaining.is_empty() {
        let selected_dirs: Vec<Vec<&str>> = selected.iter()
            .map(|rf| rf.path.split(['/', '\\']).collect()).collect();
        let mut best_idx = 0usize;
        let mut best_mmr = f32::NEG_INFINITY;
        for (i, rf) in remaining.iter().enumerate() {
            let path_segments: Vec<&str> = rf.path.split(['/', '\\']).collect();
            let max_overlap = selected_dirs.iter()
                .map(|sd| sd.iter().zip(path_segments.iter()).take_while(|(a,b)| a==b).count() as f32)
                .fold(0.0f32, f32::max);
            let penalty = max_overlap * diversity_weight * 0.5;
            let mmr = rf.score - penalty;
            if mmr > best_mmr { best_mmr = mmr; best_idx = i; }
        }
        let chosen = remaining.remove(best_idx);
        selected.push(RankedFile { reasons: {
            let mut r = chosen.reasons; r.push(format!("mmr({best_mmr:.2})")); r
        }, ..chosen });
    }
    selected
}

pub fn rank_with_diversity(
    index: &IndexOutput, task: &str, recent_changes: &[String],
    budget: &ContextBudget, diversity_weight: f32,
) -> Vec<RankedFile> {
    let ranked = hybrid_rank(index, task, recent_changes);
    let diverse = mmr_rerank(ranked, diversity_weight);
    enforce_budget(diverse, budget)
}
```

**Add `diversity_weight` to `ContextBudget`** — `crates/brainiak-retrieval/src/lib.rs` line ~7:

### BEFORE

```rust
pub struct ContextBudget {
    pub max_tokens: usize,
    pub max_files: usize,
    pub max_snippet_lines: usize,
}
```

### AFTER

```rust
pub struct ContextBudget {
    pub max_tokens: usize,
    pub max_files: usize,
    pub max_snippet_lines: usize,
    #[serde(default = "default_diversity_weight")]
    pub diversity_weight: f32,
}
fn default_diversity_weight() -> f32 { 0.5 }
```

**Integrate in `prepare_context_pack`** — `crates/brainiak-mcp/src/lib.rs` line ~2060:

### BEFORE

```rust
    let ranked = enforce_budget(hybrid_rank(index, task, &recent_changes), &budget);
```

### AFTER

```rust
    let ranked = rank_with_diversity(index, task, &recent_changes, &budget, budget.diversity_weight);
```

### RAI Audit Citation

> *docs/deprecated/audit/responsible-ai-audit.md, Section 2 — Bias & Fairness:*  
> "No diversity/re-ranking — The retrieval pipeline does not apply any diversity re-ranking. If the top 8 files are all from the same subdirectory, the context pack will be heavily skewed toward that area."

> *Section 2 — Potential Bias Vectors:*  
> "Git recency bias: Files changed recently always get a +2.0 bonus regardless of relevance. This systematically favors active development areas over stable, well-tested code."

---

## Task 16.7 — PII/Secret Scrubbing in Context Packs

**Priority:** P0 — CRITICAL  
**Effort:** Medium  
**Impact:** Closes R1 (CRITICAL), R5 (HIGH), R6 (MEDIUM); fulfills REC-1, REC-7

### Problem

The RAI audit's most critical finding:

> "PII leakage through context pack snippets sent to remote providers … `Snippet.content` contains raw file content. If a file contains `password = "hunter2"` and is not in a protected path, the password will be included in the context pack sent to remote providers."

> "Scrubbing is first-match only: `scrubbed_content.find(keyword)` finds only the first occurrence. If the same keyword appears multiple times, only the first value is redacted."

> "No PII detection: The scrubbing only targets technical secrets (API keys, passwords). It does not detect or redact personally identifiable information."

The current secret scrubbing exists ONLY in `record_memory_event` (`crates/brainiak-mcp/src/lib.rs` lines ~1319-1355). Context packs assembled in `prepare_context_pack` pass raw `Snippet.content` through without ANY scrubbing. Embedding queries in `try_embed_query` also send raw text.

### Implementation

Create a shared `scrub_content()` function, apply it at three egress points:
1. `prepare_context_pack` — scrub every `Snippet.content`
2. `try_embed_query` — scrub query text before sending to embedding provider
3. `record_memory_event` — replace existing first-match-only scrubbing

### File & Location

**Create:** `crates/brainiak-mcp/src/scrub.rs` (new file, ~120 lines)

### Code — Iterative, PII-aware content scrubber

```rust
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub struct ScrubbedContent {
    pub content: String,
    pub redacted: bool,
    pub redactions: Vec<String>,
}

static SECRET_KEYWORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(api[_-]?key|apikey|secret[_-]?key|private[_-]?key|password|passwd|token|credential|sk-|ghp_|glpat-|bearer\s|authorization:\s*|aws_secret_access_key)\s*[:=]?\s*([^\s,;}\n]{1,64})").unwrap()
});

static PII_PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| vec![
    ("email", Regex::new(r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}").unwrap()),
    ("phone_us", Regex::new(r"\b\+?1?[-.\s]?\(?\d{3}\)?[-.\s]?\d{3}[-.\s]?\d{4}\b").unwrap()),
    ("credit_card", Regex::new(r"\b(?:\d[ -]*?){13,19}\b").unwrap()),
    ("ipv4", Regex::new(r"\b(?:(?:25[0-5]|2[0-4]\d|[01]?\d\d?)\.){3}(?:25[0-5]|2[0-4]\d|[01]?\d\d?)\b").unwrap()),
    ("ssn_us", Regex::new(r"\b\d{3}[-]\d{2}[-]\d{4}\b").unwrap()),
]);

static HIGH_ENTROPY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b[A-Za-z0-9+/=]{40,}\b").unwrap()
});

/// Scrub content by applying ALL PII and secret patterns iteratively.
/// Unlike the old first-match-only approach, this redacts ALL matches.
pub fn scrub_content(content: &str) -> ScrubbedContent {
    let mut result = content.to_string();
    let mut redactions: Vec<String> = Vec::new();

    // Phase 1: Secret keyword patterns (iterative — all matches)
    loop {
        let before = result.clone();
        result = SECRET_KEYWORDS.replace_all(&result, |caps: &regex::Captures| {
            let keyword = caps.get(1).map(|m| m.as_str()).unwrap_or("secret");
            format!("{}***REDACTED***", keyword)
        }).to_string();
        if result == before { break; }
        redactions.push("secret_pattern".to_string());
    }

    // Phase 2: PII patterns
    for (name, pattern) in PII_PATTERNS.iter() {
        let matches: Vec<_> = pattern.find_iter(&result).collect();
        if !matches.is_empty() {
            for m in matches.iter().rev() {
                result.replace_range(m.range(), "***REDACTED***");
            }
            redactions.push(format!("pii_{name}"));
        }
    }

    // Phase 3: High-entropy strings
    let ent_matches: Vec<_> = HIGH_ENTROPY.find_iter(&result).collect();
    if !ent_matches.is_empty() {
        for m in ent_matches.iter().rev() {
            result.replace_range(m.range(), "***REDACTED***");
        }
        redactions.push("high_entropy".to_string());
    }

    ScrubbedContent { content: result, redacted: !redactions.is_empty(), redactions }
}
```

### Integration Point 1 — `prepare_context_pack` snippet scrubbing (~line 2082)

### BEFORE

```rust
    let snippets: Vec<Snippet> = retrieved_snippets.iter().map(|s| Snippet {
        file: s.file.clone(), reason: s.reason.clone(), content: s.content.clone(),
    }).collect();
```

### AFTER

```rust
    let snippets: Vec<Snippet> = retrieved_snippets.iter().map(|s| {
        let scrubbed = scrub::scrub_content(&s.content);
        if scrubbed.redacted {
            eprintln!("brainiak-mcp: scrubbed {} redactions in snippet from {}: {:?}",
                scrubbed.redactions.len(), s.file, scrubbed.redactions);
        }
        Snippet { file: s.file.clone(), reason: s.reason.clone(), content: scrubbed.content }
    }).collect();
```

### Integration Point 2 — `try_embed_query` (~line 40)

### BEFORE

```rust
    let resp = client.embed(req).await.ok()?;
```

### AFTER

```rust
    let scrubbed_query = scrub::scrub_content(query);
    let req = EmbeddingRequest { model, input: vec![scrubbed_query.content] };
    let resp = client.embed(req).await.ok()?;
```

### Integration Point 3 — `record_memory_event` (replace lines ~1319-1355)

Replace the entire first-match-only scrubbing block with:

```rust
            let scrubbed = scrub::scrub_content(content);
            let scrubbed_content = scrubbed.content;
            if scrubbed.redacted {
                eprintln!("brainiak-mcp: record_memory_event scrubbed {} redactions: {:?}",
                    scrubbed.redactions.len(), scrubbed.redactions);
            }
```

### Module declaration — add to `crates/brainiak-mcp/src/lib.rs` line 1

### BEFORE

```rust
use anyhow::Result;
```

### AFTER

```rust
mod scrub;

use anyhow::Result;
```

### RAI Audit Citation

> *docs/deprecated/audit/responsible-ai-audit.md, Section 5 — Content Filtering & PII Protection:*  
> "**CRITICAL** — PII and secrets can leak to remote model providers through context pack snippets and embedding queries. The scrubbing is incomplete and only applies to one code path."

> *Section 5, Gaps:*  
> "No PII detection: The scrubbing only targets technical secrets (API keys, passwords). It does not detect or redact personally identifiable information. … Scrubbing is first-match only."

> *Security Review:*  
> "Raise REC-1 (content scanning in `prepare_context_pack`) to P0 if any remote provider is configured — this is an active data exfiltration path, not a future risk."

> *AI Architect Review:*  
> "Elevate REC-7 (extend secret scrubbing) to P0 for embedding queries specifically — `try_embed_query` sends raw task text to embedding providers. This is an active, undetected leakage channel."

---

## Dependency Graph

```mermaid
graph TD
    A[16.1 SensitivityLevel enum] --> B[16.5 Sensitivity-gated retrieval]
    A --> C[16.7 PII/secret scrubbing]
    A --> D[16.2 DataGovernanceService trait]
    D --> E[16.3 Consent flow]
    D --> F[16.4 Data lifecycle]
    D --> C
    C --> G[prepare_context_pack integration]
    C --> H[try_embed_query integration]
    B --> G
    E --> G
    16.6[Diversity re-ranking MMR] --> G
```

## Execution Order

1. **16.1** first — `SensitivityLevel` enum is a compile-time dependency for ALL other tasks
2. **16.2** second — `DataGovernanceService` trait defines the contract
3. **16.1 + 16.2** unlock parallel work on **16.3**, **16.4**, **16.7**
4. **16.5** depends on **16.1** (enum)
5. **16.6** is independent — can be done in parallel with any task
6. **16.7** is the integration point — applies scrubbing to all egress paths

## Verification Checklist

- [ ] `SensitivityLevel` enum compiles with `PartialOrd`, `FromStr`, `Display`, serde round-trip
- [ ] `EventMemory.sensitivity` changed from `String` to `SensitivityLevel` — all call sites updated
- [ ] `DataGovernanceService` trait is in `brainiak-policy::governance` module
- [ ] `grant_consent`, `revoke_consent`, `list_consent` tools work end-to-end via MCP
- [ ] `prepare_context_pack` checks consent before including sensitive content
- [ ] `delete_memory_event`, `delete_episode`, `delete_fact` delete exactly one row
- [ ] `enforce_retention` purges events older than retention_days
- [ ] `search_workspace_memory` filters results by SensitivityLevel
- [ ] `mmr_rerank` produces diverse file selections with diversity_weight=0.5
- [ ] `scrub_content` redacts ALL occurrences (not just first-match)
- [ ] Context pack snippets are scrubbed before assembly
- [ ] Embedding queries are scrubbed before sending to remote providers
- [ ] `cargo test` passes for all affected crates
- [ ] `cargo clippy` has no new warnings

