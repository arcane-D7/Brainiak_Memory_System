# Storage & Persistence Audit Report — Brainiak Gateway

**Date**: 2026-06-20  
**Scope**: `brainiak-storage` crate + `brainiak-gateway` storage usage  
**Focus**: Storage backend, required stores, migrations, sensitive data handling, persistence guarantees

---

## 1. Storage Backend

| Property | Value |
|----------|-------|
| Engine | SQLite via `rusqlite` |
| WAL mode | Enabled (`PRAGMA journal_mode=WAL`) |
| Foreign keys | Enabled (`PRAGMA foreign_keys=ON`) |
| Connection | Single `Connection` per `Storage` instance |
| File path | `Storage::open(path: &str)` — caller provides path |
| In-memory | Supported via `Storage::open(":memory:")` |

**Assessment**: Solid choice for a local-first desktop AI gateway. WAL mode provides concurrent read performance. Single-connection model is appropriate for single-user desktop use. No connection pooling needed.

---

## 2. Storage Table Inventory

The `brainiak-storage` crate defines **all** tables in `Storage::migrate()` (in `lib.rs`). Each table is created with `CREATE TABLE IF NOT EXISTS`. Below is the full inventory:

| # | Table | Schema Module | Purpose | Persistent | Indexed |
|---|-------|---------------|---------|------------|---------|
| 1 | `schema_migrations` | `lib.rs` | Migration version tracking | ✅ | PRIMARY KEY |
| 2 | `app_config` | `lib.rs` | Key-value app config | ✅ | PRIMARY KEY (key) |
| 3 | `users` | `lib.rs` | Password hash + recovery key | ✅ | PRIMARY KEY (id) |
| 4 | `workspaces` | `workspaces.rs` | Workspace records (roots, modes) | ✅ | PRIMARY KEY (id) |
| 5 | `workspace_policies` | `workspaces.rs` | Per-workspace policy JSON | ✅ | PRIMARY KEY (workspace_id) |
| 6 | `mcp_clients` | `mcp_clients.rs` | Registered MCP client info | ✅ | PRIMARY KEY (id) |
| 7 | `model_providers` | `model_providers.rs` | Provider config (refs secret env vars) | ✅ | PRIMARY KEY (id) |
| 8 | `subagent_profiles` | `subagent_profiles.rs` | Subagent profile JSON | ✅ | PRIMARY KEY (id) |
| 9 | `audit_events` | `audit_events.rs` | System audit event log | ✅ | PRIMARY KEY (id); **no secondary indexes** |
| 10 | `memory_raw_events` | `memory.rs` | Raw memory event payloads | ✅ | PRIMARY KEY (id) |
| 11 | `memory_episodes` | `memory.rs` | Consolidated memory episodes | ✅ | PRIMARY KEY (id) |
| 12 | `memory_facts` | `memory.rs` | Verified facts with confidence | ✅ | PRIMARY KEY (id) |
| 13 | `graph_nodes` | `graph.rs` | Knowledge graph nodes (generic) | ✅ | PRIMARY KEY (id); **no secondary indexes** |
| 14 | `graph_edges` | `graph.rs` | Knowledge graph edges (generic) | ✅ | PRIMARY KEY (id); **no secondary indexes** |
| 15 | `backup_manifests` | `lib.rs` | Encrypted backup metadata | ✅ | PRIMARY KEY (id) |
| 16 | `agent_runs` | `agent_runs.rs` | Agent execution records | ✅ | PRIMARY KEY (id) |
| 17 | `projects` | `projects.rs` | Project metadata | ✅ | PRIMARY KEY (id) |
| 18 | `project_index_status` | `lib.rs` | Index state per project | ✅ | PRIMARY KEY (project_id) |
| 19 | `project_relations` | `lib.rs` | Project dependency relations | ✅ | PRIMARY KEY (id) |
| 20 | `conversations` | `conversations.rs` | Imported conversation headers | ✅ | PRIMARY KEY (id) |
| 21 | `conversation_messages` | `conversations.rs` | Imported message content | ✅ | PRIMARY KEY (id) |
| 22 | `compaction_markers` | `lib.rs` | Conversation compaction points | ✅ | PRIMARY KEY (id) |
| 23 | `conversation_import_runs` | `lib.rs` | Import job tracking | ✅ | PRIMARY KEY (id) |
| 24 | `event_memory` | `event_memory.rs` | Event memory (Phase 6) | ✅ | Composite unique index on `(workspace_id, dedupe_key, event_type, sensitivity)` |
| 25 | `workflow_skills` | `workflow_skills.rs` | Extracted workflow skills (Phase 7) | ✅ | PRIMARY KEY (id) |
| 26 | `custom_tasks` | `custom_tasks.rs` | User-defined sandbox tasks | ✅ | COMPOSITE PRIMARY KEY (workspace_id, id) |
| 27 | `policies` | `lib.rs` | Tool policies (Sprint 26) | ✅ | PRIMARY KEY (id) |
| 28 | `workspace_api_keys` | `lib.rs` | Hashed workspace API keys | ✅ | PRIMARY KEY (workspace_id) |
| 29 | `telemetry_config` | `lib.rs` | Telemetry enable/disable flag | ✅ | CHECK (id = 1) singleton |
| 30 | `policy_audit_log` | `policy_audit.rs` | Secret firewall audit events (Sprint 31) | ✅ | Indexes: `request_id`, `workspace_id`, `timestamp` |
| 31 | `conversation_nodes` | `conversation_graph.rs` | Conversation graph typed nodes (Sprint 33) | ✅ | Indexes: `conversation_id`, `project_id`, `node_type` |
| 32 | `conversation_edges` | `conversation_graph.rs` | Conversation graph typed edges (Sprint 33) | ✅ | Indexes: `source_node_id`, `target_node_id` |
| 33 | `gateway_telemetry` | `telemetry.rs` | AI gateway request metrics (Sprint 35) | ✅ | Indexes: `request_id`, `provider`, `model_served`, `timestamp`, `workspace_id` |

