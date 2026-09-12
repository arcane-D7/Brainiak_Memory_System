# Modularity Audit — 2026-09-11

Full assessment of how modular the Brainiak workspace is today. Evidence-based;
each finding cites file paths. Severity: **OK** / **SMELL** / **VIOLATION**.

## 1. Workspace shape

31 crates + 3 apps. Sizes (LOC in `src/`):

| Tier                  | Crates (LOC)                                                                                                                                                                                       |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Services (large)      | gateway (21.0k), mcp (15.1k), storage (7.0k), api (5.0k)                                                                                                                                           |
| Domain                | indexer (4.7k), local-models (4.4k), models (4.4k), memory (2.2k), backup (1.5k), retrieval (1.3k), ast (1.1k), conversations (0.9k), policy (0.8k), graph (0.7k), sandbox, search, techstack, git |
| Infrastructure (leaf) | core (1.1k), telemetry (0.5k), tool-schema, auth (75), audit (103), subagents, sync, terminal, bitnet                                                                                              |
| Apps                  | cli (~4.4k), desktop (Tauri), dashboard (React)                                                                                                                                                    |

Intended layering: `core → domain → services → apps`. Compiles clean with
`cargo clippy --workspace -- -D warnings` and 594+ tests green, so boundaries
hold at the build level.

## 2. Findings

### 2.1 Layering

| #   | Severity | Finding                                                                                                                                                          | Evidence                                            |
| --- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| L1  | SMELL    | `brainiak-storage` depends on `brainiak-sandbox` for a single type (`CustomTask`) — storage reaching sideways into a domain crate                                | `storage/Cargo.toml:13-14`, `custom_tasks.rs:34-48` |
| L2  | SMELL    | `brainiak-indexer` depends on `memory`+`models` but only uses them inside `index_manager.rs` (VectorIndex/AnnGenerationStore) — 1700+ remaining lines standalone | `indexer/Cargo.toml:11-12`, `index_manager.rs:5-6`  |
| L3  | SMELL    | `brainiak-graph` consumes indexer AND memory — sideways domain triangle                                                                                          | `graph/Cargo.toml:7-9`, `lib.rs:6-7`                |

Verdict: no upward (domain→service) violations; the smells are lateral domain
coupling. Graph is best reclassified as a synthesis/service-level crate.

### 2.2 God files

| #   | Severity  | File                                       | Contents                                                                                                                      |
| --- | --------- | ------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------- |
| G1  | VIOLATION | `brainiak-api/src/lib.rs` (~4.7k lines)    | AppState, auth + rate-limit middleware, ApiError, ~51 handlers, router, serve, crypto helpers — only 2 private modules        |
| G2  | VIOLATION | `apps/cli/src/main.rs` (~4.4k lines)       | One giant nested match (~104 arm sites); business logic inlined in match arms, though data ops do delegate to crates          |
| G3  | SMELL     | `brainiak-mcp/src/lib.rs` (2.3k lines)     | Tool handlers already migrated to `tools/*.rs` (correct pattern); residual = registry + stdio/http transport + shared helpers |
| G4  | SMELL     | `brainiak-storage/src/lib.rs` (2.1k lines) | 29 `pub mod` well-factored; bloat is ~560 lines of inline tests + core impl                                                   |

### 2.3 Duplication

| #   | Severity | Finding                                                                                                                                                              |
| --- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D1  | SMELL    | api and gateway each implement own auth middleware + constant-time compare (`api/lib.rs:300,316` vs `gateway/lib.rs:264`) — pure duplication of a security primitive |
| D2  | OK       | Desktop reuses `brainiak_api::{serve, AppState, load_or_create_api_key}` — no duplicated server logic (`desktop/lib.rs:179-210`)                                     |

### 2.4 Public API discipline

| Crate   | Severity | Issue                                                                                       |
| ------- | -------- | ------------------------------------------------------------------------------------------- |
| storage | SMELL    | 29 `pub mod` exposed, only 5 re-exports — internals leak                                    |
| memory  | SMELL    | ~30 loose `pub fn` taking raw `db_path: &str` — SQL path-string soup through the public API |
| indexer | SMELL    | ~25 top-level `pub fn` including internals (`embed`, `compute_embeddings`)                  |

### 2.5 Feature flags & platform isolation — OK

Only 4 `#[cfg(target_os)]` sites (all desktop-level). Feature surface minimal:
ast, bitnet (`enabled`), local-models (`remote`), telemetry (`sysinfo-hw`).

### 2.6 MCP tool pattern — OK

`tools/*.rs` export handler fns; `lib.rs:61-249` wires registry. Logic lives in
tool files. This is the house style to replicate in `brainiak-api`.

### 2.7 Dashboard — SMELL (taxonomy)

~20 pages but thin `atoms/` (6), `molecules/` (3), `organisms/` (2) plus a
parallel legacy `components/` dir — two taxonomies coexist. `api.ts` is
centralized (single `apiFetch`), one zustand store, no >1000-line components.

### 2.8 Orphan crates

`brainiak-tools` is dead (renamed `brainiak-tools-deprecated`, removed from
workspace, self-documented as safe-to-delete). bench/bitnet/auth/audit are all
consumed by workspace members. **Recommendation:** delete the deprecated dir.

## 3. Scorecard

- VIOLATIONS: 2 (api god file, cli mega-match)
- SMELLS: 8 (3 lateral deps, 2 god-file residues, 1 auth duplication, 3 leaky facades)
- OK: feature hygiene, platform isolation, desktop reuse, MCP tool pattern, dashboard api layer

## 4. Recommended remediation order

1. Split `brainiak-api/src/lib.rs` per-resource handler modules (biggest win —
   the MCP `tools/` pattern already proves the house style)
2. Extract CLI match arms into per-group modules; keep `main.rs` as dispatch
3. Move `CustomTask` to `brainiak-core` (drops storage→sandbox edge)
4. Unify constant-time compare + bearer extraction into `brainiak-core`
5. Introduce facade handles in memory/storage/indexer (kill path-string APIs)
6. Delete `crates/brainiak-tools/` and collapse dashboard `components/` into the atom/molecule/organism taxonomy

None of the above are urgent; all compile-time boundaries hold today. These are
paydown items to schedule when touching the affected areas.
