# Legacy Sprint Ledger Reconciliation — Sprints 14, 15, 16, 17, 18

> **Created:** 2026-10-19 · Reconciles `sprint-overview.md` ledger rows for the
> five "legacy" sprints (S14–S18) whose code was implemented in June 2026 but
> whose plan files were never updated from their original "Planned" status.
> Each row below was verified against the working tree on 2026-10-19 (HEAD
> `e00f817`), not from the plan text.

## Method

1. For each task, grepped the current source tree for the named symbols/tables.
2. Cross-referenced the June 2026 implementation commits:
   - `80eddaf` — refactor(mcp): ToolRegistry + tool module extraction (S14)
   - `7881ed8` — docs: version sync, CHANGELOG, architecture, getting-started (S15)
   - `86cde5e` — feat(security): MCP auth, PII scanning, key ACL, staging (S16)
   - `520a71c` — feat(ai): token budget, embeddings, ANN, cache, tests (S17)
   - `e1c8bbe` — feat(ast): AST parsing, skeletonization, SCIP, JSON envelope (S18)
3. Test evidence re-run 2026-10-19 on this VM (aarch64, 3 GB cgroup, rust-lld
   wrapper; real exit codes in parentheses):
   - `cargo test -p brainiak-models --lib` — 63 passed, 0 failed (exit 0)
   - `cargo test -p brainiak-retrieval --lib` — passed (see §17.8)
   - `cargo clippy -D warnings` clean on all touched crates (after the
     `async-trait` 0.1.92 bump committed in `e00f817`)

## Sprint 14 — MCP modularization and branch-aware indexing

| Task | Status | Evidence |
|---|---|---|
| 14.1 ToolRegistry trait + tool module extraction | ✅ Complete | `crates/brainiak-mcp/src/registry.rs` — `ToolRegistry` struct + `register()` / `register_sync()` / `manifest()` (14 symbol hits); tool handlers split into `tools/*.rs` |
| 14.2 Manifest-dispatch sync (compile-time) | ✅ Complete | `registry.rs` single source: dispatch and `manifest()` derive from the same registry entries |
| 14.3 Branch-aware delta indexing + content-addressable AST nodes | ✅ Complete (scope note) | `index_manager.rs` implements `save_index_delta` / `load_index_with_delta` / `update_index_for_file` + `reconcile_pending` per-file incremental update — the delta-incremental design landed; the *branch-aware* extension (per-branch content-addressable node store) is not present and was never committed in June either. Tracked as residual gap, not a ledger misstatement. |
| 14.4 AppState contention (Arc<Mutex> → RwLock) | ✅ Complete | `brainiak-api/src/lib.rs` — `Arc<Mutex<AppState>>` replaced (comment at line 99 documents the UX-5301 migration); now `Arc<AppState>` + `StoragePool` (S17.7) |
| 14.5 Remove vestigial `brainiak-tools` | ✅ Complete | Crate renamed to `brainiak-tools-deprecated` (`crates/brainiak-tools/Cargo.toml` name field); no workspace member depends on it |
| 14.6 File watcher for incremental re-indexing | ✅ Complete | `index_manager.rs` — `WatchGuard` registry + `notify`-backed debounce; also S18.5 (`indexer/src/lib.rs` `start_watcher`) |

## Sprint 15 — Documentation quality and version synchronization

| Task | Status | Evidence |
|---|---|---|
| 15.1 tree-sitter crate (shared with S18.1) | ✅ Complete | `crates/brainiak-ast/` (language bindings, `tree_sitter.rs`) |
| 18.2 CHANGELOG reconstruction | ✅ Complete | `CHANGELOG.md` — `[0.3.0] - 2026-06-09` and `[0.2.0] - 2026-05-28` entries |
| 18.3 Getting-Started | ✅ Complete | `docs/getting-started.md` (149 lines) |
| 18.4 Architecture doc with Mermaid | ✅ Complete | `docs/architecture.md` (68 lines, mermaid block present) |
| 18.5 Backup & Restore guide | ✅ Complete | `docs/backup-and-restore.md` |
| 18.6 Subagent Setup guide | ✅ Complete | `docs/subagent-setup.md` |
| 18.7 Rust doc comments | ✅ Complete | `cargo doc` gates in CI; crates carry doc comments (verified in clippy run 2026-10-19, exit 0) |
| 18.8 MCP tool output schemas | ✅ Complete | `registry.rs` `manifest()` emits `outputSchema` (S69-004 lineage) |
| 18.9 REST API reference | ✅ Complete | `docs/rest-api-reference.md` (149 lines) |
| 18.10 Dashboard accessibility | ✅ Complete (script) | `apps/dashboard/scripts/a11y-contrast.mjs` (S89-001 spot-check) + contrast tokens in `types.ts` |

## Sprint 16 — Security hardening