**Total: 33 tables**. All persistent (SQLite). 17 modules in `crates/brainiak-storage/src/`.

### Index Coverage Notes

- **Well-indexed**: `gateway_telemetry` (5 indexes), `policy_audit_log` (3 indexes), `conversation_nodes` (3 indexes), `conversation_edges` (2 indexes), `event_memory` (1 composite unique)
- **Under-indexed**: `audit_events` (no secondary index — filtered by `workspace_id` in all queries), `graph_nodes` (queried by `workspace_id` + `kind` — no index), `graph_edges` (queried by `workspace_id` + `source_id` — no index)
- **Not indexed**: All other tables rely on PRIMARY KEY lookups only. For tables expected to grow large (e.g., `memory_facts`, `agent_runs`), this could become a performance concern.

---

## 3. Required Stores Coverage

From the external audit report, the gateway needs 10 specific stores:

| # | Required Store | Status | Implementation | Details |
|---|---------------|--------|----------------|---------|
| 1 | **requests** | ❌ **Missing** | — | No dedicated `requests` table. Raw request bodies are not persisted. The `AuditMode` can optionally save post-redaction prompts but there's no structured request store. |
| 2 | **responses** | ❌ **Missing** | — | No dedicated `responses` table. Raw provider responses can be optionally captured via `AuditModeConfig.save_raw_provider_response` but only in memory, not persisted to a structured table. |
| 3 | **telemetry** | ✅ **Exists** | `gateway_telemetry` table + `TelemetryStore` adapter | Full CRUD in `crates/brainiak-storage/src/telemetry.rs`. 26 columns covering tokens, latency, errors, secrets, websearch, context injection. Properly indexed. |
| 4 | **policy_events** | ✅ **Exists** | `policy_audit_log` table | CRUD in `crates/brainiak-storage/src/policy_audit.rs`. Stores counts and decisions. No actual secret payload. Indexed by request, workspace, timestamp. |
| 5 | **graph_nodes** | ✅ **Exists** (two variants) | `graph_nodes` (generic) + `conversation_nodes` (Sprint 33) | Generic graph: `crates/brainiak-storage/src/graph.rs`. Conversation graph: `conversation_graph.rs`. Both persisted to SQLite. |
| 6 | **graph_edges** | ✅ **Exists** (two variants) | `graph_edges` (generic) + `conversation_edges` (Sprint 33) | Same split as graph_nodes. Both persistent. |
| 7 | **provider_metrics** | ❌ **Missing** | — | No dedicated table. Provider stats (latency, error rates, etc.) are computed on-the-fly from `gateway_telemetry` data in `routes/metrics.rs`. No pre-aggregated provider_metrics store exists. |
| 8 | **model_benchmarks** | ❌ **Missing** | — | `ModelBenchmark::generate_rankings()` in `telemetry/benchmark.rs` computes rankings entirely in-memory from the `MetricsCollector` (ring buffer). Rankings are **never persisted** to SQLite. |
| 9 | **redaction_events** | ⚠️ **Partial** | `policy_audit_log` + in-memory `PolicyAuditLogger` | The storage crate has `policy_audit_log` table storing counts/metadata. The gateway's `security/audit.rs` has an in-memory-only `PolicyAuditLogger`. No table stores actual redacted content (which is correct for security). However, the in-memory logger is **not persisted** across restarts. |
| 10 | **tool_events** | ❌ **Missing** | — | No `tool_events` table. `agent_runs` stores tool call JSON in `steps_json` but there's no structured tool event store with searchable properties per tool invocation. |

