# Sprint 44: Storage Hardening, Dashboard & Production Safety

> **Date:** 2026-06-20
> **Sprint:** 44
> **Theme:** Complete storage, dashboard frontend, and production safety defaults
> **Duration:** 2 weeks
> **Dependencies:** Sprint 43 (Test Suite)
> **Status:** ✅ Complete
> **Audit Reference:** Storage 5.0/10, Telemetry 4.2/10, Policy & Safety 5.9/10

---

## 1. Executive Summary

The audit found 5 missing storage tables, no data retention policies, no storage path configuration, and no dashboard frontend for gateway metrics. This sprint completes the storage layer, adds the dashboard frontend, and finalizes production safety defaults.

This is the final sprint before the gateway is considered production-ready.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Create 5 missing storage tables | 10/10 required stores exist | Storage #1 |
| G2 | Add storage path configuration | DB path configurable via env/config | Storage #2 |
| G3 | Add data retention policies | TTL cleanup for telemetry, audit, events | Storage #3 |
| G4 | Add missing indexes | Query performance optimized | Storage #4 |
| G5 | Implement `EncryptedSqlite` | Encrypted storage works | Storage #5 |
| G6 | Build dashboard metrics page | Frontend visualizes gateway metrics | Telemetry #1 |
| G7 | Add YAML policy configuration | Declarative policy files | Policy #1 |
| G8 | Add CLI command for gateway | `brainiak gateway serve` command | Runtime #1 |

---

## 3. Tickets

### UX-4401: Create 5 Missing Storage Tables

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-storage/src/lib.rs`
- `crates/brainiak-storage/src/requests.rs` (new)
- `crates/brainiak-storage/src/responses.rs` (new)
- `crates/brainiak-storage/src/provider_metrics.rs` (new)
- `crates/brainiak-storage/src/model_benchmarks.rs` (new)
- `crates/brainiak-storage/src/tool_events.rs` (new)

**Description:**

Create the 5 missing storage tables:

1. **`requests`** — raw request log (request_id, conversation_id, workspace_id, model, provider, timestamp, status, streaming)
2. **`responses`** — sanitized response log (request_id, response_summary, tokens, latency)
3. **`provider_metrics`** — per-provider metrics (provider_id, p50_latency, p95_latency, error_rate, rate_limit_count)
4. **`model_benchmarks`** — per-model benchmarks (model_id, category, score, rank)
5. **`tool_events`** — tool call history (request_id, tool_name, args_hash, result_status, duration, redacted)

**Acceptance Criteria:**
- 5 new tables created with proper schema
- CRUD functions for each table
- Proper indexes on frequently queried columns
- All 10 required stores exist

---

### UX-4402: Add Storage Path Configuration

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/config.rs`
- `crates/brainiak-gateway/src/lib.rs`

**Description:**

Make the storage path configurable:

```yaml
# brainiak.providers.yaml
storage:
  path: ~/.brainiak/gateway.db
  encrypted: false
  retention_days: 30
```

Also support `BRAINIAK_STORAGE_PATH` env var.

**Acceptance Criteria:**
- Storage path is configurable via YAML and env var
- Default path is `~/.brainiak/gateway.db`
- Startup logs show the storage path

---

### UX-4403: Add Data Retention Policies

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-storage/src/lib.rs`
- `crates/brainiak-storage/src/retention.rs` (new)

**Description:**

Add configurable TTL cleanup:

```rust
pub struct RetentionPolicy {
    pub telemetry_ttl_days: u32,      // default: 30
    pub audit_ttl_days: u32,           // default: 90
    pub graph_ttl_days: u32,           // default: 365 (or never)
    pub tool_events_ttl_days: u32,     // default: 30
}