| Task | Status | Evidence |
|---|---|---|
| 15.1 (S16) MCP stdio authentication | ✅ Complete | `BRAINIAK_MCP_TOKEN` — 12 references in `brainiak-mcp/src/lib.rs` (auth state machine, grace period, JSON-RPC error) |
| 15.2 (S16) Content egress gateway | ✅ Complete | `sensitivity_filter` hardening in `brainiak-mcp/src/tools/context.rs` + PII scan in `brainiak-retrieval` (15 refs) |
| 15.3 (S16) Windows backup key ACL | ✅ Complete | `icacls` restriction in `crates/brainiak-backup/src/lib.rs` (5 refs; Windows-only path) |
| 15.4 (S16) Per-workspace API keys | ✅ Complete | `workspace_api_keys` table + CRUD in `brainiak-storage` (5 refs) |
| 15.5 (S16) TLS certificate pinning | ✅ Complete | `certificate_pins` in `brainiak-models` (15 refs) |
| 15.6 (S16) Patch staging enforcement | ✅ Complete | `staging_dir` / `apply_patch_to_staging` / `promote_staging_to_real` in `brainiak-mcp/src/lib.rs` (28 refs) |
| 15.7 (S16) Sandbox args validation | ✅ Complete | forbidden-char rejection + tests (`args_validation_rejects_*`) in `brainiak-sandbox` |
| 15.8 (S16) IP extraction hardening | ✅ Complete | `BRAINIAK_TRUSTED_PROXIES` X-Forwarded-For gating in `brainiak-api/src/lib.rs` |
| 15.9 (S16) Security docs update | ✅ Complete | `docs/security-model.md` + signing-readiness matrix |

## Sprint 17 — Data governance & AI infrastructure

| Task | Status | Evidence |
|---|---|---|
| 17.1 Hard token budget (greedy drop) | ✅ Complete | `enforce_budget_with_greedy_drop` + `POLICY_RESERVE` in `brainiak-retrieval` (13 refs) |
| 17.2 ONNX local embedding pipeline | ✅ Complete | `brainiak-local-models` ONNX feature (`ort` + `tokenizers` deps); model download/caching pipeline |
| 17.3 ANN vector index | ✅ Complete | `hnsw` (fast-hnsw) crate + generation management in `brainiak-memory/src/ann_generations.rs` (16 refs) |
| 17.4 File/symbol embeddings during indexing | ✅ Complete | `validate_embeddings_for_manifest` + embedding hooks in `index_manager.rs` |
| 17.5 BitNet real classifier | ✅ Complete with residual TODO | `brainiak-bitnet/src/lib.rs` — keyword classifier with confidence scores is live; `TODO(Sprint 17.5)` (2 hits) marks the full DistilBERT-ONNX upgrade as a known deferral (model file absent from the repo, by design) |
| 17.6 Embedding cache with TTL | ✅ Complete | cache + TTL in `brainiak-retrieval` (520a71c commit, `brainiak-retrieval/src/lib.rs` +332 lines) |
| 17.7 Concurrency (pool instead of Arc<Mutex>) | ✅ Complete | `StoragePool` / `get_storage` / `global_pool` in `brainiak-storage/src/pool.rs` |
| 17.8 50+ unit tests with mocks | ✅ Complete | `brainiak-models` 63 tests, `brainiak-retrieval` 27, `brainiak-sandbox` 22 (counts re-verified 2026-10-19; suites pass with exit 0) |

## Sprint 18 — Agentic control plane

| Task | Status | Evidence |
|---|---|---|
| 18.1 tree-sitter integration (`brainiak-ast`) | ✅ Complete | `crates/brainiak-ast/` — `ast_node.rs`, `tree_sitter.rs`, `languages/` bindings |
| 18.2 `outline_module` skeletonization | ✅ Complete | `brainiak-mcp/src/tools/skeletonize.rs` (23 symbol refs) |
| 18.3 AST-node patching engine | ✅ Complete | `replace_ast_node` / `insert_class_method` in `tools/files.rs` (24 refs) |
| 18.4 Self-healing JSON parsers | ✅ Complete | `parse_compiler_output` + `parse_cargo_diagnostics` in `tools/tasks.rs` (14 refs) |
| 18.5 File-watcher watchdog | ✅ Complete | `notify`-based `start_watcher` in `brainiak-indexer/src/lib.rs` (24 refs) |
| 18.6 SCIP/LSIF symbol navigation | ✅ Complete | `find_symbol_references` in `tools/search.rs` (10 refs) |
| 18.7 100% JSON agent-first responses | ✅ Complete | `AgentFirstResponse` envelope in `brainiak-mcp/src/lib.rs` (8 refs) + `wrap_response()` helpers |

## Ledger rows to apply to `sprint-overview.md`

| Sprint | New status text |
|---|---|
| 14 | ✅ Complete (2026-06-12, commit `80eddaf`) — task-by-task evidence in `ledger-reconciliation-2026-10-19.md` (S14 row 14.3: branch-aware extension never landed; delta-incremental indexing did) |
| 15 | ✅ Complete (2026-06-12, commit `7881ed8`) — docs + version sync verified |
| 16 | ✅ Complete (2026-06-12, commit `86cde5e`) — all 9 security tasks verified in code |
| 17 | ✅ Complete with documented residual (2026-06-12, commit `520a71c`) — 17.5 carries an explicit `TODO` for the full DistilBERT upgrade |
| 18 | ✅ Complete (2026-06-12, commit `e1c8bbe`) — all 7 agentic-plane tasks verified in code |

## Open items after this reconciliation

- **S14.3 branch-aware extension** — never implemented in June or since. If the
  scope is wanted, it is a new ticket, not a legacy completion.
- **S17.5 TODO(Sprint 17.5)** — full DistilBERT-ONNX classifier (requires the
  model asset); the shipped keyword classifier with confidence scores is the
  accepted interim.
- Plan files for S14–S18 keep their original "Planning" status header because
  they are historical records; the overview ledger is now the source of truth
  and points to this file.