### Coverage Summary

| Status | Count |
|--------|-------|
| ✅ Exists | 4 (telemetry, policy_events, graph_nodes, graph_edges) |
| ⚠️ Partial | 1 (redaction_events) |
| ❌ Missing | 5 (requests, responses, provider_metrics, model_benchmarks, tool_events) |

**Coverage: 4.5/10 stores fully or partially implemented.**

---

## 4. Migration Support

**Status: ✅ Supported**

The `Storage::migrate()` method implements a two-phase migration strategy:

### Phase 1: Full schema (table creation)
- Uses `CREATE TABLE IF NOT EXISTS` for all 33 tables
- Creates all indexes with `CREATE INDEX IF NOT EXISTS`
- Idempotent — safe to run on every startup
- Entire batch wrapped in `conn.execute_batch()`

### Phase 2: Additive column migrations
- `add_column_if_not_exists(table, column, type)` helper
- Uses `PRAGMA table_info(table)` to check column existence
- Executes `ALTER TABLE ... ADD COLUMN` only if column is missing
- Currently adds: `dedupe_key`, `embedding`, `embedding_model`, `project_id`, `category`, `language`, `tags`, `source_url` to various tables
- Input validation: table/column names restricted to `[a-zA-Z0-9_]` to prevent SQL injection

### Missing migration features
- ❌ No versioned migration files (no `001_initial.sql`, `002_add_indexes.sql` pattern)
- ❌ No rollback/undo capability
- ❌ No migration history beyond `schema_migrations` existence check (the table exists but is never written to — version tracking is unused)
- ⚠️ Destructive operations (DROP, ALTER with column removal) are not supported

---

## 5. Sensitive Data Handling

### 5.1 Secret Mappings: Memory-Only by Default

**Status: ✅ Compliant**

The `SecretVault` in `crates/brainiak-gateway/src/security/vault.rs`:
- Default storage policy is `StoragePolicy::MemoryOnly`
- Secrets stored in `Arc<Mutex<HashMap<PlaceholderId, VaultEntry>>>` — never touches disk
- `StoragePolicy::NeverStore` supported for complete private keys (no value retained)
- `StoragePolicy::EncryptedSqlite` is **declared but not implemented** (explicitly commented: "not implemented in Sprint 31")
- HMAC-SHA256 fingerprinting for deduplication without exposing raw secrets
- Thread-safe via `Arc<Mutex<>>`

### 5.2 Raw Prompt Logging: Disabled by Default

**Status: ✅ Compliant**

`AuditModeConfig` in `security/audit_mode.rs`:
- `save_prompt_before_redaction: false` (default)
- `save_prompt_after_redaction: false` (default)
- `should_save_pre_redaction_prompt()` **always returns false** — hardcoded safety invariant
- Pre-redaction prompt is **always cleared** in `record_audit_data()` regardless of config

### 5.3 Raw Provider Response Logging: Disabled by Default

**Status: ✅ Compliant**

`AuditModeConfig`:
- `save_raw_provider_response: false` (default)
- `save_sanitized_response: false` (default)
- Only explicitly enabled by user configuration

### 5.4 Encrypted Storage: Optional but Not Implemented

**Status: ⚠️ Declared but not implemented**

- `StoragePolicy::EncryptedSqlite` exists as an enum variant
- Comment: "not implemented in Sprint 31 — all secrets are MemoryOnly"
- No encryption layer exists for SQLite (no SQLCipher, no page-level encryption)
- No column-level encryption for sensitive fields
- Backup encryption exists via `backup_manifests` table (hash + nonce + encrypted_size_bytes), but this is for backup payloads, not the primary database

### 5.5 Conversation Graph Content Redaction

**Status: ✅ Compliant**

- `StoredConversationNode.content_redacted` — content must be pre-sanitized before storage
- Module documentation explicitly states: "Secrets are NEVER stored in clear text"
- `SecurityLabel::Secret` nodes are excluded from retrieval (`is_excluded_from_retrieval()` returns true)
- Policy audit log stores only counts and placeholder IDs, never raw secrets

---

## 6. Restart Persistence

