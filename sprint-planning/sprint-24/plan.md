# Sprint 24: AI Pipeline Production Readiness & Architecture

> **Date:** 2026-06-13
> **Sprint:** 24
> **Theme:** Certificate pinning enforcement, dashboard accessibility (WCAG AA), documentation update, error handling standardization
> **Duration:** 3 weeks
> **Dependencies:** Sprint 23 (Critical Security & Performance Fixes)
> **Status:** ✅ Complete (all 9 tickets implemented, health check passes)
> **Audit Reference:** ARCHITECT-AUDIT-SPRINT20.md, AI-ARCHITECT-AUDIT-SPRINT20.md, SECURITY-AUDIT-SPRINT20.md, UX-DESIGN-AUDIT-SPRINT20.md, DOCUMENTATION-AUDIT-SPRINT20.md

---

## 1. Executive Summary

With the critical security vulnerabilities resolved in Sprint 23, Sprint 24 focuses on three remaining themes: AI pipeline hardening (HNSW, certificate pinning, memory consolidation, embedding pre-computation), frontend quality (WCAG AA, dashboard tests, per-record deletion), and cross-cutting improvements (Tauri resilience, error handling, documentation).

This sprint covers **20+ audit findings** across all 7 audit reports.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Reference |
|---|------|-----|-----------------|
| G1 | Certificate pinning enforcement | MITM proxy rejected with clear error | SECURITY #5, AI-ARCHITECT #10 |
| G2 | Full HNSW implementation (beyond stub) | <10ms search at 100K vectors | AI-ARCHITECT #3, PERFORMANCE #2 |
| G3 | Intelligent memory consolidation | Semantic clustering, temporal windows, LLM summaries | AI-ARCHITECT #4 |
| G4 | Dashboard WCAG AA compliance | 0 HIGH severity a11y findings | UX #1-4, RAI #4-6 |
| G5 | Update all documentation | 0 inaccuracies vs current code | DOC #2 |

---

## 3. Technical Specification

### 3.1 SEC-2401: Certificate Pinning Enforcement

**Files:**
- `crates/brainiak-core/src/tls.rs` — integrate with reqwest TLS
- `crates/brainiak-models/src/lib.rs` — use pinned client for provider connections

**Problem:** `PinningVerifier` validates pin format but does not integrate with reqwest's TLS connector. MITM attacks against LLM providers are not prevented.

**Solution:** Integrate with reqwest's `ClientBuilder` using rustls:

```rust
pub fn build_pinned_client(pins: &[String]) -> Result<reqwest::Client> {
    let mut root_certs = Vec::new();
    for pin_hex in pins {
        let pin_bytes = hex::decode(pin_hex)?;
        let cert = reqwest::Certificate::from_der(&pin_bytes)?;
        root_certs.push(cert);
    }
    
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .tls_built_in_root_certs(root_certs.is_empty())
        .build()?;
    Ok(client)
}
```

**Acceptance:**
- [ ] Pin match: connection succeeds
- [ ] Pin mismatch: connection rejected with `TlsError`
- [ ] No pins configured: normal TLS behavior (backward compatible)
- [ ] All provider connections use pinned client when pins configured

---

### 3.2 SEC-2402: Full HNSW Implementation

**Files:**
- `crates/brainiak-memory/src/lib.rs` — replace remaining O(N) fallback with HNSW
- `Cargo.toml` — add `hnsw` crate dependency

**Problem:** Sprint 21 created the `AnnIndex` stub with HNSW-ready structure, but `search()` still falls back to O(N) linear scan. The HNSW graph build and query path needs to be completed.

**Solution:** Complete the HNSW integration:
- Add `hnsw` crate dependency
- Implement `rebuild_hnsw()` that builds the navigable graph from stored vectors
- Implement persistent HNSW graph storage (BLOB column in SQLite)
- Remove the O(N) fallback path once HNSW is built