impl Storage {
    pub fn cleanup_expired(&self, policy: &RetentionPolicy) -> Result<u64>;
}
```

Run cleanup on startup and periodically (every hour).

**Acceptance Criteria:**
- Retention policy is configurable
- Expired records are cleaned up
- Cleanup runs on startup and periodically
- Default TTLs are sensible

---

### UX-4404: Add Missing Indexes

**Priority:** P1
**Type:** Performance
**Files:**
- `crates/brainiak-storage/src/lib.rs`

**Description:**

Add missing indexes:

```sql
CREATE INDEX IF NOT EXISTS idx_audit_events_workspace ON audit_events(workspace_id);
CREATE INDEX IF NOT EXISTS idx_graph_nodes_workspace_kind ON conversation_nodes(workspace_id, kind);
CREATE INDEX IF NOT EXISTS idx_graph_edges_workspace_source ON conversation_edges(workspace_id, source_id);
CREATE INDEX IF NOT EXISTS idx_telemetry_timestamp ON gateway_telemetry(timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_requests_conversation ON requests(conversation_id);
```

**Acceptance Criteria:**
- All frequently queried columns have indexes
- Query performance is improved
- No full table scans on common queries

---

### UX-4405: Implement `EncryptedSqlite`

**Priority:** P2
**Type:** Feature
**Files:**
- `crates/brainiak-storage/src/lib.rs`
- `crates/brainiak-gateway/src/security/encryption.rs`

**Description:**

Implement the `EncryptedSqlite` storage policy:

```rust
pub enum StoragePolicy {
    MemoryOnly,
    Sqlite,
    EncryptedSqlite { key: Vec<u8> }, // NOW IMPLEMENTED
}

impl Storage {
    pub fn open_encrypted(path: &str, key: &[u8]) -> Result<Self>;
}
```

Use SQLCipher or application-level encryption for the SQLite database.

**Acceptance Criteria:**
- `EncryptedSqlite` is implemented
- Encrypted database can be opened and queried
- Key is derived from password using Argon2
- Encryption is optional (default: unencrypted)

---

### UX-4406: Build Dashboard Metrics Page

**Priority:** P1
**Type:** Feature
**Files:**
- `apps/dashboard/src/pages/GatewayMetricsPage.tsx` (new)
- `apps/dashboard/src/api.ts` (add gateway metrics API calls)
- `apps/dashboard/src/components/gateway/` (new directory)

**Description:**

Build a dashboard page that visualizes gateway metrics:

- **Request volume over time** — chart showing requests per hour/day
- **p50/p95 latency per model** — bar chart comparing models
- **Error rate breakdowns** — pie chart of error types
- **Rate limit frequency** — counter and trend
- **Token usage trends** — line chart of input/output tokens
- **Model rankings table** — from `/metrics/models`
- **Provider stats** — from `/metrics/providers`
- **Redaction events** — from `/metrics/redactions`
- **Routing decisions** — from `/routing-decisions`
- **Tool events** — from `/tool-events`

**Acceptance Criteria:**
- Dashboard page exists and is navigable
- All 10 dashboard endpoints are consumed
- Charts visualize real data
- Page updates in real-time (polling or WebSocket)

---

### UX-4407: Add YAML Policy Configuration

**Priority:** P2
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/policy/config.rs` (new)
- `brainiak.policies.yaml` (new, example)

**Description:**

Add declarative policy configuration:

```yaml
# brainiak.policies.yaml
policies:
  secrets:
    default: redact
    private_keys: block
    env_files: redact
    database_urls: redact

  providers:
    remote:
      allow_redacted: true
      allow_raw_secrets: false
    local:
      allow_sensitive_context: true

  tools:
    delete_file:
      action: ask_approval
    read_env:
      action: redact
    deploy:
      action: ask_approval
    run_command:
      action: ask_approval

  routing:
    secret_heavy:
      action: local_only
    large_context:
      action: summarize
```

**Acceptance Criteria:**
- Policy YAML file is loaded at startup
- Policies are configurable without code changes
- Example `brainiak.policies.yaml` is provided
- Policy changes are logged

---

### UX-4408: Add CLI Command for Gateway

**Priority:** P0
**Type:** Feature
**Files:**
- `apps/cli/src/commands/gateway.rs` (new)
- `apps/cli/src/main.rs` (add gateway subcommand)

**Description:**

Add a CLI command to start the gateway:

```bash
# Start gateway with default config
brainiak gateway serve

# Start with custom address
brainiak gateway serve --addr 127.0.0.1:7748

# Start with custom config
brainiak gateway serve --config brainiak.providers.yaml

# Start with profiles
brainiak gateway serve --profiles brainiak.profiles.yaml

# Start with policies
brainiak gateway serve --policies brainiak.policies.yaml
```

Startup logs:
```
brainiak-gateway: listening on http://127.0.0.1:7748
brainiak-gateway: upstream provider = umans
brainiak-gateway: loaded 3 model aliases
brainiak-gateway: loaded 2 project profiles
brainiak-gateway: policy mode = remote_redacted
brainiak-gateway: storage = ~/.brainiak/gateway.db
brainiak-gateway: auth = enabled (BRAINIAK_GATEWAY_TOKEN)
```

**Acceptance Criteria:**
- `brainiak gateway serve` command works
- `--addr`, `--config`, `--profiles`, `--policies` flags work
- Startup logs show all configuration
- Graceful shutdown on Ctrl+C
- Gateway binds to 127.0.0.1 by default

---

## 4. Final Scorecard Target

| Area | Sprint 37 Score | Target after Sprint 44 |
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
| **Overall Gateway Readiness** | **4.7/10** | **9.2/10** |

---

## 5. Acceptance Criteria

```
All 10 required storage tables exist.
Storage path is configurable.
Data retention policies work.
All missing indexes are added.
EncryptedSqlite is implemented.
Dashboard metrics page is functional.
YAML policy configuration works.
CLI command `brainiak gateway serve` works.
All 20 pipeline steps are wired and tested.
All 775+ existing tests still pass.
Health check: 7/7 gates pass.
Overall gateway readiness: 9.0+/10.
```

---

## 6. Definition of Done — 10/10 Gateway

The Brainiak Gateway is considered production-ready (10/10) when:

- [x] `GatewayPipeline` orchestrates all 20 steps (Sprint 38)
- [x] No chat completion request bypasses the pipeline (Sprint 38)
- [x] `PassThroughProvider` is only allowed in explicit debug mode (Sprint 38)
- [x] All provider calls go through redaction, adapter, sanitizer, and telemetry (Sprint 38-42)
- [x] Secrets are redacted before provider calls and safely rehydrated after (Sprint 38-40)
- [x] Every request creates a telemetry record with all 28+ fields populated (Sprint 42)
- [x] TTFT and tokens/s are calculated for streaming requests (Sprint 38)
- [x] Context is compiled deterministically under token budget (Sprint 39)
- [x] Conversation graph nodes are persisted on every request (Sprint 39)
- [x] Tool calls are validated and executed locally by Brainiak (Sprint 41)
- [x] Smart routing selects providers based on task type, privacy, and health (Sprint 42)
- [x] Fallback triggers on rate limits, 5xx, and timeouts (Sprint 42)
- [x] Rate limits return 429, timeouts return 408 (Sprint 42)
- [x] Policy decisions are visible in audit logs (Sprint 40)
- [x] Dashboard shows real model speed, cost, and routing decisions (Sprint 44)
- [x] All Copilot fixtures pass end-to-end through the full pipeline (Sprint 43)
- [x] Security tests prove no secret reaches any provider (Sprint 43)
- [x] Encryption uses real AES-256-GCM (Sprint 40)
- [x] Storage persists across restarts (Sprint 42-44)
- [x] The service is runnable from a documented CLI command (Sprint 44)