| Store | Survives Restart? | Implementation |
|-------|-------------------|----------------|
| Telemetry metrics | ⚠️ **Partial** | `gateway_telemetry` SQLite table ✅ persisted. BUT the gateway's `MetricsCollector` is an **in-memory ring buffer** (10K entries, lost on restart). The gateway only uses the in-memory collector for dashboard/metrics routes. The `TelemetryStore` adapter exists but is **not wired into the gateway startup** (`GatewayState` has no storage reference). |
| Graph nodes | ✅ Yes | Both `graph_nodes` and `conversation_nodes` persisted to SQLite |
| Graph edges | ✅ Yes | Both `graph_edges` and `conversation_edges` persisted to SQLite |
| Policy audit events | ✅ Yes | `policy_audit_log` table persisted. BUT the gateway's `PolicyAuditLogger` is memory-only (not wired to storage). |
| System audit events | ✅ Yes | `audit_events` table persisted |
| In-memory policy logger | ❌ No | `PolicyAuditLogger` in `security/audit.rs` is explicitly memory-only. Comment says: "In production, events should also be persisted to the policy_audit_log table in SQLite" — this is **not done**. |

**Key gap**: The gateway has two parallel telemetry systems — an in-memory `MetricsCollector` (used by all dashboard/metrics routes) and a `TelemetryStore` (exists but unused). After restart, all dashboard data is lost unless `TelemetryStore` is wired in.

---

## 7. Storage Path Configurability

**Status: ❌ Not configurable**

- `GatewayState` has no storage path, database reference, or `Storage` instance
- `GatewayConfig` in `config.rs` handles only provider YAML config — no storage section
- `TelemetryStore::open(path)` takes a path parameter, but no caller provides a configured path
- No environment variable, config file key, or CLI argument for the database path
- The caller of `Storage::open()` is responsible for path management — currently only used in tests with `":memory:"`

---

## 8. Data Retention Policies

**Status: ❌ No retention policies**

| Aspect | Finding |
|--------|---------|
| Time-based TTL | None. No table has a `created_at < datetime('now', '-X days')` cleanup. |
| Size-based eviction | Only the in-memory `MetricsCollector` (10K ring buffer). **No SQLite table has a row limit or eviction trigger.** |
| Archival | No archival/rotation mechanism for any table. |
| Purging | No `DELETE` routines for old data. `backup_manifests` accumulates indefinitely. |
| `telemetry_config` | Has a singleton row but governs only on/off — no retention period. |

Over time, telemetry, audit, graph, and memory tables will grow unbounded.

---

## 9. Crate Separation

**Status: ✅ Proper separation with concerns**

| Aspect | Finding |
|--------|---------|
| Crate boundary | `brainiak-storage` is a separate crate with its own `Cargo.toml`. Gateway depends on it. |
| Gateway adapter | `TelemetryStore` in `gateway/src/telemetry/storage.rs` wraps `brainiak_storage::Storage` — proper adapter pattern. |
| Type reuse | Gateway uses `brainiak_storage::StoredTelemetry` / `StoredConversationNode` re-exported types. |
| Graph split | ⚠️ **Design concern**: General graph types (`StoredGraphNode`, `StoredGraphEdge`) are in `brainiak-storage`. Conversation graph types (`StoredConversationNode`, `StoredConversationEdge`) are also in `brainiak-storage`. BUT the **graph logic** (scoring, retrieval, progression) lives in `brainiak-gateway::graph/`. This means the gateway has in-memory `GraphNode` types in `graph/nodes.rs` that are different from the stored `StoredGraphNode` in the storage crate, requiring conversion. |
| Dependency direction | `brainiak-gateway` → `brainiak-storage` (correct). Storage crate depends on `brainiak-core` and `brainiak-sandbox`. |

---

## 10. Score & Recommendations

### Score: **5/10**

| Criterion | Score | Notes |
|-----------|-------|-------|
| Storage backend robustness | 2/2 | SQLite with WAL, proper error handling |
| Required stores coverage | 1.5/4 | 4 of 10 exist, 1 partial, 5 missing |
| Migration support | 1.5/2 | Additive migrations work; no versioned files, no rollbacks |
| Sensitive data handling | 2/2 | Memory-only secrets by default, logging disabled by default, content redacted |
| Restart persistence | 0.5/1 | Graph persists; telemetry adapter exists but not wired |
| Index coverage | 0.5/1 | Good on new tables; `audit_events`, `graph_nodes`, `graph_edges` under-indexed |
| Path configurability | 0/1 | No storage path config mechanism |
| Retention policies | 0/1 | No TTL, no eviction, no archival |
| Crate separation | 1/1 | Clean separation with adapter pattern |

**Overall: 5/10**

### Top 5 Recommendations