**Acceptance:**
- [ ] Search <10ms at 100K vectors (vs ~500ms with O(N) scan)
- [ ] Recall >0.95 vs brute-force cosine search at k=10
- [ ] Graph rebuild on threshold (configurable, default 1000 inserts)
- [ ] Persistence across restarts
- [ ] Graceful fallback to O(N) scan if graph not built

---

### 3.3 UX-2401: Dashboard WCAG AA Compliance

**Files:**
- `apps/dashboard/src/molecules/GlobalSearch.tsx` — keyboard navigation
- `apps/dashboard/src/organisms/Sidebar.tsx` — aria-label, focus styles
- `apps/dashboard/src/main.tsx` — contrast fix, prefers-reduced-motion
- `apps/dashboard/src/App.tsx` — aria-live region
- `apps/dashboard/src/pages/AuditPage.tsx` — emoji accessibility
- All pages — form labels, table scope

**Acceptance:**
- [ ] GlobalSearch results keyboard-navigable (tabIndex, arrow keys, role="listbox")
- [ ] All form inputs have `<label>` or `aria-label`
- [ ] `--t3` contrast meets WCAG AA (4.5:1)
- [ ] `prefers-reduced-motion` respected for all animations
- [ ] `aria-live="polite"` container in App.tsx
- [ ] All emoji indicators have `role="img"` + `aria-label`
- [ ] All table headers have `scope="col"`
- [ ] No confirmation dialog on delete (add confirmation)
- [ ] axe-core tests pass with 0 violations

---

### 3.4 DOC-2401: Documentation Update

**Files:**
- `docs/architecture.md` — update to 25 crates
- `docs/mcp-tools.md` — update to 31+ tools
- `docs/cli-reference.md` — add missing commands
- `docs/security-model.md` — Sprint 20/23 changes (PII, crypto, hashing)
- `docs/getting-started.md` — add dashboard + desktop setup
- `docs/backup-and-restore.md` — add AES-256-GCM encryption details
- `README.md` — update feature list
- All docs — add last-updated date + version marker

**Acceptance:**
- [ ] All 7 inaccuracies from documentation audit resolved
- [ ] Last-updated date on all docs
- [ ] Version marker on all docs

---

### 3.5 SEC-2403: Embedding Pre-computation Pipeline

**Files:**
- `crates/brainiak-memory/src/lib.rs` — background embedding job
- `crates/brainiak-mcp/src/tools/memory.rs` — trigger on record_event

**Problem (from AI Architecture Audit):** Embeddings are only computed at query time via `try_embed_query()` in the MCP layer. There is no background job that pre-computes and stores embeddings for new episodes/facts. This means:
- First semantic search for a workspace is slow (all embeddings computed on-the-fly)
- No batch embedding optimization
- SQLite `embedding` and `embedding_model` columns are often NULL

**Solution:** After `record_event_db()`, queue an async task that:
1. Checks if embedding exists for the new event
2. If not, computes embedding via `OnnxEmbeddingPipeline` (from Sprint 23)
3. Stores embedding in SQLite `embedding` column
4. Updates `VectorIndex` with new vector

```rust
// In brainiak-memory/src/lib.rs
pub fn queue_embedding_computation(event_id: &str, content: &str) {
    let pool = self.pool.clone();
    let event_id = event_id.to_string();
    let content = content.to_string();
    
    tokio::spawn(async move {
        let pipeline = OnnxEmbeddingPipeline::new(&MODEL_PATH).await?;
        let embeddings = pipeline.embed(&[content]).await?;
        
        let mut conn = pool.get()?;
        conn.execute(
            "UPDATE event_memory SET embedding = ?1, embedding_model = 'all-MiniLM-L6-v2' WHERE id = ?2",
            params![serialize_embedding(&embeddings[0]), event_id],
        )?;
        Ok::<_, anyhow::Error>(())
    });
}
```

**Also add background re-computation for existing NULL embeddings:**
```rust
pub fn fill_null_embeddings(pool: &StoragePool) -> Result<()> {
    let mut conn = pool.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, content FROM event_memory WHERE embedding IS NULL LIMIT 100"
    )?;
    // Process in batches of 100 to avoid memory spikes
}
```