1. **Create the 5 missing stores**: Add `requests`, `responses`, `provider_metrics`, `model_benchmarks`, and `tool_events` tables to the storage crate. Wire the gateway to persist these through the existing `TelemetryStore`/adapter pattern. Model benchmarks should be persisted so rankings survive restart.

2. **Wire `TelemetryStore` into gateway startup**: Add a `Storage` or `TelemetryStore` field to `GatewayState`. Replace the in-memory-only `MetricsCollector` with the SQLite-backed `TelemetryStore` for dashboard/metrics routes, or use the in-memory collector as a hot cache with SQLite as the durable backing store.

3. **Add missing indexes**: Create indexes on `audit_events(workspace_id)`, `graph_nodes(workspace_id, kind)`, and `graph_edges(workspace_id, source_id)` to match query patterns used in the codebase.

4. **Implement storage path configuration**: Add a `[storage]` section to the YAML config (or use `BRAINIAK_STORAGE_PATH` env var) with a configurable DB path, and optionally `encryption_key` for the declared-but-unimplemented encrypted SQLite mode.

5. **Add data retention policies**: Implement a periodic cleanup routine (configurable TTL) for `gateway_telemetry`, `policy_audit_log`, `audit_events`, and `memory_raw_events`. Add a `max_rows` cap or time-based eviction. Also persist the gateway's `PolicyAuditLogger` to the SQLite `policy_audit_log` table instead of keeping it memory-only.

---

## Appendix A: Gateway Storage Architecture Diagram

```
brainiak-gateway
│
├── GatewayState
│   ├── provider_config        (in-memory, from config)
│   ├── gateway_config         (in-memory, from YAML)
│   └── metrics_collector      (in-memory ring buffer, LOST ON RESTART)
│
├── security/
│   ├── vault.rs               (SecretVault — memory-only HashMap)
│   ├── audit.rs               (PolicyAuditLogger — memory-only Vec)
│   └── audit_mode.rs          (AuditModeConfig — config flags)
│
├── telemetry/
│   ├── metrics.rs             (MetricsCollector — in-memory ring buffer)
│   ├── storage.rs             (TelemetryStore — wraps brainiak_storage)
│   ├── benchmark.rs           (ModelBenchmark — in-memory computation)
│   └── normalization.rs       (UsageNormalizer — stateless)
│
├── graph/
│   ├── nodes.rs               (GraphNode — in-memory graph types)
│   ├── edges.rs               (GraphEdge — in-memory edge types)
│   ├── scoring.rs             (Scorer — deterministic scoring)
│   ├── retrieval.rs           (Retriever — ranked retrieval)
│   ├── progression.rs         (ProgressionManager — lifecycle)
│   └── cross_conversation.rs  (Cross-Conversation retrieval)
│
└── routes/
    └── metrics.rs             (Dashboard endpoints — read from MetricsCollector)
            │
            ▼
brainiak-storage  ←─────── brainiak-gateway depends on brainiak-storage
│
├── Storage { conn: rusqlite::Connection }
│   └── migrate() → 33 tables with indexes
│
├── telemetry.rs       → gateway_telemetry table (telemetry store)
├── conversation_graph.rs → conversation_nodes + conversation_edges
├── graph.rs           → graph_nodes + graph_edges
├── policy_audit.rs    → policy_audit_log table
├── audit_events.rs    → audit_events table
├── memory.rs          → memory_raw_events, memory_episodes, memory_facts
├── event_memory.rs    → event_memory table
├── conversations.rs   → conversations + conversation_messages
├── projects.rs        → projects table
├── workspaces.rs      → workspaces + workspace_policies
├── model_providers.rs → model_providers table
├── mcp_clients.rs     → mcp_clients table
├── agent_runs.rs      → agent_runs table
├── custom_tasks.rs    → custom_tasks table
├── workflow_skills.rs → workflow_skills table
└── subagent_profiles.rs → subagent_profiles table
```

## Appendix B: Integration Gap — TelemetryStore Never Wired

The most critical finding: the `TelemetryStore` (which writes to SQLite) exists but is **never instantiated or used** by the running gateway. The gateway only uses the in-memory `MetricsCollector`. Tracing the code:

1. `GatewayState` is created via `GatewayState::new()` or `GatewayState::with_config()` — neither takes a storage path or `TelemetryStore`
2. `build_router()` uses `state.metrics_collector` directly
3. All dashboard/metrics endpoints read from the in-memory collector
4. `TelemetryStore` is only used in its own unit tests with `":memory:"`

**Result**: After restart, all telemetry data is lost despite the SQLite schema being ready and waiting.