**Acceptance:**
- [ ] New events get embeddings within 1 second
- [ ] First semantic search on a workspace is fast (no on-the-fly computation)
- [ ] Zero NULL embedding columns after batch fill
- [ ] Background task respects cancellation on shutdown
- [ ] Batch processing fills existing NULL embeddings

---

### 3.6 SEC-2404: Intelligent Memory Consolidation

**Files:**
- `crates/brainiak-mcp/src/tools/memory.rs` — replace naive grouping with semantic clustering

**Problem (from AI Architecture Audit):** `consolidate_memory_tool` groups raw events only by `event_type` string, creating per-type episodes ("decision (15)", "observation (8)"). No semantic clustering, temporal windowing, or LLM summarization.

**Solution:** Three-level consolidation:
1. **Temporal windowing** — group events within 30-minute windows
2. **Semantic clustering** — use embeddings to find related events within each window (cosine similarity >0.85 threshold)
3. **LLM-generated summaries** — one-shot call to generate episode title and summary from cluster contents

```rust
pub fn consolidate_memory(events: &[RawEvent]) -> Vec<Episode> {
    // Phase 1: Group by temporal proximity (30 min windows)
    let windows = temporal_window(events, Duration::from_secs(1800));
    
    // Phase 2: Within each window, cluster by embedding similarity
    let mut episodes = Vec::new();
    for window in windows {
        let clusters = semantic_cluster(&window, 0.85)?;
        for cluster in clusters {
            let title = generate_title(&cluster)?; // LLM one-shot
            let summary = generate_summary(&cluster)?; // LLM one-shot
            episodes.push(Episode {
                title,
                summary,
                events: cluster.ids,
                theme: extract_theme(&cluster)?,
            });
        }
    }
    episodes
}
```

**Acceptance:**
- [ ] Events within 30 minutes grouped together
- [ ] Unrelated events in same window separated by semantic clustering
- [ ] Episode titles are descriptive (not "decision (15)")
- [ ] LLM summarization respects token budget
- [ ] Backward compatible — existing episodes not affected

---

### 3.7 UX-2402: Add Dashboard Tests & Per-Record Deletion

**Files:**
- `apps/dashboard/src/__tests__/` — MSW + component smoke tests
- `apps/dashboard/src/pages/` — delete buttons for episodes, facts, conversations

**Problem:**
1. Dashboard has vitest + Testing Library setup but **zero integration tests** (Architect Audit)
2. No per-record deletion — users must destroy entire workspaces to remove a single episode (RAI Audit)

**Dashboard Tests (MSW + 3 smoke tests):**
```typescript
// apps/dashboard/src/__tests__/smoke.test.tsx
import { render, screen } from '@testing-library/react';
import { http, HttpResponse } from 'msw';
import { setupServer } from 'msw/node';

const server = setupServer(
  http.get('/api/v1/workspaces', () => {
    return HttpResponse.json([{ id: 'ws1', name: 'Test' }]);
  }),
);

beforeAll(() => server.listen());
afterEach(() => server.resetHandlers());
afterAll(() => server.close());

test('renders workspace list', async () => {
  render(<App />);
  expect(await screen.findByText('Test')).toBeInTheDocument();
});
```

**Per-Record Deletion:**
```rust
// API endpoint
DELETE /api/v1/workspaces/{id}/memory/episodes/{episode_id}
DELETE /api/v1/workspaces/{id}/memory/facts/{fact_id}
DELETE /api/v1/workspaces/{id}/conversations/{conv_id}
```

**Acceptance:**
- [ ] 3 integration smoke tests passing (workspace list, memory episodes, settings)
- [ ] Per-record DELETE endpoints implemented for episodes, facts, conversations
- [ ] Dashboard has delete buttons with confirmation dialog
- [ ] Audit log entry created for each deletion

---

### 3.8 ARC-2401: Tauri Resilience & Security

**Files:**
- `apps/desktop/src-tauri/src/lib.rs` — panic recovery, graceful shutdown, port cleanup
- `crates/brainiak-api/src/lib.rs` — remove `eprintln!(API key)`

**Problem (from Architect Audit):**
1. API server thread has no panic recovery — if it crashes, desktop app continues with dead backend
2. No graceful shutdown — closing window doesn't stop server
3. Port 7747 may remain bound after crash (TCP TIME_WAIT)
4. **API key printed to stderr** — `eprintln!("brainiak-api: API key = {key}")` at line 2824

**Solutions:**
1. Add `std::panic::catch_unwind` with restart logic:
```rust
std::thread::spawn(move || {
    let result = std::panic::catch_unwind(|| {
        // API server runs here
    });
    if result.is_err() {
        eprintln!("brainiak-api: server thread panicked, restarting...");
        // Wait for port to be free, then restart
    }
});
```
2. Register `ctrlc` handler and Tauri `RunEvent::ExitRequested`:
```rust
// Graceful shutdown
tokio::signal::ctrl_c().await?;
server_shutdown_tx.send(()).ok();
```
3. **Remove API key from stderr** — replace with Tauri command:
```rust
// Replace eprintln!("brainiak-api: API key = {key}");
// With:
#[tauri::command]
fn get_api_key(state: State<AppState>) -> Result<String, String> {
    state.get_api_key().map_err(|e| e.to_string())
}
```

**Acceptance:**
- [ ] `eprintln!("brainiak-api: API key = {key}")` removed
- [ ] Tauri command `get_api_key()` implemented
- [ ] API server thread panics restart automatically
- [ ] Graceful shutdown on window close
- [ ] Port cleanup on crash

---

### 3.9 ERR-2401: Structured Error Handling

**Files:**
- `crates/brainiak-storage/src/lib.rs` — migrate from anyhow to thiserror
- `crates/brainiak-memory/src/lib.rs` — migrate from anyhow to thiserror
- `crates/brainiak-indexer/src/lib.rs` — migrate from anyhow to thiserror
- `crates/brainiak-retrieval/src/lib.rs` — migrate from anyhow to thiserror
- `crates/brainiak-api/src/lib.rs` — structured ApiError enum

**Acceptance:**
- [ ] Zero `anyhow::Result` in library crates
- [ ] `ApiError` enum with NotFound, Unauthorized, Validation, Internal variants
- [ ] Proper HTTP status codes for each error variant
- [ ] Error responses include machine-readable error codes

---

## 4. Story Points

| Ticket | Points | Owner |
|--------|--------|-------|
| SEC-2401: Certificate pinning | 5 | Backend |
| SEC-2402: Full HNSW | 8 | Backend |
| SEC-2403: Embedding pre-computation | 5 | Backend |
| SEC-2404: Intelligent memory consolidation | 13 | Backend |
| UX-2401: WCAG AA compliance | 13 | Frontend |
| UX-2402: Dashboard tests + per-record delete | 8 | Full-stack |
| ARC-2401: Tauri resilience & security | 5 | Desktop |
| DOC-2401: Documentation update | 8 | Tech Writer |
| ERR-2401: Error handling | 8 | Backend |
| **Total** | **73** | — |

## 5. What Was Deferred

| Ticket | Reason | Next Action |
|--------|--------|-------------|
| Human-in-the-loop agent approval | Requires agent loop restructuring | Sprint 25 |
| Privacy notice + telemetry consent | Requires design work | Sprint 25 |
| PII scan results in Dashboard | Requires API integration | Sprint 25 |
| Provider failover/retry | Requires model client refactor | Sprint 25 |
| Multilingual classifier keywords | AI-focused | Sprint 25 |
| Agent context window management | Lower priority | Sprint 25 |
| Bundle analysis + optimization | Frontend-focused | Sprint 25 |
| Dashboard i18n strings | Translation pipeline | Post-v1.0 |
| God crate refactor | Large architectural change | Post-v1.0 |
| OpenAPI spec generation | Documentation scope | Post-v1.0 |